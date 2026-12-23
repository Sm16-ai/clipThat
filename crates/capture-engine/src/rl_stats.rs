use serde_json::Value;
use shared::{RlApiConnectionState, RlApiSetupResult};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::io::AsyncReadExt;
use tokio::net::TcpStream;
use tokio::sync::watch;

use crate::game_detect::find_process_pid_by_name;

pub const RL_STATS_API_ADDR: &str = "127.0.0.1:49123";
pub const RL_STATS_API_PORT: u16 = 49123;
pub const RL_STATS_PACKET_SEND_RATE: u32 = 5;

fn rl_stats_ini_path() -> PathBuf {
    let docs = directories::UserDirs::new()
        .and_then(|u| u.document_dir().map(|p| p.to_path_buf()))
        .unwrap_or_else(|| {
            std::env::var("USERPROFILE")
                .map(|p| PathBuf::from(p).join("Documents"))
                .unwrap_or_else(|_| PathBuf::from("."))
        });
    docs.join("My Games")
        .join("Rocket League")
        .join("TAGame")
        .join("Config")
        .join("TAStatsAPI.ini")
}

/// Inserts or updates `[TAGame.MatchStatsExporter_TA]` with `Port=49123` and `PacketSendRate=5`
/// while preserving all other sections, comments, and keys in `TAStatsAPI.ini`.
pub fn upsert_rl_stats_ini_content(existing: &str) -> (String, bool) {
    let section_header = "[TAGame.MatchStatsExporter_TA]";
    let lines: Vec<&str> = existing.lines().collect();

    let mut section_start: Option<usize> = None;
    let mut section_end: usize = lines.len();

    for (idx, line) in lines.iter().enumerate() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            if section_start.is_none() && trimmed.eq_ignore_ascii_case(section_header) {
                section_start = Some(idx);
            } else if section_start.is_some() {
                section_end = idx;
                break;
            }
        }
    }

    let mut out_lines: Vec<String> = Vec::with_capacity(lines.len() + 4);
    let mut already_configured = false;

    if let Some(start) = section_start {
        let mut saw_port = false;
        let mut saw_rate = false;
        let mut port_matches = false;
        let mut rate_matches = false;

        for (idx, line) in lines.iter().enumerate() {
            if idx <= start || idx >= section_end {
                out_lines.push((*line).to_string());
                continue;
            }
            let trimmed = line.trim();
            if let Some((k, v)) = trimmed.split_once('=') {
                let key = k.trim();
                let val = v.trim();
                if key.eq_ignore_ascii_case("Port") {
                    saw_port = true;
                    port_matches = val == RL_STATS_API_PORT.to_string();
                    out_lines.push(format!("Port={RL_STATS_API_PORT}"));
                    continue;
                }
                if key.eq_ignore_ascii_case("PacketSendRate") {
                    saw_rate = true;
                    rate_matches = val.parse::<u32>().map(|n| n > 0).unwrap_or(false);
                    out_lines.push(format!("PacketSendRate={RL_STATS_PACKET_SEND_RATE}"));
                    continue;
                }
            }
            out_lines.push((*line).to_string());
        }

        // Insert missing keys at the end of the section (before the next section or EOF)
        let mut insert_at = section_end;
        while insert_at > start + 1 && out_lines[insert_at - 1].trim().is_empty() {
            insert_at -= 1;
        }
        if !saw_rate {
            out_lines.insert(insert_at, format!("PacketSendRate={RL_STATS_PACKET_SEND_RATE}"));
        }
        if !saw_port {
            out_lines.insert(insert_at, format!("Port={RL_STATS_API_PORT}"));
        }

        already_configured = saw_port && saw_rate && port_matches && rate_matches;
    } else {
        for line in lines {
            out_lines.push(line.to_string());
        }
        if !out_lines.is_empty() && !out_lines.last().map(|l| l.trim().is_empty()).unwrap_or(true) {
            out_lines.push(String::new());
        }
        out_lines.push(section_header.to_string());
        out_lines.push(format!("Port={RL_STATS_API_PORT}"));
        out_lines.push(format!("PacketSendRate={RL_STATS_PACKET_SEND_RATE}"));
    }

    let mut content = out_lines.join("\r\n");
    if !content.ends_with("\r\n") {
        content.push_str("\r\n");
    }
    (content, already_configured)
}

