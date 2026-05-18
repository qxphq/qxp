# PLAN: qxp iOS — exhaustive E2E (UI) test suite

iOS counterpart of `e2e-tests-desktop.md`. Same mission: drive the **real
UI** end-to-end against a **real chatmail relay** with **real accounts**,
make the suite the regression net for UI work. Failing suite blocks merge.

This is **not a port** of the desktop suite — specs do not transpile. The
*architecture* ports; the driver, the element-addressing scheme, and the
peer mechanism are all reimplemented for iOS.

## Implementation progress

_Last updated 2026-05-18._

**Done — Increments 1–3a (all 3 specs green on the iOS 26 Simulator):**

- **Phase 0 — app test-mode.** `qxp/Core/TestMode.swift`: `--qxp-test-mode`
  launch arg → isolated temp accounts dir (no App Group, no migration),
  `nine.testrun.org` relay override (`QXP_TEST_RELAY` env var),
  notification prompt suppressed. Wired into `AppState.initialize`,
  `AppState.createInstantAccount`, `LocalNotificationCenter`.
- **Phase 0 — identifiers.** `qxp/Support/AccessibilityID.swift` (`enum
  TID`). Onboarding + app-shell swept: Welcome / Instant / Manual views,
  `MainTabBarController`.
- **Phase 0 — scaffold.** `qxpUITests` target (created in Xcode, added to
  `qxpTests.xctestplan`). Helpers `AppLaunch`, `Wait`, `Pool`. `make
  test-e2e`.
- **Phase 1 specs — green:** `LaunchTests` (smoke), `InstantOnboardingTests`,
  `ManualLoginTests`.
- **Pool — unified JSON.** Both suites read one `pool.json`. Desktop
  `ensure-pool.mjs` + `accounts.ts` switched off `.env` to `pool.json`.
  iOS pool at `qxpUITests/Support/pool.json` (gitignored, placed by hand,
  must be a `qxpUITests` target resource).

**NEXT — Increment 3b: headless peer + messaging specs.**

1. Xcode steps (the user does these — the agent has no Xcode/Mac): link
   `libdeltachat.xcframework` into `qxpUITests` + set bridging header
   `qxp/Bridge/qxp-Bridging-Header.h`; share `qxp/Core/Dc*.swift` into
   `qxpUITests` via a synchronized-group membership exception (same
   mechanism `qxpShare` uses — an exception set for `AccessibilityID.swift`
   already exists in `project.pbxproj` as a template); bump `qxpUITests`
   `SWIFT_VERSION` 5.0 → 6.0.
2. `qxpUITests/Support/Peer.swift` — headless `DcContext`: configure a
   leased pool account against the relay (poll `isConfigured`), `startIo`,
   send text to an address (`createContact` → `createChatByContactId` →
   `newMessage(.text)` → `sendMessage`), markseen incoming for MDN.
3. UIKit chat-surface identifier sweep — `ChatListTableViewController`,
   `ChatViewController`, `MessageCell`, input bar.
4. Phase 3 messaging specs — peer→main + main→peer text round-trip.
5. Then remaining phases per the coverage matrix below.

**Learned (apply going forward):**

- A SwiftUI `.accessibilityIdentifier` on a container (ZStack / VStack /
  ScrollView) propagates to and **overwrites** every descendant's
  identifier. Tag concrete controls only, never containers. UIKit views
  do not propagate — a UIKit landmark like `appShell` is fine.
- `confirmationDialog` buttons render a nested `Button > Button`, both
  carrying the identifier → query with `.firstMatch`.
- The agent runs on Linux with no Xcode: it writes all Swift and does
  safe `project.pbxproj` edits (synchronized-group exception sets,
  build-setting values), but target creation and framework linking are
  done by the user in Xcode.

## Mission

Exercise the entire user-visible iOS surface end-to-end through XCUITest,
on the iOS Simulator, against the Delta Chat chatmail relay
`nine.testrun.org`. Tests are the spec; failing the suite blocks merging.

## Stack (locked in)

