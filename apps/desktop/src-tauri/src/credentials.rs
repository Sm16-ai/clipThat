const SERVICE_NAME: &str = "ClipThat";
const TOKEN_ACCOUNT: &str = "session_token";

pub fn save_session_token(token: &str) -> Result<(), String> {
    let entry = keyring::Entry::new(SERVICE_NAME, TOKEN_ACCOUNT)
        .map_err(|e| format!("Keyring init failed: {e}"))?;
    entry
        .set_password(token)
        .map_err(|e| format!("Keyring save failed: {e}"))
}

pub fn get_session_token() -> Result<Option<String>, String> {
    let entry = keyring::Entry::new(SERVICE_NAME, TOKEN_ACCOUNT)
        .map_err(|e| format!("Keyring init failed: {e}"))?;
    match entry.get_password() {
        Ok(tok) if !tok.is_empty() => Ok(Some(tok)),
        Ok(_) => Ok(None),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(e) => Err(format!("Keyring read failed: {e}")),
    }
}

pub fn clear_session_token() -> Result<(), String> {
    let entry = keyring::Entry::new(SERVICE_NAME, TOKEN_ACCOUNT)
        .map_err(|e| format!("Keyring init failed: {e}"))?;
    match entry.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(format!("Keyring delete failed: {e}")),
    }
}
