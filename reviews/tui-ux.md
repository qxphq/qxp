# Terminal client UX and UI

qxp review prompt — one concern: **the TUI feels native to the terminal,
every action is one key away and listed
where the user looks, and the screen always says what is happening.**

Read first: `crates/qxp-tui/README.md` ("Manual testing"), `src/guide.txt`,
`src/tui/keys/` (`HELP`, `hints`), `src/tui/pages.rs`, `src/tui/draw/`,
`src/tui/mouse.rs`.
Recent commits set direction (`git log --oneline -30 -- crates/qxp-tui`):
tabs instead of a sidebar, no menus on messages, Shift+←/→ for tabs.

Drive it, do not only read: run it against a local relay in a detached
tmux as the README says, at 110×26 and below 84 columns, Plain and Nerd
icons, and capture each tab, popup and state with `tmux capture-pane`.

Verify with depth:

- Keys: every key in `HELP` works as written, appears in `guide.txt`, and
  in `hints` where it applies; no key does two things in one place; keys
  that type in the message box never trigger shortcuts; Esc and q behave
  the same in every popup.
- Look: no frames but popups, padding, title rows, accent and dim as the
  the native look; the selection visible in focused and idle panes; ANSI colours
  only, readable on light and dark themes.
- States: sending, sent, delivered, read; offline; uploads, saves,
  history and backups in progress and failed; transcribing and failed
  with a retry; empty People, no chats, a left group, a blocked contact,
  a pending invitation. A state with no sign on screen is a finding.
- Layout: long names and messages, wide emoji, many tabs (scrolling bar),
  pictures in tmux (half blocks) and kitty, a narrow terminal.
- Parity with the web client's flows: onboarding, invite, group, settings
  rows; where a step differs without a terminal reason.
- Presence, notifications and the bell: online only while focused and
  used, grouped notifications, tmux focus events.

Per finding, also: the tab and size, the captured screen or exact keys,
and the sibling or web behaviour it departs from.

Out of scope: code structure (see `tui-architecture.md`), secrets (see
`tui-trust.md`).
