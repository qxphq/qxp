---
name: ship
description: Wrap up a finished change in qxp. Use when the user says ship, wrap up, or finish: bump the protocol or app version, regenerate vectors, format, lint, test, check history, then commit.
---

# ship

Run from the repo root, in order. Stop at the first failure and report it; do
not fix speculatively.

qxp has two numbers (see AGENTS.md, "Versioning"):

- the **protocol version**: `qxp_protocol::VERSION` in
  `crates/qxp-protocol/src/lib.rs`;
- the **app version**: `version` in `[workspace.package]` of `Cargo.toml`,
  which every crate inherits (`version.workspace = true`), which `flake.nix`
  reads, and which `scripts/deploy-relay.sh` writes to the server's
  `VERSION` and the web client's `version.txt`.

1. Bump the protocol version only when the change breaks the wire of
   `SPEC.md` §0–§8: an event, packet, CBOR shape, KDF, token, relay status,
   or relay path. It is an integer and only a breaking change moves it. When
   it moves, in the same commit:
   - the constant;
   - the `SPEC.md` title (`# qxp Protocol — Version 0`) and its `/v0/`
     examples;
   - the relay paths that do not build on the constant: `web/src/engine.js`,
     `scripts/gen-test-vectors.py`;
   - the `^/v0/` patterns in `scripts/deploy-relay.sh` and `deploy/install.sh`;
   - the version text and `/v0/` links on the project page, `site/index.html`;
   - regenerate the vectors (step 3) and say in the commit message what
     broke.
2. Bump the app version when the change reaches anything shipped: a crate,
   `web/`, `deploy/`, `scripts/`. A change to `reviews/`, skills, docs, or
   `SPEC.md` alone keeps the version. Pre-1.0 semver: patch for a fix,
   refactor, doc or internal change; minor for a new user-facing capability;
   a breaking change bumps minor too, until `1.0.0` is declared. Stage
   `Cargo.lock` with it; the workspace bumps it. The bump does not deploy:
   `scripts/deploy-relay.sh` skips a server that already has the same
   content stamp, which leaves the version out, so a bump alone redeploys
   nothing and a change outside the relay, the wasm crates and `web/` leaves
   a relay as it is.
3. If the protocol or a vector changed, regenerate and check the normative
   `test-vectors.json` (needs the `cryptography` Python package):
   ```sh
   python3 -I scripts/gen-test-vectors.py > test-vectors.json
   python3 -I scripts/gen-test-vectors.py | diff - test-vectors.json
   ```
   When code exposes an ambiguity in the spec, fix `SPEC.md` first. A new
   top-level key also needs the table in §8.
4. The gate has two legs, and only the ones the change can break run:

   - **rust**: `cargo fmt`, then `cargo clippy --all-targets -- -D warnings`,
     then `cargo test --locked` — when a path under `crates/` a `*.rs` file
     changed, or `Cargo.toml` lost more than the version line.

   - **web**: `scripts/test-web.sh` — when a path under `web/`, or
     `scripts/test-web.sh`, `scripts/build-wasm.sh` changed, or the rust leg
     runs (the script builds the relay and the WASM from the crates).

   Pick them from the tree the commit would carry:
   ```sh
   paths=$(git diff --name-only HEAD; git ls-files -o --exclude-standard)
   rust=$(printf '%s\n' "$paths" | grep -E '^crates/|\.rs$' | head -1)
   web=$(printf '%s\n' "$paths" | grep -E '^(web/|scripts/(test-web|build-wasm)\.sh$)' | head -1)
   [ -z "$rust" ] && ! git diff HEAD -- Cargo.toml | grep '^[-+][^-+]' \
     | grep -qv '^[-+]version = ' && rust=:  # a bare version bump is not a code change
   ```
   A change to nothing there — `reviews/`, skills, `*.md`, `site/`,
   `deploy/` — has no leg: skip the gate and say so. A stray `cargo fmt` or
   clippy run over that tree buys nothing. `Cargo.lock` follows the version
   bump, so it is not a leg either.

   A leg may also be skipped when it already passed on exactly this tree. A
   passing run leaves its stamp in `target/.ship-gate` (under `target/`, so
   git-ignored and outside the hash):

   ```sh
   mkdir -p target
   stamp() { { git diff HEAD; git ls-files -o --exclude-standard -z | xargs -0 -r sha256sum; } | git hash-object --stdin; }
   ```

   Run `cargo fmt` first, always, before taking the stamp — it may rewrite
   files. Then `[ "$(stamp)" = "$(cat target/.ship-gate)" ]`: if equal, the
   gate legs already ran on this exact tree and nothing changed since, so
   skip them. Otherwise run the selected legs and, on success,
   `stamp > target/.ship-gate`.

   The stamp covers the diff against `HEAD` and every untracked, unignored
   file, so any edit, any new file, or the bump in step 1–3 invalidates it.
5. If `flake.nix` exists and `nix` is on PATH: `nix flake lock`. It adds a
   missing input node and leaves existing ones alone; never `nix flake
   update` during a wrap-up. Stage `flake.lock` only if it changed.
6. Update the docs the change touches: `SPEC.md` when a rule moved,
   `ARCHITECTURE.md` and `CLIENT-CONVENTIONS.md` when they drifted, the
   crate or `web/README.md` when a command changed, `AGENTS.md` when an
   invariant changed. Same commit.
7. `git status --short`. Stage only files the change named; never `target/`,
   `.qxp/`, `.env`, `result/`.
8. Commit on the change's own day at midnight UTC, never the wall clock —
   history carries no time of day and no timezone:
   ```sh
   export GIT_AUTHOR_DATE="@$(( $(date -u +%s) / 86400 * 86400 )) +0000"
   export GIT_COMMITTER_DATE="$GIT_AUTHOR_DATE"
   ```
   One commit per feature, imperative subject, no prefix. No
   `Co-Authored-By` trailer and no generated-by line: the message is the
   change's. Do not push.
9. Check that every commit on `HEAD` — pushed or not — is dated midnight UTC,
   author and committer both, and carries no `Co-Authored-By` trailer a
   harness added:
   ```sh
   git log HEAD --format='%h %at %ct %(trailers:key=Co-authored-by,valueonly,separator=;)' | awk '$2%86400 || $3%86400 || NF > 3'
   ```
   If it lists any, rewrite from the oldest offender on: midnight UTC of its
   own author day, the trailer lines dropped, order and the rest of the
   message kept:
   ```sh
   base=$(git log HEAD --format='%H %at %ct %(trailers:key=Co-authored-by,valueonly,separator=;)' | awk '$2%86400 || $3%86400 || NF > 3 {h=$1} END {print h}')^
   git rebase "$base" -x 'd="@$(( $(git log -1 --format=%at) / 86400 * 86400 )) +0000"; git log -1 --format=%B | grep -vi "^co-authored-by:" | GIT_COMMITTER_DATE="$d" git commit --amend -F - --no-verify --allow-empty -q --date="$d"'
   ```
   Then run the check again; it must print nothing, and
   `git diff <old tip> HEAD` must be empty — a rewrite changes the metadata
   and nothing else. A rewritten commit changes every hash below it, so a
   remote with the old history needs `git push --force-with-lease`.
10. Report the commit hash, subject, the protocol and app versions, files
    touched, and anything skipped, redated or rewritten.
