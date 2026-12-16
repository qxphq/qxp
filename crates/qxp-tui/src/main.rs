//! qxp-tui: a terminal client for qxp, a sibling of the web client.
//! `--help` prints `guide.txt`;
//! otherwise it opens the profile and runs the TUI.

mod config;
mod store;
mod stt;
mod tui;

const GUIDE: &str = include_str!("guide.txt");

fn main() {
    let mut args = std::env::args().skip(1);
    let mut dir = None;
    while let Some(a) = args.next() {
        match a.as_str() {
            "-h" | "--help" | "help" => {
                print!("{GUIDE}");
                return;
            }
            "--dir" => dir = args.next(),
            _ => {
                eprintln!("qxp-tui: unknown argument {a}; see qxp-tui --help");
                std::process::exit(2);
            }
        }
    }
    let run = || -> Result<(), String> {
        let cfg = config::load()?;
        tui::run(cfg, config::profile_dir(dir))
    };
    if let Err(e) = run() {
        eprintln!("qxp-tui: {e}");
        std::process::exit(1);
    }
}
