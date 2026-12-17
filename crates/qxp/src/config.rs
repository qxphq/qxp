//! `~/.config/qxp-tui/config.toml` (`QXP_TUI_CONFIG` overrides): this
//! device's preferences. Settings shared by the user's devices (pinned,
//! muted, archived chats, presence) are the core's (§5.2), not these.
//!
//! Invariants: unknown keys are an error; `~/` is expanded in paths. The
//! reference for every key is `guide.txt`. Folders follow the XDG base
//! directories (Linux only, as notifications and `xdg-open` are).

use serde::Deserialize;
use std::path::PathBuf;

#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    /// TUI symbols: plain Unicode, or Nerd Font glyphs.
    pub icons: IconSet,
    /// Where received files are saved.
    pub download_dir: PathBuf,
    /// Desktop notifications for new messages while the TUI runs.
    pub notify: bool,
    /// Send read receipts and typing.
    pub receipts: bool,
    /// This device's name in the profile's device list (§5.2).
    pub device_name: String,
    /// Show pictures in chats.
    pub pictures: bool,
    /// How to draw them: "auto" (from the environment), "kitty", "sixel",
    /// "iterm2", or "halfblocks".
    pub picture_protocol: String,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            icons: IconSet::Plain,
            download_dir: xdg("XDG_DOWNLOAD_DIR", "Downloads"),
            notify: true,
            receipts: true,
            device_name: "Terminal".into(),
            pictures: true,
            picture_protocol: "auto".into(),
        }
    }
}

#[derive(Debug, Clone, Copy, Deserialize, Default, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum IconSet {
    #[default]
    Plain,
    Nerd,
}

fn home() -> PathBuf {
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default()
}

/// An XDG folder: `$var` if set to an absolute path, else `~/fallback`.
fn xdg(var: &str, fallback: &str) -> PathBuf {
    std::env::var_os(var).map(PathBuf::from).filter(|p| p.is_absolute()).unwrap_or_else(|| home().join(fallback))
}

/// `~/x` → the home folder's `x`.
pub fn expand(p: impl Into<PathBuf>) -> PathBuf {
    let p = p.into();
    match p.strip_prefix("~") {
        Ok(rest) => home().join(rest),
        Err(_) => p,
    }
}

pub fn path() -> PathBuf {
    std::env::var_os("QXP_TUI_CONFIG").map(PathBuf::from).unwrap_or_else(|| xdg("XDG_CONFIG_HOME", ".config").join("qxp-tui/config.toml"))
}

/// The config, or the defaults when there is no file.
pub fn load() -> Result<Config, String> {
    let p = path();
    let text = match std::fs::read_to_string(&p) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Config::default()),
        Err(e) => return Err(format!("{}: {e}", p.display())),
    };
    let mut cfg: Config = toml::from_str(&text).map_err(|e| format!("{}: {e}", p.display()))?;
    cfg.download_dir = expand(cfg.download_dir);
    Ok(cfg)
}

/// The profile folder: `--dir`, else `$QXP_TUI_DIR`, else the user's data folder.
pub fn profile_dir(arg: Option<String>) -> String {
    arg.or_else(|| std::env::var("QXP_TUI_DIR").ok()).unwrap_or_else(|| xdg("XDG_DATA_HOME", ".local/share").join("qxp-tui").to_string_lossy().into_owned())
}
