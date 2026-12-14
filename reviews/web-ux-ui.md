# Web UX and UI

qxp review prompt — one concern: **the app feels native on each platform it
runs on, behaves the same way everywhere inside itself, and always tells the
user what is happening — with nothing a user must guess or cannot reach.**

Read first: `web/README.md`, `web/index.html`, `web/manifest.webmanifest`,
`web/style.css`, `web/src/ui.js` (`header`, `sheet`, `ask`, `muteMenu`,
`place`, `actionButton`, `switchRow`, `explain`, `toast` in `main.js`,
`TEXT_SIZES`, accents), `web/src/dom.js` (`icon`), and every screen:
`onboarding.js`, `chats.js`, `chat.js`, `people.js`, `settings.js`. Recent
commits set direction (`git log --oneline -30 -- web/`): keyboard reach,
desktop menus on right-click only, consistent UI.

Drive the app, do not only read: run it with `cdp.mjs` (or the steps in
`web/README.md` "Run locally") in a phone viewport (390×844, touch) and a
desktop viewport (1440×900), light and dark, and take screenshots of every
screen and sheet into the system temp dir. A step that needs a build or the
`.qxp` test profile is given as `!cmd`.

Verify with depth — screen by screen, then across screens:

- Platform idiom (iOS PWA, Android PWA, desktop browser): navigation and
  back (hash routes, Android back, iOS edge swipe, Escape on desktop),
  long-press versus right-click menus, pull and scroll behavior, text
  selection and copy, share and paste of images, standalone display mode,
  status bar and `theme-color`, safe-area insets (notch, home indicator),
  and the on-screen keyboard (composer stays visible, no layout jump,
  `visualViewport`). Flag where the app fights the platform.
- Touch and pointer: targets at least 44×44 pt, hover-only affordances,
  double-tap zoom, accidental sends, swipe gestures that conflict with the
  browser's.
- Keyboard and accessibility: every action reachable by keyboard, visible
  focus, focus moved into and back out of sheets and dialogs, Escape closes,
  Enter versus Shift+Enter in the composer, labels and roles on icon
  buttons (`icon`), `aria-live` for new messages and toasts, contrast in
  both themes and every accent, text scaling (`TEXT_SIZES`) without
  clipping, reduced motion.
- Consistency: the same action looks and sits the same everywhere (headers,
  back buttons, destructive confirmations via `ask`, menus, switches, empty
  states, time stamps, names versus short keys). List each inconsistency
  with both screens.
- Feedback and states: sending, sent, delivered, read; offline and relay
  errors (`explain`, `toast`); loading media, failed uploads and downloads
  with a retry; empty chat list, first run, no contacts; a 410 or a lost
  relay; long names, long messages, RTL text, emoji-only messages. A state
  the user cannot see, or an error shown as a raw code, is a finding.
- Flows: onboarding (create, restore from phrase, provision), invite and
  contact request, new group and members, settings. Count taps for the
  common paths; find dead ends and steps that lose input on back.
- Wording: plain, consistent terms matching the spec glossary where the
  user sees them (contact, invitation, relay), no jargon, no blame.
- Install and notifications: install prompt and icons, notification
  permission asked in context, notification text and grouping, badge and
  favicon unread count (`favicon`).

For each finding give the screen and viewport, a screenshot path or the
exact steps, `file:line`, the platform convention or internal pattern it
breaks, and who is hurt (a phone user, a keyboard user, a screen-reader
user, everyone).

Out of scope: speed (see `web-performance-and-snappiness.md`), module
structure (see `web-architecture.md`), and media mechanics (see
`media-and-blobs.md`).