- **Driver:** **XCUITest** (`XCTest` UI testing). Native, zero deps —
  consistent with the project's "only `libdeltachat.a`" dependency rule.
  Drives both the SwiftUI shell/settings and the UIKit chat surface
  (`ChatViewController`, `ChatListTableViewController`, cells, input bar).
- **App under test:** the `qxp` app, launched fresh per test on the
  Simulator. XCUITest relaunches between tests; teardown is implicit.
- **Run target:** **iOS Simulator** (iOS 26+, matching the app's platform
  scope). Real-device runs are possible but add provisioning friction and
  permission-dialog flakiness — Simulator is the default. "Real accounts"
  means real chatmail creds, *not* real hardware.
- **Real relay:** `nine.testrun.org` — same relay the desktop suite and
  the qxp Instant-onboarding default use.
- **Peer (2nd account):** a **headless `DcContext`** running *inside the
  UITest bundle's own process*. The UITest bundle links
  `libdeltachat.xcframework` directly. No daemon, no WebSocket — the peer
  calls core APIs in-process. `qxpTests/TestHelper.swift`'s `DcTestCase`
  (fresh `DcAccounts`/`DcContext`, no-network local SQLite) is the
  working template for this.
- **Account model:** fixed pool of pre-registered persistent chatmail
  accounts in a gitignored `pool.json` (the same JSON file the desktop
  suite uses), leased to tests via `Pool`.

## Why the desktop stack does not carry over

Desktop: SPA in a browser ↔ loopback WebSocket ↔ separate `qxp-web` Rust
daemon. Three of the desktop suite's pillars are daemon/web artifacts:

| Desktop pillar | iOS |
|---|---|
| Playwright + Chromium | **XCUITest** |
| Vite dev server + `/ws` proxy + per-worker ports | **gone** — core is linked in-process |
| `qxp-web` daemon spawned per test | **gone** — `DcAccounts`/`DcContext` in-process |
| `data-testid` HTML attributes | **`accessibilityIdentifier`** |
| Peer = 2nd `qxp-web` daemon over JSON-RPC | Peer = headless `DcContext` in the UITest process |
| Pre-paired template = snapshot accounts-dir copied per test | same idea — snapshot accounts-dir, seeded via launch arg / copied for peer |
| Real `.env` pool, `nine.testrun.org` | shared `pool.json`, `nine.testrun.org` |

Net: the iOS suite is *simpler* in plumbing (no Vite, no proxy, no port
juggling) and *harder* in two specific places — the
`accessibilityIdentifier` sweep (nothing exists today) and iOS permission
dialogs.

## Current state

See "Implementation progress" above for what is built. The UI is mixed —
SwiftUI app shell + settings/onboarding, **UIKit** chat (`qxp/Chat/`,
`qxp/Navigation/ChatViewController.swift`); XCUITest drives both.
`qxpTests/` remains a separate XCTest **integration** suite (in-process
core, no UI) — untouched by this work.

## Scope

In scope — the user-visible surface, mirroring the desktop phases:
onboarding, chat list, 1:1 messaging, message actions, multi-select,
compose, group management, QR, multi-account, settings, search, in-chat
media browser, drafts, cross-cutting (keyboard/paste/escape analogues).

Out of scope for v1:
- **Visual / pixel regression.** XCUITest has `XCTAttachment` screenshots
  but no Playwright-style pixel diff. Deferred — would need
  `swift-snapshot-testing`, which violates the zero-dep rule, or a custom
  comparator. Revisit as a separate plan.
- **Push notifications / APNs.** Needs real device + entitlements +
  `notifier/` deploy. Out — covered by `push-notifications.md`.
- **Share extension** (`qxpShare/`). XCUITest can cross into other apps
  via the share sheet, but pair it with the share-extension plan, not v1.

## Repository layout (new)

