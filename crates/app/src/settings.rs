//! The app's own settings (`settings.json` in the data folder) and its
//! Windows shortcuts: the Start menu, the desktop, and starting with
//! Windows (a shortcut in the Startup folder that starts the app in the
//! tray). Shortcuts are plain `.lnk` files the app writes and removes; one
//! that exists is rewritten at every start, so it follows the app if its
//! folder moves.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

/// The argument the start-with-Windows shortcut passes: start in the tray,
/// without showing the window.
pub const IN_TRAY: &str = "--tray";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Stored {
    /// Closing the window keeps the app running in the tray (so the
    /// overlay keeps working while the game runs).
    close_to_tray: bool,
    /// The player answered the "add to the Start menu" offer.
    shortcuts_offered: bool,
    /// The campaign route's next and previous step keys (accelerators the
    /// hotkey plugin reads, such as "NumpadAdd" or "Alt+KeyN").
    route_next: String,
    route_back: String,
}

/// The route keys at first start: the numpad, which the game leaves free
/// and most speedrun splitters use.
pub const ROUTE_NEXT: &str = "NumpadAdd";
pub const ROUTE_BACK: &str = "NumpadSubtract";

impl Default for Stored {
    fn default() -> Self {
        Self {
            close_to_tray: true,
            shortcuts_offered: false,
            route_next: ROUTE_NEXT.into(),
            route_back: ROUTE_BACK.into(),
        }
    }
}

/// Which route key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RouteKey {
    Next,
    Back,
}

/// Keys the app holds for something else, which a route key cannot take.
const TAKEN: [&str; 2] = [crate::overlay::HOTKEY, crate::overlay::SEARCH_HOTKEY];

/// Checks a key the player chose and gives it in one spelling, so the same
/// key is always stored the same way.
pub fn route_key(key: &str) -> Result<String, String> {
    use tauri_plugin_global_shortcut::Shortcut;
    let key = key.trim();
    // A mouse side button: watched by the mouse hook, not a hotkey.
    if crate::mouse::BUTTONS.contains(&key) {
        return Ok(key.to_string());
    }
    let parsed: Shortcut = key
        .parse()
        .map_err(|_| format!("{key} cannot be used as a hotkey."))?;
    if parsed.mods.is_empty()
        && matches!(
            parsed.key,
            tauri_plugin_global_shortcut::Code::Escape
                | tauri_plugin_global_shortcut::Code::Enter
                | tauri_plugin_global_shortcut::Code::Space
                | tauri_plugin_global_shortcut::Code::Tab
                | tauri_plugin_global_shortcut::Code::Backspace
        )
    {
        return Err("That key is needed in the game. Choose another.".into());
    }
    let same = |other: &str| {
        other
            .parse::<Shortcut>()
            .is_ok_and(|o| o.id() == parsed.id())
    };
    if TAKEN.iter().any(|t| same(t)) {
        return Err("Mirrorbound already uses that key for the overlay.".into());
    }
    Ok(key.to_string())
}

pub struct Settings {
    path: PathBuf,
    stored: Mutex<Stored>,
}

/// What the Settings page shows.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct View {
    pub close_to_tray: bool,
    pub shortcuts_offered: bool,
    /// Shortcuts can be made here (Windows).
    pub shortcuts_supported: bool,
    pub start_menu: bool,
    pub desktop: bool,
    pub start_with_windows: bool,
    pub data_folder: String,
    pub route_next: String,
    pub route_back: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Shortcut {
    StartMenu,
    Desktop,
    StartWithWindows,
}

impl Shortcut {
    const ALL: [Shortcut; 3] = [Self::StartMenu, Self::Desktop, Self::StartWithWindows];

    /// Where its `.lnk` file goes, when the system has that folder.
    fn path(self) -> Option<PathBuf> {
        let programs =
            || dirs::data_dir().map(|d| d.join(r"Microsoft\Windows\Start Menu\Programs"));
        let dir = match self {
            Self::StartMenu => programs(),
            Self::Desktop => dirs::desktop_dir(),
            Self::StartWithWindows => programs().map(|p| p.join("Startup")),
        }?;
        Some(dir.join("Mirrorbound.lnk"))
    }

    fn exists(self) -> bool {
        cfg!(windows) && self.path().is_some_and(|p| p.is_file())
    }
}

impl Settings {
    pub fn new(data_root: &Path) -> Self {
        let path = data_root.join("settings.json");
        let stored = fs::read_to_string(&path)
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default();
        Self {
            path,
            stored: Mutex::new(stored),
        }
    }

    pub fn close_to_tray(&self) -> bool {
        self.stored.lock().map(|s| s.close_to_tray).unwrap_or(true)
    }

    fn change(&self, f: impl FnOnce(&mut Stored)) -> Result<(), String> {
        let mut stored = self.stored.lock().map_err(|e| e.to_string())?;
        f(&mut stored);
        let text = serde_json::to_string_pretty(&*stored).map_err(|e| e.to_string())?;
        fs::write(&self.path, text).map_err(|e| format!("Cannot save the settings: {e}"))
    }

    pub fn set_close_to_tray(&self, on: bool) -> Result<(), String> {
        self.change(|s| s.close_to_tray = on)
    }

