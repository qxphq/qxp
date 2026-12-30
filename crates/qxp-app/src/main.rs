//! The qxp desktop app: the web client from the relay's site in a native
//! window that hides in the tray, with desktop notifications.
//!
//! No bridge to native code: the page runs as in a browser. Notifications
//! are the page's own (the web `Notification` API), shown by WebKitGTK.
//! The one addition: a key from the system keyring, which the page saves
//! its state encrypted with (`stateCrypt` in web/src/main.js).
//!
//! The site is the user's relay, asked for on first start
//! (`~/.config/chat.qxp.app/origin`); it serves the web client too.

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::webview::{NewWindowResponse, PermissionKind, PermissionResponse};
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent};
use webkit2gtk::{LoadEvent, NotificationExt, SecurityOrigin, SettingsExt, WebContextExt, WebViewExt};

/// The relay offered on first start: one of many, not the app's own.
const DEFAULT_ORIGIN: &str = "https://qxp.chat";

/// Where the setup page's form submits. Never resolved: `.invalid` is a
/// reserved top-level domain, and `on_navigation` cancels it.
const SETUP: &str = "https://relay.qxp.invalid/set";

/// Asked on first start and by "Change relay" in the tray: the address of
/// the user's relay, which serves the web client too. Dark, like the
/// splash, and no scripts of its own.
const SETUP_PAGE: &str = concat!(
    "<!doctype html><meta charset=utf-8><title>qxp</title>",
    "<style>html{height:100%;background:#000;color:#ddd;font:16px system-ui,sans-serif}",
    "body{margin:0;height:100%;display:flex;align-items:center;justify-content:center}",
    "form{width:min(420px,80vw);display:flex;flex-direction:column;gap:12px}",
    "h1{margin:0;font-size:20px}p{margin:0;color:#999;line-height:1.4}",
    "input,button{font:inherit;padding:10px 12px;border-radius:8px;border:1px solid #333;background:#111;color:#ddd}",
    "button{border:0;background:#00e29a;color:#000;cursor:pointer}",
    "input:focus{outline:2px solid #00e29a}#e{color:#f66;min-height:1.4em}</style>",
    "<form method=get action='@SETUP@'>",
    "<h1>Your relay</h1>",
    "<p>qxp has no central server. Give the address of the relay you use; it serves this app too.</p>",
    "<input name=origin type=text value='@ORIGIN@' spellcheck=false autocapitalize=none autofocus required>",
    "<button>Continue</button><p id=e></p></form>",
);

/// The setup page with `SETUP` and `DEFAULT_ORIGIN` filled in.
fn setup_page() -> String {
    SETUP_PAGE.replace("@SETUP@", SETUP).replace("@ORIGIN@", DEFAULT_ORIGIN)
}

/// Shown while the web client loads: black, with the logo where the page's
/// own start screen (`.booting` in web/style.css) has it.
const SPLASH: &str = concat!(
    "<!doctype html><style>html{height:100%;background:#000}",
    "body{margin:0;height:100%;box-sizing:border-box;display:flex;align-items:center;justify-content:center;padding-bottom:15vh}",
    "svg{width:84px;height:84px}</style>",
    include_str!("../../../web/icon.svg"),
);