```
ios/
  qxp/
    Core/TestMode.swift              test-mode launch-arg switch
    Support/AccessibilityID.swift    `enum TID` — shared into qxpUITests
  qxpUITests/                        XCUITest target
    Support/
      AppLaunch.swift     launches XCUIApplication in --qxp-test-mode
      Wait.swift          named timeouts + waitUntilVisible
      Pool.swift          pool.json loader + lease/release
      Peer.swift          headless DcContext peer (Increment 3b)
      pool.json           real creds (gitignored)
      pool.example.json   committed template
    Smoke/  Onboarding/  Messaging/  ...   one folder per phase
  qxp.xcodeproj                      + qxpUITests target
```

`pool.json` is the same JSON file the desktop suite uses
(`qxp-desktop/tests/pool.json`); placed by hand at
`qxpUITests/Support/pool.json`, gitignored, must be a `qxpUITests` target
resource. No iOS-side pool-registration script — the desktop
`ensure-pool.mjs` is the single pool maintainer for both suites.

## Element-addressing strategy — the `accessibilityIdentifier` sweep

Desktop addresses elements by `data-testid`; text is i18n-volatile and
class names churn. iOS has the exact analogue: **`accessibilityIdentifier`**.
XCUITest queries elements by it (`app.buttons["compose-button"]`), and it
is independent of the visible (localizable) label.

**Today: zero identifiers exist.** This sweep is the single biggest line
item — the iOS equivalent of the desktop "Phase 0 `data-testid` sweep."

Rules:
- One `qxp/Support/AccessibilityID.swift` (`enum TID`) holding kebab-case
  constants — the compile-time contract, mirroring `helpers/selectors.ts`.
  Lives in the `qxp` target, shared into `qxpUITests`.
- Tag concrete controls only. A SwiftUI `.accessibilityIdentifier` on a
  container propagates to and overwrites every descendant's identifier;
  UIKit views do not propagate.
- SwiftUI: `.accessibilityIdentifier(TID.composeButton)`.
- UIKit: `view.accessibilityIdentifier = TID.composerSend` in the chat
  cells / input bar / table controllers.
- **Discriminators** (chatId, msgId, accountId): desktop rides them on a
  sibling `data-*` attribute. iOS has no free-form attributes — encode
  into the identifier itself (`"chat-list-row.\(chatId)"`) or use
  `accessibilityValue` for mutable state. XCUITest matches both via
  `NSPredicate` (`identifier BEGINSWITH`, `value ==`).
- **Mutable state** desktop reads off `data-state` / `data-direction`
  (e.g. message bubble `pending → delivered → read`). iOS: put the stable
  identity in `accessibilityIdentifier`, the changing state in
  `accessibilityValue`, assert on `value` via `expectation`.

Sweep is mechanical, zero behaviour change → lands as its own PR(s),
sliced per phase: onboarding + chat-list identifiers first (unblocks
Phases 1–2), the rest added as each phase's specs are drafted.

## App test-mode (launch arguments)

Implemented in `qxp/Core/TestMode.swift`, read from
`ProcessInfo.processInfo.arguments` / `environment`:

- `--qxp-test-mode` — master switch (`TestMode.isActive`). **Done.**
- **Accounts dir override** — **done.** In test mode the app uses a fresh
  dir under its own `NSTemporaryDirectory()`, wiped on launch (no App
  Group, no legacy migration) → clean state per test.
- **Relay** — **done.** `QXP_TEST_RELAY` env var overrides the
  instant-onboarding relay; defaults to `nine.testrun.org`.
- **Notification prompt suppressed** — **done.** `LocalNotificationCenter`
  no-ops `requestAuthorization()` in test mode.
- **QR-scanner inject** — *not yet.* `ScanQrView` uses the camera; the
  Simulator has none. Phase 8 needs a test-mode paste/inject path for QR
  payloads.
- **Accounts-dir seed** — *not yet.* A `--qxp-test-accounts-seed <path>`
  arg (copy a snapshot accounts-dir before opening) is the iOS form of
  the desktop pre-paired template; deferred until templates are needed
  (see Open question 1).

Test-mode code is gated so it is dead weight in release builds.

## Peer pattern (two-account specs)

