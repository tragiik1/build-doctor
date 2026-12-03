//! The in-game overlay: a window of its own over Path of Exile 2 (in windowed
//! fullscreen), click-through and never focused, so the game keeps every key
//! and click. It does not touch the game: it reacts when the player copies an
//! item with the game's own Ctrl+C (the clipboard tells it), and to its own
//! hotkey. Nothing is sent to the game and nothing is read from it.

use std::sync::atomic::Ordering;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};

use crate::AppState;

pub const LABEL: &str = "overlay";
/// The campaign run card's own window, at the left of the screen.
pub const ROUTE_LABEL: &str = "overlay-route";
/// Shows or hides the build card (and dismisses an item card).
pub const HOTKEY: &str = "CommandOrControl+Shift+D";
/// Puts the build's stash and vendor search on the clipboard, to paste.
pub const SEARCH_HOTKEY: &str = "CommandOrControl+Shift+F";

/// The overlay's size, in logical pixels, and its gap from the screen's
/// right edge and top (below the game's minimap).
const WIDTH: f64 = 360.0;
const HEIGHT: f64 = 720.0;
const RIGHT: f64 = 24.0;
const TOP: f64 = 300.0;

/// The run card's window: at the left edge, its foot at this share of the
/// screen's height, which is above the game's chat and on the empty wall
/// most scenes have there. The card sits at the foot and grows upward.
const ROUTE_HEIGHT: f64 = 320.0;
const ROUTE_LEFT: f64 = 24.0;
const ROUTE_FOOT: f64 = 0.62;

/// Opens the overlay windows on the primary monitor: the item and build
/// cards at the right, the campaign run card at the left. They are always
/// shown and draw nothing until there is something to show, so they never
/// have to be shown again (showing a window can take focus from the game).
pub fn create(app: &AppHandle) -> tauri::Result<()> {
    let screen = app.primary_monitor()?.map(|m| {
        let scale = m.scale_factor();
        let size = m.size().to_logical::<f64>(scale);
        let origin = m.position().to_logical::<f64>(scale);
        (origin.x, origin.y, size.width, size.height)
    });
    let (x, y) = match screen {
        Some((left, top, width, _)) => (left + width - WIDTH - RIGHT, top + TOP),
        None => (0.0, TOP),
    };
    open(app, LABEL, "overlay.html", (WIDTH, HEIGHT), (x, y))?;
    let (x, y) = match screen {
        Some((left, top, _, height)) => (
            left + ROUTE_LEFT,
            top + (height * ROUTE_FOOT - ROUTE_HEIGHT).max(0.0),
        ),
        None => (ROUTE_LEFT, 0.0),
    };
    open(
        app,
        ROUTE_LABEL,
        "route.html",
        (WIDTH, ROUTE_HEIGHT),
        (x, y),
    )
}

