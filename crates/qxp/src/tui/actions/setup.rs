//! Setup: restoring a profile from its recovery phrase, or making one.

use super::{info, input};
use crate::tui::{App, Popup};
use qxp_cli::{Res, err};
use qxp_client_core::Core;
use qxp_protocol::keys::parse_recovery_phrase;

pub(super) fn restore(app: &mut App) {
    input(app, "Recovery phrase", "the 12 words · Enter next · Esc cancel", "", |app, phrase| {
        let seed = parse_recovery_phrase(phrase.trim()).map_err(|_| "That is not a recovery phrase.")?;
        input(app, "Relay", "the address of your relay, such as https://relay.example", "https://", move |app, origin| {
            let core = Core::recover(seed, origin.trim()).map_err(|_| "That is not a relay address (https://…).")?;
            become_profile(app, core)?;
            app.info("Restored. Settings → Devices: ask another device for your messages.".into());
            Ok(())
        });
        Ok(())
    });
}

pub(super) fn create(app: &mut App) {
    input(app, "New profile", "paste an invitation or a provisioning record", "", |app, text| {
        let rec = qxp_cli::decode(&text)?;
        become_profile(app, Core::create(qxp_cli::random_seed()?))?;
        if app.step(|c, env| c.provision(env, &rec))?.map_err(err)?.is_some() {
            // An invitation also adds the inviter, once the mailbox exists.
            app.invite = Some(rec);
            app.invite_origin = None;
        }
        input(app, "Your name", "your contacts see it · empty leaves it blank", "", |app, name| {
            let name = name.trim();
            if !name.is_empty() {
                app.step(|c, env| c.set_profile(env, Some(name.into()), None, None))?.map_err(err)?;
            }
            phrase(app);
            Ok(())
        });
        // Esc skips the name, not the one-time phrase: it is shown either way.
        if let Some(Popup::Input(i)) = app.popup.as_mut() {
            i.cancel = Some(Box::new(|app| {
                phrase(app);
                Ok(())
            }));
        }
        Ok(())
    });
}

/// Shows the recovery phrase once, to write down.
fn phrase(app: &mut App) {
    let phrase = app.p().core.recovery_phrase();
    let text = format!("Write it down and keep it safe: it restores this profile, and anyone with it can read your chats.\n\n{phrase}");
    info(app, "Recovery phrase", text, Some(phrase));
}

pub(super) fn become_profile(app: &mut App, core: Core) -> Res<()> {
    let (db, saved) = qxp_cli::App::open(&app.dir)?;
    if saved.is_some() {
        return Err(format!("{} already holds a profile", app.dir));
    }
    app.p = Some(qxp_cli::App::new(db, core)?);
    app.start()
}