/// Automatically creates or updates `Documents\My Games\Rocket League\TAGame\Config\TAStatsAPI.ini`.
pub fn configure_rl_stats_api_ini() -> Result<RlApiSetupResult, String> {
    let path = rl_stats_ini_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("Impossible de créer le dossier config Rocket League: {e}"))?;
    }
    let existing = std::fs::read_to_string(&path).unwrap_or_default();
    let (updated, already_configured) = upsert_rl_stats_ini_content(&existing);
    if !already_configured || !path.exists() {
        std::fs::write(&path, updated.as_bytes())
            .map_err(|e| format!("Écriture TAStatsAPI.ini échouée: {e}"))?;
    }
    let rl_running = find_process_pid_by_name("RocketLeague.exe").is_some();
    Ok(RlApiSetupResult {
        ini_path: path.to_string_lossy().to_string(),
        already_configured,
        restart_required: rl_running && !already_configured,
    })
}

/// Strict state tracker distinguishing an active Rocket League match from Freeplay / Training / Menu / Saved Replay.
#[derive(Debug, Default)]
pub struct RlMatchStateTracker {
    in_match: bool,
    buf: Vec<u8>,
}

impl RlMatchStateTracker {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn in_match(&self) -> bool {
        self.in_match
    }

    pub fn reset(&mut self) {
        self.in_match = false;
        self.buf.clear();
    }

    /// Feeds raw TCP bytes and returns the latest `in_match` boolean.
    pub fn feed_bytes(&mut self, bytes: &[u8]) -> bool {
        self.buf.extend_from_slice(bytes);
        // Prevent unbounded growth on malformed streams
        if self.buf.len() > 2 * 1024 * 1024 {
            self.buf.clear();
            return self.in_match;
        }
        while let Some(frame) = self.extract_next_json_object() {
            if let Ok(val) = serde_json::from_slice::<Value>(&frame) {
                self.process_packet(&val);
            }
        }
        self.in_match
    }

    fn extract_next_json_object(&mut self) -> Option<Vec<u8>> {
        let start = self.buf.iter().position(|&b| b == b'{')?;
        if start > 0 {
            self.buf.drain(..start);
        }

        let mut depth = 0i32;
        let mut in_string = false;
        let mut escaped = false;

        for (idx, &b) in self.buf.iter().enumerate() {
            if in_string {
                if escaped {
                    escaped = false;
                } else if b == b'\\' {
                    escaped = true;
                } else if b == b'"' {
                    in_string = false;
                }
                continue;
            }
            match b {
                b'"' => in_string = true,
                b'{' => depth += 1,
                b'}' => {
                    depth -= 1;
                    if depth == 0 {
                        let frame: Vec<u8> = self.buf.drain(..=idx).collect();
                        return Some(frame);
                    }
                }
                _ => {}
            }
        }
        None
    }

    pub fn process_packet(&mut self, val: &Value) {
        let event_raw = val
            .get("Event")
            .or_else(|| val.get("event"))
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let event_low = event_raw.trim().to_ascii_lowercase();

        // Parse inner Data whether it's a native JSON object or a stringified JSON payload
        let data_val: Value = match val.get("Data").or_else(|| val.get("data")) {
            Some(Value::String(s)) => serde_json::from_str(s).unwrap_or(Value::Null),
            Some(other) => other.clone(),
            None => val.clone(),
        };

        // Explicit match-end / menu transitions -> immediately resume uploads
        if matches!(
            event_low.as_str(),
            "matchended"
                | "matchdestroyed"
                | "podiumstart"
                | "matchpodium"
                | "mainmenu"
                | "game:match_ended"
                | "game:match_destroyed"
                | "game:podium_start"
        ) {
            self.in_match = false;
            return;
        }

        let is_state_event = event_low.is_empty()
            || matches!(
                event_low.as_str(),
                "matchcreated"
                    | "matchinitialized"
                    | "updatestate"
                    | "game:match_created"
                    | "game:initialized"
                    | "game:update_state"
            );
        if !is_state_event {
            return;
        }

        // Extract fields from either top-level Data or nested `game` / `Game` object
        let game_obj = data_val
            .get("Game")
            .or_else(|| data_val.get("game"))
            .unwrap_or(&data_val);

        let match_guid = find_str(&data_val, &["MatchGuid", "match_guid", "matchGuid"])
            .or_else(|| find_str(game_obj, &["MatchGuid", "match_guid", "matchGuid"]))
            .map(str::trim)
            .unwrap_or("");

        let has_winner = find_bool(game_obj, &["bHasWinner", "hasWinner", "has_winner"])
            .or_else(|| find_bool(&data_val, &["bHasWinner", "hasWinner", "has_winner"]))
            .unwrap_or(false);

        let is_replay = find_bool(game_obj, &["bReplay", "isReplay", "is_replay"])
            .or_else(|| find_bool(&data_val, &["bReplay", "isReplay", "is_replay"]))
            .unwrap_or(false);

        let is_freeplay_or_training = is_freeplay_playlist(game_obj) || is_freeplay_playlist(&data_val);

        if match_guid.is_empty() || has_winner || is_replay || is_freeplay_or_training {
            self.in_match = false;
        } else {
            self.in_match = true;
        }
    }
}

