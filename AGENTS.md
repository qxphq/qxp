# Working on the qxp spec

Guidance for anyone (human or agent) changing this repository.

## Design principle: dead simple, small groups

qxp is chat for small trusted groups. The protocol must stay dead simple and
only prevent loss of data integrity on a big scale: permanent divergence,
lost contacts or groups, broken interop, security failures.

Transient, self-healing differences are acceptable and must not be engineered
away. If two users see a different order for messages that arrived at almost
the same time, nobody cares. The same goes for brief disagreement after two
devices change the same thing at once: the next update settles it.

Before adding a mechanism, ask: does it prevent lasting loss or corruption,
or does it only polish an edge case? Prefer removing state over syncing it
(for example, send tokens are derived from the seed instead of tracked).
Cheap interop pins are always worth it: byte-exact encoding rules, test
vectors, status codes.

## Files

```text
crates/
  qxp-protocol/     pure primitives, no I/O
  qxp-relay/        relay server
  qxp-client-core/  client state machine, no I/O
  qxp-fs/           shared file rule (`free_path`), no dependencies
  qxp-cli/          command line client, for people and agents; its library
                    is the adapter qxp shares
  qxp/              terminal client
  qxp-wasm/         WASM bindings for the web client
  qxp-app/          Linux desktop app: the web client in a tray window
web/                the web client (PWA)
site/               the project page, served at about.qxp.chat
assets/             logo and icon generator
deploy/             server configuration, used by scripts/deploy-relay.sh
scripts/            build, test, vector and deploy scripts
reviews/            review briefs, their queue, and `result/` reports
flake.nix, flake.lock  Nix flake
LICENSE-MIT, LICENSE-APACHE  the license: MIT OR Apache-2.0, as in Cargo.toml
CLIENT-CONVENTIONS.md  what qxp clients share over the protocol (non-normative)
```

The crates, `web/`, `site/` and `assets/` each have a `README.md` with scope
and commands; `deploy/`, `scripts/` and `reviews/` are described here and in
`scripts/deploy-relay.sh`, `scripts/deploy-about.sh` and
`reviews/progress.md`.

- `SPEC.md` is normative and protocol only: what has to be on the wire for
  two independent clients to interoperate, nothing about how a client looks,
  schedules, or integrates with outside services. That lives in
  `CLIENT-CONVENTIONS.md`, which `SPEC.md` only points to.
- `ARCHITECTURE.md` and `CLIENT-CONVENTIONS.md` are
  non-normative; keep ARCHITECTURE.md consistent with the spec.
- `test-vectors.json` is normative (`SPEC.md` §8) and generated. Never edit
  it by hand. Change `scripts/gen-test-vectors.py`, then run
  `python3 -I scripts/gen-test-vectors.py > test-vectors.json`. Check with:

  ```sh
  python3 -I scripts/gen-test-vectors.py | diff - test-vectors.json
  ```

  If a change adds or renames a top-level key, update the table in §8.

  The generator needs the `cryptography` Python package.
- When code exposes an ambiguity in the spec, fix `SPEC.md` first, then the
  code. When a rule has no vector yet, add one to the generator.
- Clients stay in step (`ARCHITECTURE.md`, "Clients"): a format another
  device reads goes in `qxp-client-core`, never in a client. A fix or
  feature in one client: check the others (`web/src/engine.js`,
  `store.js`, `model.js`; `crates/qxp-cli/src/lib.rs`; `crates/qxp`)
  and update the feature table.
- `reviews/` holds one brief per review concern and `progress.md`, the queue.
  On "next review", follow `.agents/skills/next-review/SKILL.md`.
- Preparing a change to publish ("ship"): follow
  `.agents/skills/ship/SKILL.md`.

## Versioning

Two numbers, one place each.

- **Protocol version**, `qxp_protocol::VERSION`, an integer, `0` today. It
  is the number in `SPEC.md`'s title and the `/v0/` in every relay path. It
  moves only on a breaking wire change; it never follows app releases, and
  there is no negotiation (`SPEC.md` §0). The relay and the client core build
  their paths from it; `SPEC.md`, `web/src/engine.js`,
  `scripts/gen-test-vectors.py`, `site/index.html` and the deploy patterns
  carry it as text and are listed in the ship skill.
- **App version**, `version` in `[workspace.package]` of `Cargo.toml`. Every
  crate inherits it, `flake.nix` reads it, `scripts/deploy-relay.sh` writes
  it to the server's `VERSION` and the web client's `version.txt` (shown in
  Settings and compared to offer a reload), and `qxp-cli --version` and
  `qxp --version` print it with the protocol version. Pre-1.0 semver: patch
  for a fix, refactor, doc or internal change; minor for a new user-facing
  capability or a breaking change, until `1.0.0`. The version does not
  deploy: `deploy-relay.sh` skips a server that already has the same content
  stamp, a hash of the sources the relay and the web app are built from with
  the version left out, so a version bump alone redeploys nothing and a fix
  in the CLI or the TUI never touches a relay.
- Every commit is dated midnight UTC of its own day, author and committer,
  and carries no `Co-Authored-By` trailer: history holds no time of day, no
  timezone and no tool. The ship skill checks and repairs this.

## Manual testing

- `scripts/test-web.sh` builds, type-checks and runs the web tests.
- `.qxp/` (git-ignored) holds a CLI test profile named "Bot" on the
  `https://qxp.chat` relay; its only peer is the user's own profile. Use it
  to send the user messages, addressed by profile key (names change; never
  write the user's name or key into the repo):

  ```sh
  user=$(./target/debug/qxp-cli --dir .qxp peers | cut -d' ' -f1)
  ./target/debug/qxp-cli --dir .qxp send "$user" "text"
  ./target/debug/qxp-cli --dir .qxp messages "$user"
  ```

- `.env` (git-ignored) holds `QXP_PHRASE`, the recovery phrase of that
  profile. Never print or commit it.

## Writing style

The spec is written for implementers who are not cryptographers: plain
words, short sentences, every term defined before use (see the glossary in
"Overview"). Keep section cross-references (`§n.n`) correct when you
move or renumber anything.

Be terse. A justification or rationale is one short clause, not a paragraph.