fn main() {
    tauri::Builder::default()
        // A second start shows the running app instead: the web client
        // refuses a second page on the same profile.
        .plugin(tauri_plugin_single_instance::init(|app, _, _| show(app)))
        .setup(|app| {
            open_window(app.handle(), load_origin().as_deref())?;
            tray(app.handle())?;
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("qxp failed to start");
}

/// The window: the web client at `origin`, or the setup page when there is
/// no relay yet.
fn open_window(app: &AppHandle, origin: Option<&str>) -> tauri::Result<WebviewWindow> {
    let Some(origin) = origin else { return setup_window(app) };
    // Opened blank: the page loads once notifications are allowed (below).
    // Marks the app, so the page names this device "qxp app · Linux" (§5.2).
    let mut builder = WebviewWindowBuilder::new(app, "main", WebviewUrl::External("about:blank".parse().unwrap()))
        .initialization_script(format!("if (location.origin === '{origin}') Object.defineProperty(window, 'qxpApp', {{ value: true }});"));
    match state_key() {
        // Set before the page's own scripts run, on the relay's own pages only.
        Ok(key) => {
            let hex: String = key.iter().map(|b| format!("{b:02x}")).collect();
            builder = builder
                .initialization_script(format!("if (location.origin === '{origin}') Object.defineProperty(window, 'qxpStateKey', {{ value: '{hex}' }});"));
        }
        Err(e) => eprintln!("qxp: no key from the system keyring, so the profile is saved unencrypted: {e}"),
    }
    let window = builder
        .title("qxp")
        // Black, not white, before anything is drawn.
        .background_color(tauri::window::Color(0, 0, 0, 255))
        .inner_size(1000.0, 720.0)
        .min_inner_size(320.0, 480.0)
        // Other sites open in the browser, never in this window.
        .on_navigation({
            let origin = origin.to_string();
            move |url| {
                let ours = url.origin().ascii_serialization() == origin || url.scheme() == "about";
                if !ours {
                    open_in_browser(url.as_str());
                }
                ours
            }
        })
        .on_new_window(|url, _| {
            open_in_browser(url.as_str());
            NewWindowResponse::Deny
        })
        .on_permission_request(|_, kind| match kind {
            // Voice messages need the microphone.
            PermissionKind::Notifications | PermissionKind::Microphone => PermissionResponse::Allow,
            _ => PermissionResponse::Deny,
        })
        .build()?;

    let shown = window.clone();
    let downloads_app = app.clone();
    let uri = origin.to_string();
    window.with_webview(move |platform| {
        let view = platform.inner();
        if let Some(settings) = WebViewExt::settings(&view) {
            settings.set_enable_media_stream(true);
        }
        // WebKitGTK keeps no granted notification permission across starts:
        // granted again before the page loads, so `Notification.permission`
        // stays "granted".
        if let Some(context) = view.context() {
            context.initialize_notification_permissions(&[&SecurityOrigin::for_uri(&uri)], &[]);
            // Downloads (a backup, an exported chat, a saved file) ask where
            // to save them: Tauri's own download handling is not used.
            connect_downloads(&context, downloads_app);
        }
        // A click on a notification brings the window back; the page then
        // opens the chat. False: WebKitGTK still shows the notification.
        view.connect_show_notification(move |_, notification| {
            let shown = shown.clone();
            notification.connect_clicked(move |_| present(&shown));
            false
        });
        // The splash first; the web client once it is shown, so the window
        // shows the splash until the web client draws.
        let loaded = std::cell::Cell::new(false);
        view.connect_load_changed(move |view, event| {
            if event == LoadEvent::Finished && !loaded.replace(true) {
                view.load_uri(&uri);
            }
        });
        view.load_html(SPLASH, None);
    })?;
    hide_on_close(&window);
    shortcuts(app, &window)?;
    Ok(window)
}

/// First start, and "Change relay" in the tray: the setup page, asking
/// where the relay is; `on_navigation` takes the answer.
fn setup_window(app: &AppHandle) -> tauri::Result<WebviewWindow> {
    let handle = app.clone();
    let window = WebviewWindowBuilder::new(app, "setup", WebviewUrl::External("about:blank".parse().unwrap()))
        .title("qxp")
        .background_color(tauri::window::Color(0, 0, 0, 255))
        .inner_size(1000.0, 720.0)
        .min_inner_size(320.0, 480.0)
        .on_navigation(move |url| match setup_nav(url) {
            // The page itself: `about:blank`, which `load_html` loads into.
            SetupNav::Show => true,
            SetupNav::Submit => {
                match relay_from(url) {
                    Some(origin) => match save_origin(&origin) {
                        Ok(()) => {
                            if let Some(w) = handle.get_webview_window("setup") {
                                let _ = w.destroy();
                            }
                            if let Err(e) = open_window(&handle, Some(&origin)) {
                                eprintln!("qxp: cannot open the window: {e}");
                            }
                        }
                        // Kept in memory only: say so rather than lose the
                        // choice at the next start without a word.
                        Err(e) => setup_error(&handle, &format!("Cannot save the relay: {e}")),
                    },
                    None => setup_error(&handle, "That is not a relay address: https://relay.example"),
                }
                false
            }
            SetupNav::Elsewhere => {
                open_in_browser(url.as_str());
                false
            }
        })
        .build()?;
    window.with_webview(|platform| platform.inner().load_html(&setup_page(), None))?;
    hide_on_close(&window);
    shortcuts(app, &window)?;
    Ok(window)
}

/// What the setup window does with a navigation.
#[derive(Debug, PartialEq)]
enum SetupNav {
    /// The page itself, `about:blank`: let it load. Refusing it would leave
    /// the window empty.
    Show,
    /// The form's answer, `SETUP`: take the relay from it.
    Submit,
    /// Any other link: to the browser.
    Elsewhere,
}

fn setup_nav(url: &tauri::Url) -> SetupNav {
    if url.scheme() == "about" {
        SetupNav::Show
    } else if url.as_str().starts_with(SETUP) {
        SetupNav::Submit
    } else {
        SetupNav::Elsewhere
    }
}

/// Writes a message into the setup page's `#e`.
fn setup_error(app: &AppHandle, msg: &str) {
    let msg = msg.replace('\\', "\\\\").replace('\'', "\\'");
    if let Some(w) = app.get_webview_window("setup") {
        let _ = w.eval(format!("document.getElementById('e').textContent = '{msg}'"));
    }
}

/// Closing hides to the tray; Quit in its menu ends the app.
fn hide_on_close(window: &WebviewWindow) {
    let hide = window.clone();
    window.on_window_event(move |event| {
        if let WindowEvent::CloseRequested { api, .. } = event {
            api.prevent_close();
            let _ = hide.hide();
        }
    });
}

/// The relay from the setup form's submit URL, normalized: `https://` when
/// no scheme is typed, the host lowered, a trailing `/` dropped.
fn relay_from(url: &tauri::Url) -> Option<String> {
    let typed = url.query_pairs().find(|(k, _)| k == "origin")?.1.trim().to_lowercase();
    let origin = match typed.contains("://") {
        true => typed,
        false => format!("https://{typed}"),
    };
    let origin = origin.trim_end_matches('/').to_string();
    valid_origin(origin)
}

/// A relay origin as `SPEC.md` §2.1 spells it, or none.
fn valid_origin(origin: String) -> Option<String> {
    qxp_protocol::origin::is_valid_origin(&origin).then_some(origin)
}

/// `~/.config/chat.qxp.app/origin`: the relay to load the web client from.
/// None without a home folder: never a world-writable `/tmp` fallback,
/// where another user could plant the origin that gets the state key.
fn origin_file() -> Option<PathBuf> {
    let home = std::env::var_os("HOME").filter(|v| !v.is_empty()).map(PathBuf::from)?;
    let base = std::env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()).map(PathBuf::from).unwrap_or_else(|| home.join(".config"));
    Some(base.join("chat.qxp.app").join("origin"))
}

fn load_origin() -> Option<String> {
    let origin = std::fs::read_to_string(origin_file()?).ok()?.trim().to_string();
    valid_origin(origin)
}

fn save_origin(origin: &str) -> std::io::Result<()> {
    let path = origin_file().ok_or_else(|| std::io::Error::other("no HOME"))?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, format!("{origin}\n"))
}

