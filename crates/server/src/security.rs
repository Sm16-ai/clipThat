use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes256Gcm, Nonce};
use argon2::password_hash::rand_core::OsRng;
use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use argon2::{Algorithm, Argon2, Params, Version};
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use chrono::Utc;
use hmac::{Hmac, Mac};
use rand::RngCore;
use sha2::{Digest, Sha256};
use std::collections::{HashMap, VecDeque};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::error::{ApiError, ApiResult};

type HmacSha256 = Hmac<Sha256>;

pub fn hash_password(password: &str) -> ApiResult<String> {
    let salt = SaltString::generate(&mut OsRng);
    let argon2 = Argon2::new(Algorithm::Argon2id, Version::V0x13, Params::default());
    argon2
        .hash_password(password.as_bytes(), &salt)
        .map(|h| h.to_string())
        .map_err(|e| ApiError::Internal(format!("Argon2 hash failed: {e}")))
}

pub fn verify_password(password: &str, hash: &str) -> bool {
    let Ok(parsed) = PasswordHash::new(hash) else {
        return false;
    };
    Argon2::default()
        .verify_password(password.as_bytes(), &parsed)
        .is_ok()
}

pub fn generate_random_token(num_bytes: usize) -> String {
    let mut buf = vec![0u8; num_bytes];
    rand::thread_rng().fill_bytes(&mut buf);
    URL_SAFE_NO_PAD.encode(buf)
}

pub fn hash_token(raw_token: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(raw_token.as_bytes());
    hex::encode(hasher.finalize())
}

pub fn build_session_cookie(raw_token: &str, secure: bool, max_age_secs: i64) -> String {
    let mut cookie = format!(
        "clipthat_session={}; Path=/; HttpOnly; SameSite=Lax; Max-Age={}",
        raw_token, max_age_secs
    );
    if secure {
        cookie.push_str("; Secure");
    }
    cookie
}

pub fn clear_session_cookie(secure: bool) -> String {
    build_session_cookie("", secure, 0)
}

pub fn sign_media_url(
    secret: &str,
    media_id: &str,
    kind: &str,
    user_id: &str,
    ttl_secs: i64,
) -> (i64, String) {
    let exp = Utc::now().timestamp() + ttl_secs;
    let sig = compute_media_sig(secret, media_id, kind, user_id, exp);
    (exp, sig)
}

pub fn verify_media_sig(
    secret: &str,
    media_id: &str,
    kind: &str,
    user_id: &str,
    exp: i64,
    sig: &str,
) -> bool {
    if Utc::now().timestamp() > exp {
        return false;
    }
    let expected = compute_media_sig(secret, media_id, kind, user_id, exp);
    constant_time_eq(expected.as_bytes(), sig.as_bytes())
}

fn compute_media_sig(secret: &str, media_id: &str, kind: &str, user_id: &str, exp: i64) -> String {
    let mut mac =
        <HmacSha256 as Mac>::new_from_slice(secret.as_bytes()).expect("HMAC accepts any key length");
    mac.update(format!("{media_id}:{kind}:{user_id}:{exp}").as_bytes());
    hex::encode(mac.finalize().into_bytes())
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

fn derive_aes_key(secret: &str) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(secret.as_bytes());
    let result = hasher.finalize();
    let mut key = [0u8; 32];
    key.copy_from_slice(&result);
    key
}

pub fn encrypt_secret(secret: &str, plaintext: &str) -> ApiResult<String> {
    let key = derive_aes_key(secret);
    let cipher = Aes256Gcm::new_from_slice(&key)
        .map_err(|e| ApiError::Internal(format!("AES key init error: {e}")))?;
    let mut nonce_bytes = [0u8; 12];
    rand::thread_rng().fill_bytes(&mut nonce_bytes);
    let nonce = Nonce::from_slice(&nonce_bytes);
    let ciphertext = cipher
        .encrypt(nonce, plaintext.as_bytes())
        .map_err(|e| ApiError::Internal(format!("AES encrypt error: {e}")))?;
    let mut combined = Vec::with_capacity(12 + ciphertext.len());
    combined.extend_from_slice(&nonce_bytes);
    combined.extend_from_slice(&ciphertext);
    Ok(URL_SAFE_NO_PAD.encode(combined))
}

pub fn decrypt_secret(secret: &str, encoded: &str) -> ApiResult<String> {
    let combined = URL_SAFE_NO_PAD
        .decode(encoded)
        .map_err(|e| ApiError::Internal(format!("Base64 decode error: {e}")))?;
    if combined.len() < 13 {
        return Err(ApiError::Internal("Ciphertext trop court".to_string()));
    }
    let (nonce_bytes, ciphertext) = combined.split_at(12);
    let key = derive_aes_key(secret);
    let cipher = Aes256Gcm::new_from_slice(&key)
        .map_err(|e| ApiError::Internal(format!("AES key init error: {e}")))?;
    let plaintext = cipher
        .decrypt(Nonce::from_slice(nonce_bytes), ciphertext)
        .map_err(|e| ApiError::Internal(format!("AES decrypt error: {e}")))?;
    String::from_utf8(plaintext)
        .map_err(|e| ApiError::Internal(format!("UTF-8 decode error: {e}")))
}

pub struct LoginRateLimiter {
    max_attempts: usize,
    window: Duration,
    entries: Mutex<HashMap<String, VecDeque<Instant>>>,
}

impl LoginRateLimiter {
    pub fn new(max_attempts: usize, window_secs: u64) -> Self {
        Self {
            max_attempts,
            window: Duration::from_secs(window_secs),
            entries: Mutex::new(HashMap::new()),
        }
    }

    pub fn check(&self, key: &str) -> Result<(), ApiError> {
        let mut map = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        let now = Instant::now();
        let queue = map.entry(key.to_string()).or_default();
        while let Some(&front) = queue.front() {
            if now.duration_since(front) > self.window {
                queue.pop_front();
            } else {
                break;
            }
        }
        if queue.len() >= self.max_attempts {
            return Err(ApiError::TooManyRequests(
                "Trop de tentatives de connexion. Réessayez dans une minute.".to_string(),
            ));
        }
        Ok(())
    }

    pub fn record_failure(&self, key: &str) {
        let mut map = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        let now = Instant::now();
        let queue = map.entry(key.to_string()).or_default();
        while let Some(&front) = queue.front() {
            if now.duration_since(front) > self.window {
                queue.pop_front();
            } else {
                break;
            }
        }
        queue.push_back(now);
    }

    pub fn reset(&self, key: &str) {
        let mut map = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        map.remove(key);
    }

    pub fn check_and_record(&self, key: &str) -> Result<(), ApiError> {
        self.check(key)?;
        self.record_failure(key);
        Ok(())
    }
}
