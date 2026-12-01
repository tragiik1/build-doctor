//! The player's Anthropic API key for the AI coach. It is kept in Windows
//! Credential Manager (encrypted for the Windows account), never in a file.
//! Without a saved key, `ANTHROPIC_API_KEY` from the environment is used.

use serde::Serialize;

#[cfg(windows)]
const SERVICE: &str = "Mirrorbound";
#[cfg(windows)]
const USER: &str = "Anthropic API key";
/// Where keys were saved before the rename: moved to `SERVICE` when read.
#[cfg(windows)]
const OLD_SERVICE: &str = "Build Doctor";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Source {
    Saved,
    Environment,
}

/// The key to use, and where it came from.
pub fn get() -> Option<(String, Source)> {
    saved().map(|k| (k, Source::Saved)).or_else(|| {
        std::env::var("ANTHROPIC_API_KEY")
            .ok()
            .filter(|k| !k.trim().is_empty())
            .map(|k| (k, Source::Environment))
    })
}

#[cfg(windows)]
fn entry_in(service: &str) -> Result<keyring::Entry, String> {
    keyring::Entry::new(service, USER).map_err(|e| format!("Windows Credential Manager: {e}"))
}

#[cfg(windows)]
fn entry() -> Result<keyring::Entry, String> {
    entry_in(SERVICE)
}

#[cfg(windows)]
fn saved() -> Option<String> {
    if let Ok(key) = entry().ok()?.get_password() {
        return Some(key);
    }
    // A key saved before the rename: moved under the new name.
    let old = entry_in(OLD_SERVICE).ok()?;
    let key = old.get_password().ok()?;
    if entry()
        .and_then(|e| e.set_password(&key).map_err(|e| e.to_string()))
        .is_ok()
    {
        let _ = old.delete_credential();
    }
    Some(key)
}

#[cfg(not(windows))]
fn saved() -> Option<String> {
    None
}

/// Saves `key`, replacing any saved one.
pub fn save(key: &str) -> Result<(), String> {
    let key = key.trim();
    if key.is_empty() || key.chars().any(char::is_whitespace) {
        return Err("Paste the whole key, without spaces.".into());
    }
    #[cfg(windows)]
    {
        entry()?
            .set_password(key)
            .map_err(|e| format!("Could not save the key: {e}"))
    }
    #[cfg(not(windows))]
    {
        Err("Saving a key needs Windows. Set ANTHROPIC_API_KEY instead.".into())
    }
}

/// Removes the saved key, if any.
pub fn remove() -> Result<(), String> {
    #[cfg(windows)]
    {
        // One saved before the rename goes too.
        if let Ok(old) = entry_in(OLD_SERVICE) {
            let _ = old.delete_credential();
        }
        match entry()?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(format!("Could not remove the key: {e}")),
        }
    }
    #[cfg(not(windows))]
    {
        Ok(())
    }
}