/// One click-through overlay window that never takes focus.
fn open(
    app: &AppHandle,
    label: &str,
    page: &str,
    (width, height): (f64, f64),
    (x, y): (f64, f64),
) -> tauri::Result<()> {
    let window = WebviewWindowBuilder::new(app, label, WebviewUrl::App(page.into()))
        .title("Mirrorbound overlay")
        .inner_size(width, height)
        .position(x, y)
        .transparent(true)
        .decorations(false)
        .shadow(false)
        .resizable(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .focused(false)
        .focusable(false)
        .visible(true)
        .build()?;
    window.set_ignore_cursor_events(true)?;
    Ok(())
}

/// Registers the overlay's hotkeys with the system. A key can be briefly
/// held by the copy of the app that is closing (after "Update and
/// restart"), so each is tried for a few seconds; a key another program
/// keeps is given up and named on the overlay page. The app runs either way.
pub fn register_hotkeys(app: AppHandle) {
    use tauri_plugin_global_shortcut::GlobalShortcutExt;
    std::thread::spawn(move || {
        for key in [HOTKEY, SEARCH_HOTKEY] {
            let mut registered = false;
            for _ in 0..20 {
                if app.global_shortcut().register(key).is_ok() {
                    registered = true;
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(250));
            }
            if !registered {
                eprintln!("The hotkey {key} is held by another program.");
                if let Ok(mut taken) = app.state::<AppState>().hotkeys_taken.lock() {
                    taken.push(key);
                }
            }
        }
    });
}

/// Set while a route key is being chosen in Settings.
pub static ROUTE_KEYS_PAUSED: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// Holds the route's next and back keys while a run is going (the player's
/// choice, from Settings), and releases them otherwise, so they stay free
/// for the game and other programs the rest of the time. A key another
/// program holds is left to it (the buttons on the Campaign page still
/// work).
pub fn route_hotkeys(app: &AppHandle, on: bool) {
    use tauri_plugin_global_shortcut::GlobalShortcutExt;
    // Let go while the player picks a new key in Settings, or the key they
    // press would be caught here instead of reaching the page.
    let on = on && !ROUTE_KEYS_PAUSED.load(Ordering::SeqCst);
    // The keys held now. Only a change does anything: most calls (every
    // step) leave the keys as they are.
    static HELD: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
    let Ok(mut held) = HELD.lock() else { return };
    let wanted: Vec<String> = if on {
        let (next, back) = app.state::<AppState>().settings.route_keys();
        vec![next, back]
    } else {
        Vec::new()
    };
    if *held == wanted {
        return;
    }
    // Side buttons go to the mouse hook; keys to the hotkey plugin.
    let button = |i: usize| wanted.get(i).and_then(|k| crate::mouse::button(k));
    crate::mouse::watch(app, button(0), button(1));
    let keys = app.global_shortcut();
    for key in held
        .iter()
        .filter(|k| !wanted.contains(k) && crate::mouse::button(k).is_none())
    {
        let _ = keys.unregister(key.as_str());
    }
    for key in wanted
        .iter()
        .filter(|k| !held.contains(k) && crate::mouse::button(k).is_none())
    {
        if let Err(err) = keys.register(key.as_str()) {
            eprintln!("The route hotkey {key} is held by another program: {err}");
        }
    }
    *held = wanted;
}

/// What the overlay is told about a copied item, with which copy it is
/// about: checks run in parallel, so a slow check of an earlier copy must
/// not replace the verdict on the latest one.
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemMessage {
    pub copy: u64,
    #[serde(flatten)]
    pub event: ItemEvent,
}

#[derive(Clone, Serialize)]
#[serde(tag = "status", rename_all = "camelCase")]
pub enum ItemEvent {
    /// Being checked: the item's name and rarity as the game wrote them,
    /// and its text (for the main window's Items page).
    Checking {
        name: String,
        rarity: String,
        text: String,
    },
    Done {
        check: analysis::ItemCheck,
    },
    Failed {
        name: String,
        rarity: String,
        error: String,
    },
}

/// Whether `text` is an item copied from Path of Exile 2: its first line
/// is the item class, and a separator follows the name lines.
pub fn is_item(text: &str) -> bool {
    let text = text.trim_start();
    text.starts_with("Item Class:") && text.contains("--------")
}

/// The name and rarity lines of a copied item: "Rarity: Rare" then the
/// name (and the base, for rare and unique items).
pub fn name_of(text: &str) -> (String, String) {
    let mut lines = text.lines().map(str::trim).filter(|l| !l.is_empty());
    let mut rarity = String::new();
    for line in lines.by_ref() {
        if let Some(r) = line.strip_prefix("Rarity:") {
            rarity = r.trim().to_owned();
            break;
        }
    }
    let name: Vec<&str> = lines.take_while(|l| !l.starts_with("--------")).collect();
    (name.join(", "), rarity)
}

/// Checks an item the player copied, when the overlay is on and a build is
/// open, telling the overlay and the main window as it goes.
pub fn on_copied(app: &AppHandle, text: String) {
    let state = app.state::<AppState>();
    if !state.overlay_on.load(Ordering::SeqCst) || !is_item(&text) {
        return;
    }
    let (name, rarity) = name_of(&text);
    static COPIES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let copy = COPIES.fetch_add(1, Ordering::SeqCst) + 1;
    let send = |event: ItemEvent| {
        let _ = app.emit("overlay-item", ItemMessage { copy, event });
    };
    let (Ok(pool), Ok(xml)) = (crate::pool(&state), crate::build(&state)) else {
        send(ItemEvent::Failed {
            name,
            rarity,
            error: "Open a build in Mirrorbound to check items against it.".into(),
        });
        return;
    };
    send(ItemEvent::Checking {
        name: name.clone(),
        rarity: rarity.clone(),
        text: text.clone(),
    });
    match analysis::item_check(&pool, &xml, &text) {
        Ok(check) => send(ItemEvent::Done { check }),
        Err(err) => send(ItemEvent::Failed {
            name,
            rarity,
            error: err.to_string(),
        }),
    }
}

/// What the overlay is told when the search hotkey is pressed.
#[derive(Clone, Serialize)]
#[serde(tag = "status", rename_all = "camelCase")]
pub enum SearchEvent {
    Copied { search: analysis::Search },
    Failed { error: String },
}

/// Writes `text` to the clipboard through one handle kept for the app's
/// lifetime: on Linux a clipboard's text lasts only as long as the program
/// that set it holds it.
fn write_clipboard(text: &str) -> Result<(), arboard::Error> {
    static CLIPBOARD: std::sync::OnceLock<std::sync::Mutex<Option<arboard::Clipboard>>> =
        std::sync::OnceLock::new();
    let mut slot = CLIPBOARD
        .get_or_init(|| std::sync::Mutex::new(None))
        .lock()
        .map_err(|_| arboard::Error::ClipboardOccupied)?;
    if slot.is_none() {
        *slot = Some(arboard::Clipboard::new()?);
    }
    slot.as_mut().expect("set above").set_text(text.to_owned())
}

/// Puts the open build's search on the clipboard for the player to paste
/// into a vendor or stash search, and tells the overlay. Nothing is typed
/// into the game.
pub fn copy_search(app: &AppHandle) {
    let state = app.state::<AppState>();
    let found = state.results.lock().ok().and_then(|r| {
        let overview = r.overview.as_ref()?;
        let diagnosis = r.diagnosis.as_ref()?;
        Some(analysis::brief(overview, diagnosis, r.realistic.as_ref()).search)
    });
    let event = match found {
        None => SearchEvent::Failed {
            error: "Open a build in Mirrorbound and let its plan finish first.".into(),
        },
        Some(None) => SearchEvent::Failed {
            error: "Your build needs none of the stats a search can find.".into(),
        },
        Some(Some(search)) => match write_clipboard(&search.text) {
            Ok(()) => SearchEvent::Copied { search },
            Err(err) => SearchEvent::Failed {
                error: format!("The clipboard could not be written: {err}"),
            },
        },
    };
    let _ = app.emit_to(LABEL, "overlay-search", event);
}

/// Watches the clipboard on a thread of its own for as long as the app runs.
/// The system says when it changes (no polling); the text is read then.
pub fn watch_clipboard(app: AppHandle) {
    struct Handler {
        app: AppHandle,
        /// The last item text and when it came: the same text again within
        /// a moment is a tool rewriting the clipboard, not a new copy (the
        /// same item copied again later is checked again).
        last: Option<(String, std::time::Instant)>,
    }
    impl clipboard_master::ClipboardHandler for Handler {
        fn on_clipboard_change(&mut self) -> clipboard_master::CallbackResult {
            let text = arboard::Clipboard::new()
                .and_then(|mut c| c.get_text())
                .unwrap_or_default();
            let repeat = self.last.as_ref().is_some_and(|(last, at)| {
                *last == text && at.elapsed() < std::time::Duration::from_secs(1)
            });
            if !repeat && is_item(&text) {
                self.last = Some((text.clone(), std::time::Instant::now()));
                let app = self.app.clone();
                std::thread::spawn(move || on_copied(&app, text));
            }
            clipboard_master::CallbackResult::Next
        }

        fn on_clipboard_error(&mut self, _: std::io::Error) -> clipboard_master::CallbackResult {
            clipboard_master::CallbackResult::Next
        }
    }
    std::thread::spawn(
        move || match clipboard_master::Master::new(Handler { app, last: None }) {
            Ok(mut master) => {
                if let Err(err) = master.run() {
                    eprintln!("The overlay stopped watching the clipboard: {err}");
                }
            }
            Err(err) => eprintln!("The overlay cannot watch the clipboard: {err}"),
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    const RING: &str = "Item Class: Rings\r\nRarity: Rare\r\nGhoul Hold\r\nGold Ring\r\n--------\r\nRequires: Level 40\r\n--------\r\n+12% to Fire Resistance\r\n";

    #[test]
    fn knows_a_copied_item_and_its_name() {
        assert!(is_item(RING));
        assert!(!is_item("Item Class: but no separator"));
        assert!(!is_item("https://pobb.in/abc"));
        assert_eq!(
            name_of(RING),
            ("Ghoul Hold, Gold Ring".into(), "Rare".into())
        );
        let magic = "Item Class: Rings\nRarity: Magic\nSapphire Ring of the Seal\n--------\n";
        assert_eq!(name_of(magic).0, "Sapphire Ring of the Seal");
    }

    #[test]
    fn tells_which_copy_an_event_is_about() {
        let message = ItemMessage {
            copy: 3,
            event: ItemEvent::Failed {
                name: "Ghoul Hold".into(),
                rarity: "Rare".into(),
                error: "no build".into(),
            },
        };
        let json = serde_json::to_value(message).unwrap();
        assert_eq!(json["copy"], 3);
        assert_eq!(json["status"], "failed");
        assert_eq!(json["name"], "Ghoul Hold");
    }
}
