import type { AudioMixConfig } from '../types/api';

interface TrackChannel {
  audio: HTMLAudioElement;
  gain: GainNode;
}

/**
 * Synchronized 3-track Web Audio API mixer for live preview of isolated Game / Mic / Discord tracks
 * demuxed via FFmpeg `-c copy` while the central `<video>` element stays muted.
 */
export class AudioMixerPreview {
  private ctx: AudioContext | null = null;
  private game: TrackChannel | null = null;
  private mic: TrackChannel | null = null;
  private discord: TrackChannel | null = null;

  load(urls: {
    game: string | null;
    mic: string | null;
    discord: string | null;
  }) {
    this.dispose();
    if (!urls.game && !urls.mic && !urls.discord) return;

    const ctx = new AudioContext();
    this.ctx = ctx;

    const createTrack = (url: string | null): TrackChannel | null => {
      if (!url) return null;
      const audio = new Audio(url);
      audio.crossOrigin = 'anonymous';
      audio.preload = 'auto';
      const source = ctx.createMediaElementSource(audio);
      const gain = ctx.createGain();
      source.connect(gain).connect(ctx.destination);
      return { audio, gain };
    };

    this.game = createTrack(urls.game);
    this.mic = createTrack(urls.mic);
    this.discord = createTrack(urls.discord);
  }

  hasTracks(): boolean {
    return Boolean(this.game || this.mic || this.discord);
  }

  applyMix(mix: AudioMixConfig, globalMute: boolean) {
    const setGain = (ch: TrackChannel | null, vol: number, muted: boolean) => {
      if (!ch) return;
      ch.gain.gain.value = globalMute || muted ? 0 : Math.max(0, Math.min(2, vol));
    };
    setGain(this.game, mix.game_volume, mix.game_muted);
    setGain(this.mic, mix.mic_volume, mix.mic_muted);
    setGain(this.discord, mix.discord_volume, mix.discord_muted);
  }

  setPlaybackRate(rate: number) {
    for (const ch of [this.game, this.mic, this.discord]) {
      if (ch) ch.audio.playbackRate = rate;
    }
  }

  seek(timeSec: number) {
    for (const ch of [this.game, this.mic, this.discord]) {
      if (ch && Math.abs(ch.audio.currentTime - timeSec) > 0.08) {
        ch.audio.currentTime = Math.max(0, timeSec);
      }
    }
  }

  async play(timeSec: number) {
    if (this.ctx && this.ctx.state === 'suspended') {
      await this.ctx.resume().catch(() => {});
    }
    this.seek(timeSec);
    for (const ch of [this.game, this.mic, this.discord]) {
      if (ch) {
        ch.audio.play().catch(() => {});
      }
    }
  }

  pause() {
    for (const ch of [this.game, this.mic, this.discord]) {
      if (ch) ch.audio.pause();
    }
  }

  dispose() {
    this.pause();
    for (const ch of [this.game, this.mic, this.discord]) {
      if (ch) {
        ch.audio.src = '';
        ch.audio.load();
      }
    }
    this.game = null;
    this.mic = null;
    this.discord = null;
    if (this.ctx) {
      this.ctx.close().catch(() => {});
      this.ctx = null;
    }
  }
}