/// Ctrl+W hides the window to the tray, as closing it does; Ctrl+Q quits.
/// Caught on the window, before the page sees them.
fn shortcuts(app: &AppHandle, window: &WebviewWindow) -> tauri::Result<()> {
    use gtk::gdk::{ModifierType, keys::constants as key};
    use gtk::prelude::*;
    let (app, window) = (app.clone(), window.clone());
    window.gtk_window()?.connect_key_press_event(move |_, event| {
        if !event.state().contains(ModifierType::CONTROL_MASK) {
            return gtk::glib::Propagation::Proceed;
        }
        match event.keyval().to_lower() {
            key::w => _ = window.hide(),
            key::q => app.exit(0),
            _ => return gtk::glib::Propagation::Proceed,
        }
        gtk::glib::Propagation::Stop
    });
    Ok(())
}

/// The key the web client encrypts its saved state with: 32 random bytes
/// in the system keyring (Secret Service: GNOME Keyring, KWallet), made on
/// first use. A locked keyring asks the user to unlock it.
fn state_key() -> Result<Vec<u8>, secret_service::Error> {
    use secret_service::EncryptionType;
    use secret_service::blocking::SecretService;
    use std::collections::HashMap;
    let service = SecretService::connect(EncryptionType::Dh)?;
    let attributes = HashMap::from([("application", "chat.qxp.app"), ("name", "state-key")]);
    let found = service.search_items(attributes.clone())?;
    if let Some(item) = found.unlocked.first().or(found.locked.first()) {
        item.ensure_unlocked()?;
        return item.get_secret();
    }
    let mut key = vec![0u8; 32];
    std::io::Read::read_exact(&mut std::fs::File::open("/dev/urandom").expect("/dev/urandom"), &mut key).expect("/dev/urandom");
    let collection = service.get_default_collection()?;
    collection.ensure_unlocked()?;
    collection.create_item("qxp", attributes, &key, false, "application/octet-stream")?;
    Ok(key)
}