fn find_str<'a>(obj: &'a Value, keys: &[&str]) -> Option<&'a str> {
    for k in keys {
        if let Some(s) = obj.get(*k).and_then(|v| v.as_str()) {
            return Some(s);
        }
    }
    None
}

fn find_bool(obj: &Value, keys: &[&str]) -> Option<bool> {
    for k in keys {
        if let Some(b) = obj.get(*k).and_then(|v| v.as_bool()) {
            return Some(b);
        }
    }
    None
}

fn is_freeplay_playlist(obj: &Value) -> bool {
    if find_bool(obj, &["bIsFreeplay", "isFreeplay", "is_freeplay", "bIsTraining"]).unwrap_or(false)
    {
        return true;
    }
    for k in ["PlaylistId", "playlistId", "playlist_id", "Playlist"] {
        if let Some(id) = obj.get(k).and_then(|v| v.as_i64()) {
            // Rocket League Playlist IDs: 9 = Freeplay, 19 = Custom Training, 20 = Freeplay (alt), 21 = Training
            if matches!(id, 9 | 19 | 20 | 21) {
                return true;
            }
        }
    }
    for k in ["Playlist", "PlaylistName", "playlist", "GameMode", "MatchType"] {
        if let Some(s) = obj.get(k).and_then(|v| v.as_str()) {
            let low = s.to_ascii_lowercase();
            if low.contains("freeplay")
                || low.contains("free play")
                || low.contains("training")
                || low.contains("tutorial")
            {
                return true;
            }
        }
    }
    false
}

/// Lightweight background TCP listener for Rocket League's official Stats API (`127.0.0.1:49123`).
pub struct RlStatsClient {
    state_tx: watch::Sender<RlApiConnectionState>,
    state_rx: watch::Receiver<RlApiConnectionState>,
}

impl RlStatsClient {
    pub fn start(runtime_handle: tokio::runtime::Handle) -> Arc<Self> {
        let (state_tx, state_rx) = watch::channel(RlApiConnectionState::NotDetected);
        let client = Arc::new(Self { state_tx, state_rx });

        let worker = client.clone();
        runtime_handle.spawn(async move {
            worker.run_loop().await;
        });

        client
    }

    pub fn state(&self) -> RlApiConnectionState {
        *self.state_rx.borrow()
    }

    pub fn subscribe(&self) -> watch::Receiver<RlApiConnectionState> {
        self.state_rx.clone()
    }

    fn set_state(&self, next: RlApiConnectionState) {
        if *self.state_rx.borrow() != next {
            let _ = self.state_tx.send(next);
        }
    }