A spec that needs a second party leases a pool account and drives a
**headless peer** — a `DcContext` created *in the UITest process*:

```
Pool.lease(1) → creds
Peer.start(creds)              // DcAccounts + DcContext, configure(), startIO()
peer.send(toChatWith: mainAddr, text: "...")
peer.markSeenFresh()           // emits MDN → main's bubble advances to read
Peer.stop()
```

`DcTestCase` in `qxpTests/TestHelper.swift` already proves a headless
`DcContext` works (it does it no-network); the peer is that, plus
`configure()` against the real relay and `startIO()`. The UITest bundle
links `libdeltachat.xcframework` to get the symbols — the same framework
the app links.

**Pre-paired templates.** Live `secure_join` handshakes cost 30–150s and
flake. Mirror the desktop `account-templates/` idea: a setup step
(`ensure-pool`) pairs slot pairs once, snapshots both accounts-dirs, and
records a `manifest.json`. A pre-paired spec then:
- seeds the **main** snapshot into the app via `-qxpTestAccountsSeed`,
- loads the **peer** snapshot into the in-process peer `DcContext`,
- skips both UI login and the handshake.

## Account pool

One shared `pool.json` serves both suites — the desktop suite's
`ensure-pool.mjs` is the single maintainer (health-checks each slot via
`configure`, re-registers dead slots, rewrites `pool.json`). The iOS
suite has **no** registration script; it just reads a copy of `pool.json`
placed at `qxpUITests/Support/pool.json` (gitignored, bundled into the
`.xctest`). `pool.json` shape:

```json
{ "relayQr": "...", "poolSize": 10, "displayNamePrefix": "qxp e2e",
  "accounts": [ { "email": "...", "password": "..." } ] }
```

`Pool.swift` decodes it (`Codable`) and leases via a per-process
`Set<Int>` of in-use slots — XCUITest runs serially, so that is enough.
Parallelism (multiple Simulators) is a later optimisation, capped at
`poolSize ÷ accountsPerTest`. Don't run the desktop and iOS suites
against the same pool concurrently — they lease the same slots.

## iOS-specific gotchas (no desktop analogue)

- **Permission dialogs.** Camera, notifications, photo library, and
  especially the **Local Network** prompt (`LocalNetworkPrompt.swift`).
  Handle with `addUIInterruptionMonitor` and/or Simulator pre-grants
  (`simctl privacy <udid> grant ...`). The Local Network prompt is the
  known-flaky one — pre-grant it where possible.
- **Keyboard.** The Simulator's software keyboard intermittently covers
  targets. Use `XCUIElement.typeText` over key-by-key; toggle hardware
  keyboard off for determinism.
- **Launch cost.** Sim boot + app launch per test is slower than browser
  navigation — pre-paired templates matter more here than on desktop.
- **UIKit chat surface.** Table-view cell recycling: assert on cells via
  scroll-into-view + identifier, never by absolute index.
- **Cross-cutting phase reshape.** Desktop Phase 13 covers
  drag-drop / paste-attach / keyboard-shortcuts — desktop-only metaphors.
  The iOS analogue is share-sheet-in, long-press context menus, swipe
  actions, pull-to-refresh. Rename, do not transcribe.

## Coverage matrix (by phase)

Mirrors `e2e-tests-desktop.md` so coverage parity is auditable. Spec
counts approximate; iOS-renamed phases noted.

- **Phase 0 — infrastructure.** `qxpUITests` target; test-mode launch
  args in the app (`TestMode`); `AccessibilityID.swift` (`TID`); `Pool` /
  `AppLaunch` / `Wait` helpers (`Peer` lands in Increment 3b); identifier
  sweep, sliced per phase. *(Done.)*
- **Phase 1 — onboarding** (~4): instant, manual login, backup import,
  backup receive (add-second-device).
- **Phase 2 — chat list** (~7): load + sort, archive, pin, mute,
  mark-unread, delete, list search.
- **Phase 3 — 1:1 messaging** (~9): send/receive text with state-glyph
  progression, attachments (image / file / audio / video / multi),
  voice, gif, vcard, markdown, contact request, image lightbox, gallery.
