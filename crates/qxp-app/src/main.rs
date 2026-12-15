//! The qxp desktop app: the web client from the relay's site in a native
//! window that hides in the tray, with desktop notifications.
//!
//! No bridge to native code: the page runs as in a browser. Notifications
//! are the page's own (the web `Notification` API), shown by WebKitGTK.
//! The one addition: a key from the system keyring, which the page saves
//! its state encrypted with (`stateCrypt` in web/src/main.js).

use std::path::{Path, PathBuf};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::webview::{DownloadEvent, NewWindowResponse, PermissionKind, PermissionResponse};
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent};
use webkit2gtk::{LoadEvent, NotificationExt, SecurityOrigin, SettingsExt, WebContextExt, WebViewExt};

/// The web client this app shows.
const ORIGIN: &str = "https://qxp.chat";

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
            let window = open_window(app.handle())?;
            tray(app.handle())?;
            shortcuts(app.handle(), &window)?;
            window.on_window_event({
                let window = window.clone();
                move |event| {
                    // Closing hides to the tray; Quit in its menu ends the app.
                    if let WindowEvent::CloseRequested { api, .. } = event {
                        api.prevent_close();
                        let _ = window.hide();
                    }
                }
            });
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("qxp failed to start");
}

fn open_window(app: &AppHandle) -> tauri::Result<WebviewWindow> {
    // Opened blank: the page loads once notifications are allowed (below).
    // Marks the app, so the page names this device "qxp app · Linux" (§5.2).
    let mut builder = WebviewWindowBuilder::new(app, "main", WebviewUrl::External("about:blank".parse().unwrap()))
        .initialization_script(format!("if (location.origin === '{ORIGIN}') Object.defineProperty(window, 'qxpApp', {{ value: true }});"));
    match state_key() {
        // Set before the page's own scripts run, on qxp.chat only.
        Ok(key) => {
            let hex: String = key.iter().map(|b| format!("{b:02x}")).collect();
            builder = builder
                .initialization_script(format!("if (location.origin === '{ORIGIN}') Object.defineProperty(window, 'qxpStateKey', {{ value: '{hex}' }});"));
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
        .on_navigation(|url| {
            let ours = url.origin().ascii_serialization() == ORIGIN || url.scheme() == "about";
            if !ours {
                open_in_browser(url.as_str());
            }
            ours
        })
        .on_new_window(|url, _| {
            open_in_browser(url.as_str());
            NewWindowResponse::Deny
        })
        // A download (a backup, an exported chat) goes to the Downloads
        // folder; its folder opens once it is saved.
        .on_download(|webview, event| {
            match event {
                DownloadEvent::Requested { destination, .. } => {
                    let name = destination.file_name().map(PathBuf::from).unwrap_or_else(|| "download".into());
                    *destination = free_name(&downloads(&webview.app_handle().path().download_dir().ok()), &name);
                }
                DownloadEvent::Finished { path, success, .. } => match (success, path.as_deref().and_then(Path::parent)) {
                    (true, Some(dir)) => open_folder(dir),
                    _ => eprintln!("qxp: a download failed: {path:?}"),
                },
                _ => {}
            }
            true
        })
        .on_permission_request(|_, kind| match kind {
            // Voice messages need the microphone.
            PermissionKind::Notifications | PermissionKind::Microphone => PermissionResponse::Allow,
            _ => PermissionResponse::Deny,
        })
        .build()?;

    let shown = window.clone();
    window.with_webview(move |platform| {
        let view = platform.inner();
        if let Some(settings) = WebViewExt::settings(&view) {
            settings.set_enable_media_stream(true);
        }
        // WebKitGTK keeps no granted notification permission across starts:
        // granted again before the page loads, so `Notification.permission`
        // stays "granted".
        if let Some(context) = view.context() {
            context.initialize_notification_permissions(&[&SecurityOrigin::for_uri(ORIGIN)], &[]);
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
                view.load_uri(ORIGIN);
            }
        });
        view.load_html(SPLASH, None);
    })?;
    Ok(window)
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
    let quit_item = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&show_item, &quit_item])?;
    let mut builder = TrayIconBuilder::new().tooltip("qxp").menu(&menu).on_menu_event(|app, event| match event.id.as_ref() {
        "show" => show(app),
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
    if let Some(window) = app.get_webview_window("main") {
        present(&window);
    }
}

fn present(window: &WebviewWindow) {
    let _ = window.unminimize();
    let _ = window.show();
    let _ = window.set_focus();
}

/// Where downloads go: the desktop's Downloads folder (XDG) if it exists,
/// else ~/Downloads if it exists, else the home folder. Never the folder the
/// app was started in, wry's fallback.
fn downloads(xdg: &Option<PathBuf>) -> PathBuf {
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| "/tmp".into());
    [xdg.clone(), Some(home.join("Downloads"))].into_iter().flatten().find(|d| d.is_dir()).unwrap_or(home)
}

/// `name` in `dir`, numbered as "name (1).ext" if taken.
fn free_name(dir: &Path, name: &Path) -> PathBuf {
    let stem = name.file_stem().unwrap_or_default().to_string_lossy();
    let ext = name.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    let mut path = dir.join(name);
    let mut n = 1;
    while path.exists() {
        path = dir.join(format!("{stem} ({n}){ext}"));
        n += 1;
    }
    path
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
