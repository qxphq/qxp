//! The one rule about files a client writes: a save never replaces another
//! file. Shared by the command line client (and through it the terminal
//! client) and the desktop app, so the app links nothing but this for it.

use std::path::{Path, PathBuf};

/// `dir/name`, or `dir/stem (n).ext` if that exists: a file's name never
/// replaces one of the user's files.
pub fn free_path(dir: &Path, name: &str) -> PathBuf {
    let (stem, ext) = name.rsplit_once('.').filter(|(s, _)| !s.is_empty()).map_or((name, String::new()), |(s, e)| (s, format!(".{e}")));
    std::iter::once(dir.join(name)).chain((1..).map(|n| dir.join(format!("{stem} ({n}){ext}")))).find(|p| !p.exists()).expect("a free name")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_saved_file_never_replaces_another() {
        let dir = std::env::temp_dir().join(format!("qxp-fs-free-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(free_path(&dir, "a.txt"), dir.join("a.txt"));
        std::fs::write(dir.join("a.txt"), "").unwrap();
        assert_eq!(free_path(&dir, "a.txt"), dir.join("a (1).txt"));
        std::fs::write(dir.join("b"), "").unwrap();
        assert_eq!(free_path(&dir, "b"), dir.join("b (1)"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
