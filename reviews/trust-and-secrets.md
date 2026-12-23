# Trust and secrets

qxp review prompt — one concern: **secrets stay on the device that needs
them, text from other people can never run code or reach a place it should
not, and the client leaks to third parties only what `SPEC.md` §7 and
`CLIENT-CONVENTIONS.md` admit.**

Read first: `SPEC.md` "Security in brief" and §7 (especially "Profile
compromise", "Blobs", "What a relay sees"); `CLIENT-CONVENTIONS.md`
("Outside services"); `AGENTS.md` (`.env` and
`.qxp/` are never printed or committed). Then `web/index.html` (CSP),
`web/src/dom.js`, `web/src/markdown.js` (`isSafeUrl`, `autolinkAt`), `web/src/md-dom.js`, `web/src/ui.js` (`explain`, `token`),
`web/src/store.js`, `web/src/engine.js`, `web/src/main.js` (`report`,
`toast`, `notify`), `web/src/giphy.js`, `web/sw.js`, the screens that render
peer data (`web/src/screens/chat.js`, `chats.js`, `people.js`), the
`debugLog` path and Settings "Copy logs", `crates/qxp-cli/src/main.rs` (where
the seed and SQLite live), and `.gitignore`.

Verify with depth — follow every secret and every foreign string:

- Secret inventory: seed, recovery phrase, owner capability, send tokens,
  invitation secrets, blob keys. For each, where it is stored (IndexedDB,
  SQLite, memory), who can read it, whether it is ever logged, put in a
  URL, a notification, an error message, the clipboard, a share sheet, or
  Copy logs. A secret in a log the user is told to share is critical.
- Foreign text: names, bios, message text, file names and types, link
  targets, contact cards, group names, GIF IDs, location fields. Check each
  reaches the DOM only through `h`/`fill` text nodes; grep for `innerHTML`,
  `outerHTML`, `insertAdjacentHTML`, `document.write`, `srcdoc`, `href`
  from data, `setAttribute` with event names, and `style` from data. Check
  `isSafeUrl` refuses `javascript:`, `data:` and lookalike schemes, and that
  `rel="noopener noreferrer"` is set on every outgoing link.
- Foreign media: a blob's declared `type` cannot make the browser render
  HTML or SVG script; object URLs are revoked; `thumb` and avatars are
  decoded as images only.
- CSP: `index.html`'s policy forbids inline script, `eval` (check what WASM
  needs: `wasm-unsafe-eval` only), and limits `connect-src`/`img-src`/
  `media-src` to what the app uses. Any `unsafe-inline` or wildcard is a
  finding unless needed and justified.
- Third parties: GIPHY sees search text and the IP
  (`CLIENT-CONVENTIONS.md` "Outside services"); check nothing else
  goes there (no profile key, no contact names), that the API key is not a
  secret anyone relies on, and that OSM map links or tiles (`osmUrl`,
  `mapView`) leak only what the user chose to share. No other third-party
  request at boot or idle.
- Notifications and push: notification text when the screen is locked
  (`NOTIFY_TEXT`), the service worker decrypting with stored keys, and what
  the push service learns.
- Repo hygiene: `.env`, `.qxp/`, scratch databases and screenshots are
  ignored; no secret, real key or user name is committed (grep history
  with `git log -p` filtered, not printed).

Per finding, also: the secret or foreign input, its path from source to
sink, the attacker (a peer, a group member, a relay, a third party, someone
with the device), and what they gain.

Out of scope: protocol-level key handling (see `keys-and-crypto.md`), relay
authorization (see `relay.md`), the profile lock (see
`web-storage-and-offline.md`), and the server host (see
`deploy-hardening.md`).
