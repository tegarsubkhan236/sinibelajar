//! API keys live in the Windows Credential Manager only.
//! Error messages never include the key itself.

const SERVICE: &str = "sinibelajar";
const FISH_USER: &str = "fish-audio";
const GEMINI_USER: &str = "gemini";
const YOUTUBE_ID_USER: &str = "youtube-client-id";
const YOUTUBE_SECRET_USER: &str = "youtube-client-secret";
const YOUTUBE_REFRESH_USER: &str = "youtube-refresh-token";
const LOTTIEFILES_REFRESH_USER: &str = "lottiefiles-refresh-token";

fn entry(service: &str, user: &str) -> Result<keyring::Entry, String> {
    keyring::Entry::new(service, user)
        .map_err(|e| format!("Gagal mengakses penyimpanan kredensial: {e}"))
}

fn set(service: &str, user: &str, key: &str) -> Result<(), String> {
    let key = key.trim();
    if key.is_empty() {
        return Err("API key tidak boleh kosong".to_string());
    }
    entry(service, user)?
        .set_password(key)
        .map_err(|e| format!("Gagal menyimpan API key: {e}"))
}

fn get(service: &str, user: &str) -> Result<Option<String>, String> {
    match entry(service, user)?.get_password() {
        Ok(key) => Ok(Some(key)),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(e) => Err(format!("Gagal membaca API key: {e}")),
    }
}

fn delete(service: &str, user: &str) -> Result<(), String> {
    match entry(service, user)?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(format!("Gagal menghapus API key: {e}")),
    }
}

pub fn set_fish_key(key: &str) -> Result<(), String> {
    set(SERVICE, FISH_USER, key)
}

/// The user's own Google OAuth client (from Google Cloud Console).
pub fn set_youtube_client(id: &str, secret: &str) -> Result<(), String> {
    set(SERVICE, YOUTUBE_ID_USER, id)?;
    set(SERVICE, YOUTUBE_SECRET_USER, secret)
}

pub fn get_youtube_client() -> Result<Option<(String, String)>, String> {
    let id = get(SERVICE, YOUTUBE_ID_USER)?;
    let secret = get(SERVICE, YOUTUBE_SECRET_USER)?;
    Ok(id.zip(secret))
}

pub fn set_youtube_refresh_token(token: &str) -> Result<(), String> {
    set(SERVICE, YOUTUBE_REFRESH_USER, token)
}

pub fn get_youtube_refresh_token() -> Result<Option<String>, String> {
    get(SERVICE, YOUTUBE_REFRESH_USER)
}

pub fn clear_youtube_refresh_token() -> Result<(), String> {
    delete(SERVICE, YOUTUBE_REFRESH_USER)
}

/// The LottieFiles login's refresh token. It rotates, so each new one replaces the old.
pub fn set_lottiefiles_refresh_token(token: &str) -> Result<(), String> {
    set(SERVICE, LOTTIEFILES_REFRESH_USER, token)
}

pub fn get_lottiefiles_refresh_token() -> Result<Option<String>, String> {
    get(SERVICE, LOTTIEFILES_REFRESH_USER)
}

pub fn clear_lottiefiles_refresh_token() -> Result<(), String> {
    delete(SERVICE, LOTTIEFILES_REFRESH_USER)
}

pub fn get_fish_key() -> Result<Option<String>, String> {
    get(SERVICE, FISH_USER)
}

/// The Gemini API key, for anime actor pictures (optional).
pub fn set_gemini_key(key: &str) -> Result<(), String> {
    set(SERVICE, GEMINI_USER, key)
}

pub fn get_gemini_key() -> Result<Option<String>, String> {
    get(SERVICE, GEMINI_USER)
}

/// Forgets the Gemini key: actors are drawn by Claude again.
pub fn clear_gemini_key() -> Result<(), String> {
    delete(SERVICE, GEMINI_USER)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SERVICE: &str = "sinibelajar-test";
    const USER: &str = "unit-test";
    const BLANK_USER: &str = "unit-test-blank";

    #[test]
    fn missing_key_is_none_then_round_trips() {
        delete(SERVICE, USER).unwrap();
        assert_eq!(get(SERVICE, USER).unwrap(), None);

        set(SERVICE, USER, "kunci-satu").unwrap();
        assert_eq!(get(SERVICE, USER).unwrap().as_deref(), Some("kunci-satu"));

        set(SERVICE, USER, "kunci-dua").unwrap();
        assert_eq!(get(SERVICE, USER).unwrap().as_deref(), Some("kunci-dua"));

        delete(SERVICE, USER).unwrap();
        assert_eq!(get(SERVICE, USER).unwrap(), None);
    }

    #[test]
    fn blank_key_is_rejected() {
        assert!(set(SERVICE, BLANK_USER, "   ").is_err());
        assert_eq!(get(SERVICE, BLANK_USER).unwrap(), None);
    }
}