fn tray(app: &AppHandle) -> tauri::Result<()> {
    let show_item = MenuItem::with_id(app, "show", "Show qxp", true, None::<&str>)?;
    let relay_item = MenuItem::with_id(app, "relay", "Change relay", true, None::<&str>)?;
    let quit_item = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&show_item, &relay_item, &quit_item])?;
    let mut builder = TrayIconBuilder::new().tooltip("qxp").menu(&menu).on_menu_event(|app, event| match event.id.as_ref() {
        "show" => show(app),
        "relay" => change_relay(app),
        "quit" => app.exit(0),
        _ => {}
    });
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    builder.build(app)?;
    Ok(())
}

fn show(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main").or_else(|| app.get_webview_window("setup")) {
        present(&window);
    }
}

/// Takes the window back to the setup page: another relay is another site,
/// with its own storage, so the page reloads from there.
fn change_relay(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.destroy();
    }
    // A setup window may still exist, hidden in the tray: reuse it rather
    // than fail on its label and leave nothing on screen.
    if let Some(window) = app.get_webview_window("setup") {
        present(&window);
        return;
    }
    if let Err(e) = setup_window(app) {
        eprintln!("qxp: cannot open the setup page: {e}");
    }
}

fn present(window: &WebviewWindow) {
    let _ = window.unminimize();
    let _ = window.show();
    let _ = window.set_focus();
}

/// A download's state, from the save dialog to the finished file.
#[derive(Default)]
struct Save {
    /// Where the user chose to save it; None while unanswered and once
    /// cancelled.
    path: Option<PathBuf>,
    /// Set when nothing is to be reported: cancelled by the user, or by a
    /// dialog already open for another download.
    cancelled: bool,
    /// Set when WebKitGTK reports the download failed.
    failed: bool,
}

/// Handles downloads on `context` itself rather than through Tauri: each
/// asks where to save it in a save dialog, then the page is told the path
/// for its toast and the folder opens.
fn connect_downloads(context: &webkit2gtk::WebContext, app: AppHandle) {
    use webkit2gtk::{DownloadExt, WebContextExt};
    context.connect_download_started(move |_, download| {
        // The dialog confirms the overwrite itself; WebKitGTK refuses one
        // unless told to allow it.
        download.set_allow_overwrite(true);
        let save = Rc::new(RefCell::new(Save::default()));
        {
            let (app, save) = (app.clone(), save.clone());
            download.connect_decide_destination(move |download, suggested| match ask_where(&app, suggested) {
                Some(path) => {
                    download.set_destination(&path.to_string_lossy());
                    save.borrow_mut().path = Some(path);
                    true
                }
                None => {
                    save.borrow_mut().cancelled = true;
                    download.cancel();
                    false
                }
            });
        }
        {
            let save = save.clone();
            download.connect_failed(move |_, error| {
                let mut save = save.borrow_mut();
                save.failed = true;
                if !save.cancelled {
                    eprintln!("qxp: a download failed: {error}");
                }
            });
        }
        let app_handle = app.clone();
        download.connect_finished(move |_| {
            let save = save.borrow();
            if save.cancelled || save.failed {
                return;
            }
            let Some(path) = save.path.as_deref() else { return };
            if let Some(window) = app_handle.get_webview_window("main") {
                let _ = window.eval(saved_event(path));
            }
            if let Some(dir) = path.parent() {
                open_folder(dir);
            }
        });
    });
}

thread_local! {
    /// False while a save dialog is up: a second download's destination is
    /// decided inside that dialog's nested main loop, and would open a
    /// dialog of its own, so it is cancelled instead.
    static DIALOG_FREE: Cell<bool> = const { Cell::new(true) };
}

/// Asks where to save a file named `suggested`, in the Downloads folder.
/// None when cancelled, or when another download's dialog is up.
fn ask_where(app: &AppHandle, suggested: &str) -> Option<PathBuf> {
    use gtk::prelude::*;
    if !DIALOG_FREE.with(|free| free.replace(false)) {
        return None;
    }
    let chooser = gtk::FileChooserNative::builder().title("Save file").action(gtk::FileChooserAction::Save).modal(true).do_overwrite_confirmation(true).build();
    chooser.set_current_folder(downloads(&app.path().download_dir().ok()));
    chooser.set_current_name(suggested);
    if let Some(parent) = app.get_webview_window("main").and_then(|w| w.gtk_window().ok()) {
        chooser.set_transient_for(Some(&parent));
    }
    let saved = chooser.run() == gtk::ResponseType::Accept;
    let path = if saved { chooser.filename() } else { None };
    chooser.destroy();
    DIALOG_FREE.with(|free| free.set(true));
    path
}