    async fn run_loop(self: Arc<Self>) {
        loop {
            // Only attempt TCP connection while RocketLeague.exe is running (near 0% CPU when closed)
            let rl_running = tokio::task::spawn_blocking(|| {
                find_process_pid_by_name("RocketLeague.exe").is_some()
            })
            .await
            .unwrap_or(false);

            if !rl_running {
                self.set_state(RlApiConnectionState::NotDetected);
                tokio::time::sleep(Duration::from_secs(2)).await;
                continue;
            }

            let connect_res =
                tokio::time::timeout(Duration::from_secs(1), TcpStream::connect(RL_STATS_API_ADDR))
                    .await;

            let Ok(Ok(mut stream)) = connect_res else {
                self.set_state(RlApiConnectionState::NotDetected);
                tokio::time::sleep(Duration::from_millis(2500)).await;
                continue;
            };

            tracing::info!("Connected to Rocket League Stats API on {}", RL_STATS_API_ADDR);
            self.set_state(RlApiConnectionState::MenuOrFreeplay);

            let mut tracker = RlMatchStateTracker::new();
            let mut buf = [0u8; 8192];
            let mut last_packet = Instant::now();

            loop {
                match tokio::time::timeout(Duration::from_secs(2), stream.read(&mut buf)).await {
                    Ok(Ok(0)) => {
                        // Socket closed cleanly (game exited or API restarted)
                        break;
                    }
                    Ok(Ok(n)) => {
                        last_packet = Instant::now();
                        let in_match = tracker.feed_bytes(&buf[..n]);
                        self.set_state(if in_match {
                            RlApiConnectionState::InMatch
                        } else {
                            RlApiConnectionState::MenuOrFreeplay
                        });
                    }
                    Ok(Err(_)) => {
                        break;
                    }
                    Err(_) => {
                        // Read timeout (2s): check if RocketLeague.exe closed or match packets went stale (>6s)
                        let still_running = tokio::task::spawn_blocking(|| {
                            find_process_pid_by_name("RocketLeague.exe").is_some()
                        })
                        .await
                        .unwrap_or(false);
                        if !still_running {
                            break;
                        }
                        if tracker.in_match() && last_packet.elapsed() > Duration::from_secs(6) {
                            tracker.reset();
                            self.set_state(RlApiConnectionState::MenuOrFreeplay);
                        }
                    }
                }
            }

            self.set_state(RlApiConnectionState::NotDetected);
            tokio::time::sleep(Duration::from_secs(2)).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn upsert_ini_preserves_existing_sections_and_sets_port_and_rate() {
        let initial = "[Other.Section]\r\nFoo=Bar\r\n\r\n[TAGame.MatchStatsExporter_TA]\r\nPort=12345\r\nCustomFlag=true\r\n";
        let (updated, already) = upsert_rl_stats_ini_content(initial);
        assert!(!already);
        assert!(updated.contains("[Other.Section]"));
        assert!(updated.contains("Foo=Bar"));
        assert!(updated.contains("CustomFlag=true"));
        assert!(updated.contains("Port=49123"));
        assert!(updated.contains("PacketSendRate=5"));

        let (_, already_second) = upsert_rl_stats_ini_content(&updated);
        assert!(already_second);

        let (fresh, already_fresh) = upsert_rl_stats_ini_content("");
        assert!(!already_fresh);
        assert!(fresh.contains("[TAGame.MatchStatsExporter_TA]"));
        assert!(fresh.contains("Port=49123"));
        assert!(fresh.contains("PacketSendRate=5"));
    }

    #[test]
    fn tracker_distinguishes_online_match_from_freeplay_replay_and_match_end() {
        let mut t = RlMatchStateTracker::new();
        assert!(!t.in_match());

        // MatchCreated with valid MatchGuid -> InMatch
        let p1 = br#"{"Event":"MatchCreated","Data":{"MatchGuid":"ABC12345"}}"#;
        assert!(t.feed_bytes(p1));

        // UpdateState with stringified Data -> still InMatch
        let p2 = br#"{"Event":"UpdateState","Data":"{\"MatchGuid\":\"ABC12345\",\"bHasWinner\":false,\"bReplay\":false,\"Playlist\":\"RankedDoubles\"}"}"#;
        assert!(t.feed_bytes(p2));

        // Saved replay (bReplay=true) -> NOT in match
        let p3 = br#"{"Event":"UpdateState","Data":{"MatchGuid":"ABC12345","bHasWinner":false,"bReplay":true}}"#;
        assert!(!t.feed_bytes(p3));

        // Back in match, then bHasWinner=true -> NOT in match
        assert!(t.feed_bytes(p2));
        let p4 = br#"{"Event":"UpdateState","Data":{"MatchGuid":"ABC12345","bHasWinner":true,"bReplay":false}}"#;
        assert!(!t.feed_bytes(p4));

        // Freeplay (empty MatchGuid or Freeplay playlist) -> NOT in match
        let p5 = br#"{"Event":"UpdateState","Data":{"MatchGuid":"","bHasWinner":false,"bReplay":false}}"#;
        assert!(!t.feed_bytes(p5));
        let p6 = br#"{"Event":"UpdateState","Data":{"MatchGuid":"FP-1","Playlist":"Freeplay","bHasWinner":false,"bReplay":false}}"#;
        assert!(!t.feed_bytes(p6));
        let p7 = br#"{"Event":"UpdateState","Data":{"MatchGuid":"FP-2","PlaylistId":9,"bHasWinner":false,"bReplay":false}}"#;
        assert!(!t.feed_bytes(p7));

        // MatchCreated then PodiumStart / MatchEnded -> NOT in match
        assert!(t.feed_bytes(p1));
        assert!(!t.feed_bytes(br#"{"Event":"PodiumStart","Data":{"MatchGuid":"ABC12345"}}"#));
        assert!(t.feed_bytes(p1));
        assert!(!t.feed_bytes(br#"{"Event":"MatchEnded","Data":{"MatchGuid":"ABC12345"}}"#));
    }
}