    /// The route keys: next, then back.
    pub fn route_keys(&self) -> (String, String) {
        self.stored
            .lock()
            .map(|s| (s.route_next.clone(), s.route_back.clone()))
            .unwrap_or_else(|_| (ROUTE_NEXT.into(), ROUTE_BACK.into()))
    }

    pub fn set_route_key(&self, which: RouteKey, key: &str) -> Result<(), String> {
        let key = route_key(key)?;
        let (next, back) = self.route_keys();
        let other = if which == RouteKey::Next { back } else { next };
        let id = |k: &str| {
            use tauri_plugin_global_shortcut::Shortcut;
            k.parse::<Shortcut>().ok().map(|s| s.id())
        };
        if other == key || route_key(&other).is_ok_and(|o| id(&o).is_some() && id(&o) == id(&key)) {
            return Err("Next step and previous step need different keys.".into());
        }
        self.change(|s| match which {
            RouteKey::Next => s.route_next = key,
            RouteKey::Back => s.route_back = key,
        })
    }

    pub fn mark_offered(&self) -> Result<(), String> {
        self.change(|s| s.shortcuts_offered = true)
    }

    pub fn view(&self) -> View {
        let stored = self.stored.lock().map(|s| s.clone()).unwrap_or_default();
        View {
            route_next: stored.route_next.clone(),
            route_back: stored.route_back.clone(),
            close_to_tray: stored.close_to_tray,
            shortcuts_offered: stored.shortcuts_offered,
            shortcuts_supported: cfg!(windows),
            start_menu: Shortcut::StartMenu.exists(),
            desktop: Shortcut::Desktop.exists(),
            start_with_windows: Shortcut::StartWithWindows.exists(),
            data_folder: self
                .path
                .parent()
                .map(|p| p.display().to_string())
                .unwrap_or_default(),
        }
    }
}

/// Adds or removes a shortcut to the running app.
pub fn set_shortcut(kind: Shortcut, on: bool) -> Result<(), String> {
    let path = kind
        .path()
        .ok_or("Windows did not say where that folder is.")?;
    if !on {
        return match fs::remove_file(&path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(format!("Cannot remove the shortcut: {e}")),
        };
    }
    write_shortcut(kind, &path)
}

/// Rewrites every shortcut that exists, so each points at this copy of the
/// app (after the folder moved, or a copy from before a rename).
pub fn refresh_shortcuts() {
    for kind in Shortcut::ALL {
        if let Some(path) = kind.path().filter(|p| p.is_file()) {
            let _ = write_shortcut(kind, &path);
        }
    }
}

#[cfg(windows)]
fn write_shortcut(kind: Shortcut, path: &Path) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| format!("Cannot find the app: {e}"))?;
    let mut link =
        mslnk::ShellLink::new(&exe).map_err(|e| format!("Cannot make the shortcut: {e}"))?;
    link.set_name(Some("Mirrorbound".into()));
    link.set_working_dir(exe.parent().map(|d| d.display().to_string()));
    link.set_icon_location(Some(exe.display().to_string()));
    if kind == Shortcut::StartWithWindows {
        link.set_arguments(Some(IN_TRAY.into()));
    }
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|e| format!("Cannot make the shortcut: {e}"))?;
    }
    link.create_lnk(path)
        .map_err(|e| format!("Cannot make the shortcut: {e}"))
}

#[cfg(not(windows))]
fn write_shortcut(_: Shortcut, _: &Path) -> Result<(), String> {
    Err("Shortcuts are made on Windows only.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_settings_and_defaults_to_the_tray() {
        let dir = std::env::temp_dir().join(format!("mb-settings-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let s = Settings::new(&dir);
        assert!(s.close_to_tray(), "the overlay keeps working when closed");
        s.set_close_to_tray(false).unwrap();
        s.mark_offered().unwrap();
        let again = Settings::new(&dir);
        assert!(!again.close_to_tray());
        assert!(again.view().shortcuts_offered);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn route_keys_default_to_the_numpad_and_can_change() {
        let dir = std::env::temp_dir().join(format!("mb-keys-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let s = Settings::new(&dir);
        assert_eq!(
            s.route_keys(),
            ("NumpadAdd".into(), "NumpadSubtract".into())
        );
        s.set_route_key(RouteKey::Next, "F9").unwrap();
        s.set_route_key(RouteKey::Back, "Alt+KeyB").unwrap();
        assert_eq!(
            Settings::new(&dir).route_keys(),
            ("F9".into(), "Alt+KeyB".into())
        );
        // Refused: the same key twice, keys the game needs, the overlay's
        // own keys, and what is not a key.
        assert!(s.set_route_key(RouteKey::Back, "F9").is_err());
        assert!(s.set_route_key(RouteKey::Next, "Escape").is_err());
        assert!(
            s.set_route_key(RouteKey::Next, "Control+Shift+KeyD")
                .is_err()
        );
        assert!(s.set_route_key(RouteKey::Next, "Banana").is_err());
        assert_eq!(s.route_keys(), ("F9".into(), "Alt+KeyB".into()));
        // A mouse side button, for either; not the same one for both.
        s.set_route_key(RouteKey::Next, "Mouse5").unwrap();
        assert!(s.set_route_key(RouteKey::Back, "Mouse5").is_err());
        s.set_route_key(RouteKey::Back, "Mouse4").unwrap();
        assert_eq!(s.route_keys(), ("Mouse5".into(), "Mouse4".into()));
        fs::remove_dir_all(dir).unwrap();
    }
}
