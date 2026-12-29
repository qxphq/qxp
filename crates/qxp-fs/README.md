# qxp-fs

Filesystem rules the clients share, with no dependencies.

**In scope:** `free_path` — a saved file never replaces one of the user's
files.

**Out of scope:** everything else; storage, config and paths belong to the
clients.

```sh
cargo test -p qxp-fs
nix develop -c cargo test -p qxp-fs   # Rust from the flake
```