/// The page's toast for a saved download: a `qxp-download` event on
/// `window`, its `detail` the path (`web/src/main.js`).
fn saved_event(path: &Path) -> String {
    let mut js = String::new();
    for c in path.to_string_lossy().chars() {
        match c {
            '\\' => js.push_str("\\\\"),
            '"' => js.push_str("\\\""),
            c if (c as u32) < 0x20 => js.push_str(&format!("\\u{:04x}", c as u32)),
            c => js.push(c),
        }
    }
    format!("window.dispatchEvent(new CustomEvent('qxp-download', {{ detail: \"{js}\" }}))")
}

/// Where downloads start: the desktop's Downloads folder (XDG) if it exists,
/// else ~/Downloads if it exists, else the home folder. Never the folder the
/// app was started in, wry's fallback.
fn downloads(xdg: &Option<PathBuf>) -> PathBuf {
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| "/tmp".into());
    [xdg.clone(), Some(home.join("Downloads"))].into_iter().flatten().find(|d| d.is_dir()).unwrap_or(home)
}

/// Shows a folder in the file manager.
fn open_folder(dir: &Path) {
    let _ = std::process::Command::new("xdg-open").arg(dir).spawn();
}

/// Web links only: a page must not start other programs.
fn open_in_browser(url: &str) {
    if url.starts_with("https://") || url.starts_with("http://") || url.starts_with("mailto:") {
        let _ = std::process::Command::new("xdg-open").arg(url).spawn();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The form's submit URL for `typed`: the query, percent-encoded.
    fn submit(typed: &str) -> Option<String> {
        let encoded: String = typed
            .bytes()
            .map(|b| match b {
                b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => (b as char).to_string(),
                _ => format!("%{b:02X}"),
            })
            .collect();
        let url = tauri::Url::parse(&format!("{SETUP}?origin={encoded}")).ok()?;
        relay_from(&url)
    }

    #[test]
    fn setup_takes_a_relay_address() {
        assert_eq!(submit("https://relay.example"), Some("https://relay.example".into()));
        assert_eq!(submit("relay.example"), Some("https://relay.example".into()));
        assert_eq!(submit("Relay.Example/"), Some("https://relay.example".into()));
        assert_eq!(submit("https://relay.example:8443"), Some("https://relay.example:8443".into()));
    }

    #[test]
    fn setup_refuses_what_is_not_an_origin() {
        assert_eq!(submit("http://relay.example"), None);
        assert_eq!(submit("https://relay.example/path"), None);
        assert_eq!(submit("https://relay.example:443"), None);
        assert_eq!(submit(""), None);
    }

    #[test]
    fn the_setup_page_itself_loads() {
        let url = |s: &str| tauri::Url::parse(s).unwrap();
        // `load_html` loads into about:blank: refusing it leaves the window empty.
        assert_eq!(setup_nav(&url("about:blank")), SetupNav::Show);
        assert_eq!(setup_nav(&url(&format!("{SETUP}?origin=relay.example"))), SetupNav::Submit);
        assert_eq!(setup_nav(&url("https://example.com/")), SetupNav::Elsewhere);
    }

    #[test]
    fn setup_takes_spaces_and_an_upper_scheme() {
        assert_eq!(submit(" HTTPS://Relay.Example "), Some("https://relay.example".into()));
        assert_eq!(submit("  relay.example  "), Some("https://relay.example".into()));
    }

    #[test]
    fn the_offered_relay_is_a_valid_origin() {
        assert_eq!(valid_origin(DEFAULT_ORIGIN.into()).as_deref(), Some(DEFAULT_ORIGIN));
    }

    #[test]
    fn a_saved_path_is_escaped_for_the_pages_script() {
        let plain = saved_event(Path::new("/home/anon/Downloads/qxp-backup-2026-01-01.qxp-backup"));
        assert_eq!(plain, r#"window.dispatchEvent(new CustomEvent('qxp-download', { detail: "/home/anon/Downloads/qxp-backup-2026-01-01.qxp-backup" }))"#);
        // Quotes, backslashes and control characters would end or break the JS string.
        let odd = saved_event(Path::new("/home/a\"b\\c\nd"));
        assert_eq!(odd, r#"window.dispatchEvent(new CustomEvent('qxp-download', { detail: "/home/a\"b\\c\u000ad" }))"#);
    }
}
