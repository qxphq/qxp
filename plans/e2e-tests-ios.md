# PLAN: qxp iOS — exhaustive E2E (UI) test suite

iOS counterpart of `e2e-tests-desktop.md`. Same mission: drive the **real
UI** end-to-end against a **real chatmail relay** with **real accounts**,
make the suite the regression net for UI work. Failing suite blocks merge.

This is **not a port** of the desktop suite — specs do not transpile. The
*architecture* ports; the driver, the element-addressing scheme, and the
peer mechanism are all reimplemented for iOS.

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
  accounts, creds in a gitignored `.env`-equivalent, leased to tests via a
  helper.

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
| Real `.env` pool, `nine.testrun.org` | reused as-is |

Net: the iOS suite is *simpler* in plumbing (no Vite, no proxy, no port
juggling) and *harder* in two specific places — the
`accessibilityIdentifier` sweep (nothing exists today) and iOS permission
dialogs.

## Current state

- `qxpTests/` — XCTest **integration** tests only: in-process core, no UI,
  no network. ~71 tests (28 pure logic + 41 integration), many stubs
  still empty.
- **No XCUITest target. Zero `accessibilityIdentifier` in `qxp/`. No
  test-mode launch argument handling.**
- UI is mixed: SwiftUI app shell + settings/onboarding; **UIKit** chat
  (`qxp/Chat/`, `qxp/Navigation/ChatViewController.swift`). XCUITest
  handles both — identifiers attach to `UIView` and SwiftUI views alike.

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
  qxpUITests/                 NEW XCUITest target
    Support/
      TIDs.swift              accessibilityIdentifier string constants
      Pool.swift              .env pool loader + lease/release
      Peer.swift              headless DcContext peer driver
      AppFixture.swift        launch helpers (fresh / pre-paired)
      Wait.swift              expectation/timeout helpers
      Templates/              pre-paired snapshot accounts-dirs + manifest
        .env                  real creds (gitignored)
        .env.example          committed template
        manifest.json
    Smoke/
    Onboarding/
    ChatList/
    Messaging/
    ...                       one folder per phase
  qxp.xcodeproj               + qxpUITests target, links libdeltachat
  scripts/ensure-pool.swift   idempotent pool registration / health check
```

The pool `.env` lives under the UITest target (gitignored). The
committed `e2e-tests-desktop.md` pool format is reused verbatim.

## Element-addressing strategy — the `accessibilityIdentifier` sweep

Desktop addresses elements by `data-testid`; text is i18n-volatile and
class names churn. iOS has the exact analogue: **`accessibilityIdentifier`**.
XCUITest queries elements by it (`app.buttons["compose-button"]`), and it
is independent of the visible (localizable) label.

**Today: zero identifiers exist.** This sweep is the single biggest line
item — the iOS equivalent of the desktop "Phase 0 `data-testid` sweep."

Rules:
- One `TIDs.swift` (or namespaced enums) holding kebab-case constants —
  the compile-time contract, mirroring `helpers/selectors.ts`.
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

The app must support a test mode, read once in `AppState.initialize()`
from `ProcessInfo.processInfo.arguments` / `environment`:

- `-qxpTestMode 1` — master switch.
- **Accounts dir override.** Prod stores accounts in the App Group
  container (`group.chat.qxp`). XCUITest cannot `mkdtemp` inside another
  app's sandbox, so the *app* must, in test mode, use a fresh dir under
  its own `NSTemporaryDirectory()` and wipe it on launch → clean state
  per test without the runner touching the filesystem.
- `-qxpTestAccountsSeed <path>` — optional: copy a snapshot accounts-dir
  into place before opening it. This is the iOS form of the desktop
  pre-paired template (main side). The runner stages the snapshot into a
  shared location the app can read (e.g. the app's own Documents, pushed
  via a pre-test step, or bundled into the UITest target's resources).
- **Relay** → `nine.testrun.org` (the Instant default already; assert it
  is not overridden).
- **Push/APNs disabled** in test mode.
- **QR-scanner stub.** Desktop stubs `BarcodeDetector`. iOS `ScanQrView`
  uses the camera — the Simulator has no camera. Test mode must expose a
  paste/inject path for QR payloads (a hidden text field gated on
  `-qxpTestMode`, or accept the payload via launch env).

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

Reuse the desktop pool format and `nine.testrun.org`. ~10 real chatmail
accounts, creds in a gitignored `.env` under `qxpUITests/Support/`.
`scripts/ensure-pool.swift` is the idempotent maintainer — health-checks
each slot via `configure`, re-registers dead slots, rewrites `.env`,
builds the pre-paired pair/trio templates. Pure core JSON-RPC chain
(`add_account` → `set_config_from_qr "dcaccount:nine.testrun.org"` →
`configure`), no direct relay HTTP — same as desktop's `ensure-pool.mjs`.

Lease/release is a simple in-process registry (`Pool.swift`) — XCUITest
runs serially by default, so a per-process `Set<Int>` of in-use slots is
enough. Parallelism (multiple Simulators) is a later optimisation, capped
at `poolSize ÷ accountsPerTest`.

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

- **Phase 0 — infrastructure.** `qxpUITests` target; links
  `libdeltachat.xcframework`; test-mode launch args in the app; `TIDs.swift`;
  `Pool` / `Peer` / `AppFixture` / `Wait` helpers; `ensure-pool.swift`;
  identifier sweep for onboarding + chat list.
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
# ios/Makefile additions
make test-accounts   # ensure-pool.swift: health-check pool, rebuild templates
make test-e2e        # xcodebuild test -scheme qxp -testPlan qxpUITests \
                     #   -destination 'platform=iOS Simulator,name=iPhone 17'
make test-e2e-clean  # erase the test Simulator, nuke temp accounts dirs
```

A `qxpUITests.xctestplan` (alongside the existing `qxpTests.xctestplan`)
selects only the UITest target and sets per-test timeouts.

## Plumbing pre-requisites

Before Phase 1 specs can start:
1. `qxpUITests` target created in `qxp.xcodeproj`, linking
   `libdeltachat.xcframework` and `@testable import qxp` is **not** used
   (UI tests are black-box) — the peer uses the core framework directly,
   not app internals.
2. Test-mode launch-argument handling merged into `AppState`.
3. `TIDs.swift` + onboarding/chat-list identifier sweep merged.
4. Pool registered (`make test-accounts`), `.env` populated, gitignored.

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
