# Website

qxp review prompt — one concern: **`about.qxp.chat` tells a visitor the truth
about qxp in the words the spec uses, loads as a plain static page, and is
deployed the way a relay is: repeatable, and impossible to break the relay
with.**

Read first: `site/README.md`, `site/index.html`, `site/styles.css`,
`site/icon.svg`; `scripts/deploy-about.sh` (header, the staged `install.sh`,
the Caddy block); the `import` line at the end of the Caddyfile in
`scripts/deploy-relay.sh`; `AGENTS.md` ("Versioning"); the ship skill's
protocol-version list. Map each claim on the page to its source: `SPEC.md`
overview ("Security in brief", the glossary), §1, §2, §3.1, §4, §5.3, §7,
and `web/README.md` "Install".

Verify with depth:

- Content correctness: every claim about the protocol, an invite, a relay, a
  send token, what a relay sees or needs, expiry, and the versions — against
  `SPEC.md`. Check in particular the handshake steps and who gives which send
  token, the requests a relay accepts without a capability (contact request,
  blob fetch, push key, and minting an invite on a relay with open invites,
  §2.1), the sources of an invite (a provisioning record, a member's
  invitation, an invite minted by a relay with open invites), that the
  invite gates a mailbox and not a relay, where the normative vectors live,
  and that the protocol version appears here (`Version 0`, `/v0/` links) the
  same as in the list the ship skill checks. An overclaim ("anonymity" when a
  relay sees IP addresses) is a finding, as is a promise the app does not
  keep (install steps that differ from `web/README.md`).
- Terms: the page uses the spec glossary's words — profile, profile key, peer,
  mailbox, destination, relay, event, packet, blob, send token, capability —
  and no second name for any of them. The email address and the "try qxp"
  wording are the user's own; leave them alone unless they are wrong.
- Page code: valid HTML (no unclosed or mismatched tags), no scripts at all,
  no inline styles, every internal anchor exists, every external link opens
  what it names (`qxp.chat/`, `/v0/`, `version.txt`, the mailto), one `h1`,
  heading levels in order, `lang`, `<title>`, description, canonical, the
  icon path, and no `README.md` or other file a visitor should not see
  reaching `/var/www/qxp-about`.
- Design best practices, measured not guessed: contrast ratios of
  `--ink`/`--soft`/`--dim`/`--accent` on `--bg` and `--panel` (4.5:1 for
  body text), no horizontal overflow at 390 px and 1440 px, cards stacking
  on a phone, tap target sizes, visible focus outline, the skip link
  working first with Tab, `prefers-reduced-motion` with the one transition,
  the external Google Fonts request (what the CSP allows, what happens when
  it fails), semantic landmarks (`header`, `nav`, `main`, `footer`), and
  what a screen reader or a text-only crawler gets.
- Deploy: `scripts/deploy-about.sh` against the cases an operator hits — a
  fresh host, a host with the package's default Caddyfile, a relay host
  whose Caddyfile has the `import` and one whose does not, a second run that
  must change nothing, a rejected `caddy validate` leaving the previous
  files, one SSH connection (`ufw limit 22/tcp`), and argument validation.
  Check the site block's headers and CSP against what the page actually
  loads, and that a later `deploy-relay.sh` run keeps the site served.
- The way in: the start screen's link (`web/src/screens/onboarding.js`,
  `onboarding.readMore` in en/de/ru, `ARCHITECTURE.md` feature table), its
  contrast and tap target, and its test in `web/test/browser.test.mjs`.

Per finding, also: the line on the page or in the script, the source it
contradicts (§ and line), and what a visitor or operator gets wrong because
of it.

Out of scope: the web app itself (see `web-*.md`), the relay's own endpoints
(see `relay.md`), and the deploy hardening of the relay host beyond the
Caddyfile it shares (see `deploy-hardening.md`).