- **Phase 4 — message actions** (~8): reply, edit, delete, delete-for-
  everyone, forward, copy, reactions, multi-select.
- **Phase 5 — multi-select** (~1): selection bar count / forward / copy /
  delete / cancel.
- **Phase 6 — compose** (~4): one-to-one, group, channel, contact
  picker, delete contact.
- **Phase 7 — group management** (~7): change name, change image, add
  member, remove member, leave, QR invite, group-join.
- **Phase 8 — QR** (~4): show, scan-paste (via the test-mode QR inject
  path), verify, channel-join, group-join.
- **Phase 9 — multi-account** (~4): add second account, switch, logout,
  cross-account isolation.
- **Phase 10 — settings** (~12): profile, appearance theme + accent,
  about, chats & media, blocked contacts, backup export, connectivity,
  logs, proxy, add second device.
- **Phase 11 — search** (~3): chatlist search, global message search,
  in-chat message search.
- **Phase 12 — media browser** (~5): images, audio, files, empty state,
  delete from browser, jump-from-tile.
- **Phase 13 — drafts** (~3): persist on chat switch, hydrate on return,
  clear on send.
- **Phase 14 — cross-cutting, iOS-renamed** (~6): jump-from-quote,
  share-sheet-in (replaces drag-drop), long-press context menu, swipe
  actions, escape/back handling, pull-to-refresh.
- **Phase 15 — visual regression.** Deferred (see Scope).

## Make / xcodebuild targets

```
# ios/Makefile
make test-e2e   # xcodebuild test -scheme qxp -only-testing:qxpUITests \
                #   -destination "$(DESTINATION)"
                # DESTINATION default: platform=iOS Simulator,name=iPhone 17 Pro Max
```

`qxpUITests` is a target in the existing `qxpTests.xctestplan` (no
separate plan). The pool comes from the desktop suite (see Account pool)
— there is no iOS `make test-accounts`.

## Plumbing pre-requisites

All four are **done** (Increments 1–3a):
1. `qxpUITests` target in `qxp.xcodeproj`. (UI tests are black-box — no
   `@testable import qxp`; the Increment-3b peer links
   `libdeltachat.xcframework` directly, not app internals.)
2. Test-mode launch-argument handling (`TestMode`, wired into `AppState`).
3. `AccessibilityID.swift` + onboarding identifier sweep.
4. `pool.json` placed at `qxpUITests/Support/pool.json`.

## Phase ordering and dependencies

Phase 0 → Phase 1 (proves the harness end-to-end on the simplest UI
flow) → Phase 3 `send-receive-text` analogue (proves the headless peer
pipeline) → remaining phases in any order, each gated on its slice of the
identifier sweep.

## Success criteria

- `make test-e2e` green, deterministic, on a clean checkout after
  `make test-accounts`.
- Every phase in the matrix has at least its listed specs, all green.
- No spec depends on another spec's residue — each launches the app
  fresh against an isolated accounts dir.
- The identifier sweep is complete for every element any spec touches;
  specs reference `TID.*`, never visible text.

## Open questions

1. **Snapshot seeding path.** How does `-qxpTestAccountsSeed` get a
   snapshot dir to a location the sandboxed app can read? Options: bundle
   snapshots as UITest target resources and have the runner pass a
   bundle path the app copies from; or push via `XCUIApplication`'s
   launch environment + a pre-test `simctl` file push. Decide in Phase 0.
2. **Real device vs Simulator in CI.** Default Simulator. Real-device
   adds APNs/permission realism but needs a provisioned runner — defer.
3. **Parallelism.** Multiple Simulators × pool size. Serial for v1.
4. **Visual regression.** Zero-dep constraint vs `swift-snapshot-testing`
   — separate plan.

## Out-of-scope follow-ups (separate plans)

- Visual / pixel-diff regression suite.
- Share-extension UI tests (pair with `share-extension.md`).
- Push-notification delivery tests (needs `push-notifications.md` +
  device).
