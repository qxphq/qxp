//! The qxp desktop app: the web client from the relay's site in a native
//! window that hides in the tray, with desktop notifications.
//!
//! No bridge to native code: the page runs as in a browser. Notifications
//! are the page's own (the web `Notification` API), shown by WebKitGTK.

use tauri::menu::{Menu, MenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::webview::{NewWindowResponse, PermissionKind, PermissionResponse};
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
    let window = WebviewWindowBuilder::new(app, "main", WebviewUrl::External("about:blank".parse().unwrap()))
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

/// Web links only: a page must not start other programs.
fn open_in_browser(url: &str) {
    if url.starts_with("https://") || url.starts_with("http://") || url.starts_with("mailto:") {
        let _ = std::process::Command::new("xdg-open").arg(url).spawn();
    }
}
