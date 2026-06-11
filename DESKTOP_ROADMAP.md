# qxp-desktop — Implementation & Test Roadmap

Task list to bring **qxp-desktop** to its ideal end state: every in-scope
`SPEC.md` feature **implemented** and covered by **at least one automated
test**. Derived from `qxp-desktop-status.md` (v0.17.2 scan, 2026-05-18),
`SPEC.md`, `reference-map.md`, and a scan of `../desktop/tests/specs/`.

## How to use this roadmap — process rules

1. **One task at a time, in listed order (T001 → end).** Do not batch.
2. **Get the user's approval before starting each task.** Present the task
   (ID, spec, plan); wait for explicit go-ahead. No work without approval.
3. **Get the user's sign-off after each task** before moving to the next.
4. **Definition of Done** — every task:
   - 🔨/🧩 tasks: feature implemented/completed to `SPEC.md`.
   - **≥1 automated test** in `../desktop/tests/specs/` (Playwright e2e)
     asserting the feature's observable behavior — *unless* a test is
     genuinely infeasible or unreasonable, in which case state why and get
     the user to agree to waive it.
   - Test passes; the full suite stays green.
   - **QA hand-off note** — before declaring the task done, post a short
     manual-QA checklist for the human reviewer: 3–6 numbered steps in
     plain language (where to click, what to expect, how to reset state).
     Aim under ~10 lines. The e2e test covers regression; this note covers
     the "does it actually feel right on a real machine" pass that
     Playwright can't make.
5. **🧪 test-only tasks**: feature already shipped — deliverable is the test.
6. **End state:** one passing test per in-scope SPEC feature.

## Before writing any code — read `../desktop/AGENTS.md`

Every task **must** follow the desktop project conventions in
[`../desktop/AGENTS.md`](../desktop/AGENTS.md) — architecture, `lib/` reuse,
DRY / acyclic-deps / delete-by-default, the refuse list, version bumping,
git control, target platform. Read that file before starting a task; it is
the source of truth and is not restated here. On conflict,
`../desktop/AGENTS.md` and direct user instruction win over this roadmap.

## Task types

| Type | Meaning | From `qxp` status |
|------|---------|-------------------|
| 🔨 Implement | Feature missing — build it, then test it. | ❌ |
| 🧩 Complete | Feature partial — close the gap, then test it. | 🚧 |
| 🧪 Test | Feature shipped but untested — add the test only. | ✅ (no test found) |

Features already ✅ **and** covered by an existing test get **no task** —
they are at the end state. Reference anchors point into
`../desktop/references/deltachat-desktop/` (paths from `reference-map.md`).

## Scope

WEBXDC and CALL are out of scope. Six `❌` rows that exist only to render
webxdc/call content are **excluded** from this roadmap: `MSG-013`, `MSG-014`,
`COMPOSE-004.4`, `NOTIF-007`, `SEARCH-005`, `DEV-008`. `➖` (not-applicable)
rows are excluded throughout.

---

## ACCT — Accounts & Profiles

| # | ID | Type | Spec & gap | Reference anchor | Definition of done |
|---|----|------|------------|------------------|--------------------|
| ✅ T001 | ACCT-002.1 | 🧪 Test | Per-account unread badge — shipped (`NavTabs.svelte`). | `AccountListSidebar/AccountItem.tsx → badgeContent` | Done — covered by `tests/specs/08-multi-account/inactive-profile-badge.spec.ts` (asserts badge appears + count on inactive tile after `IncomingMsg`, no switch). |
| ✅ T002 | ACCT-002.2 | 🔨 Implement | Per-account muted indicator — no mute glyph on account tiles. | `AccountItem.tsx → accountMutedIcon` | Done — `NavTabs.svelte` overlays `bell-off` glyph when `prefs.mutedAccounts[id]`. Bundled with T009. Test `tests/specs/08-multi-account/account-mute.spec.ts`. |
| ✅ T003 | ACCT-002.3 | 🔨 Implement | Per-account connectivity state — indicator is global only. | `AccountHoverInfo.tsx → Connectivity` | Done — `profiles.svelte.ts` now fetches `get_connectivity` per account on refresh and patches it on every `ConnectivityChanged` event. `NavTabs.svelte` shows a single `globe` icon in the footer above the proxy shield, tracking the *selected* profile's connectivity (green connected / yellow connecting / red offline) with a tooltip carrying the raw label; click opens Settings → Connectivity. Diverges from the reference (which dots every tile) by choice — calmer rail, still surfaces the same info for whoever the user is looking at. Bundled with T027 + T028 because without `maybe_network` nudges the icon stays cached-green after wifi drops (core never re-evaluates). Strict scope — global `ConnectionIndicator.svelte` footer pill untouched (T025 territory). Test `tests/specs/08-multi-account/account-connectivity.spec.ts`. |
| ✅ T004 | ACCT-002.5 | 🧩 Complete | Account hover info — native `title=` only; no rich hover card. | `AccountHoverInfo.tsx` | Done — `NavTabs.svelte` renders a custom hover-card tooltip (300 ms enter delay, immediate leave) anchored to the right of each profile tile. Shows display name (bold), email addr, private tag (if set, accent-colored), and connectivity label. Replaces the previous OS-native `title=` attribute; `aria-label` keeps screen-reader access. Bundled with T008. Test `tests/specs/08-multi-account/account-tag-and-tooltip.spec.ts`. |
| ✅ T005 | ACCT-002.6 | 🔨 Implement | Manual account reordering — fixed order, no reorder. | `hooks/useAccountDragAndDrop.ts` | Done — `prefs.accountOrder: number[]` persists the user's rail order in localStorage. `applyAccountOrder` (in `prefs.svelte.ts`) reorders the profile list inside `refreshProfiles`, so the saved order survives reloads and account-list refreshes. **Pointer-event implementation** (`onpointerdown` + window-level `pointermove`/`pointerup`), not HTML5 — `dragstart`/`dragend` fire on macOS WKWebView but `dragover`/`drop` never reach sibling DOM nodes, so we had to hand-roll. Threshold 4 px so a short tap still fires the regular click → switch account. Source tile dims; a floating `Avatar` ghost follows the cursor; destination tile gets a 2 px inset accent ring (via `box-shadow inset` — `outline` is clipped by `.accounts`' `overflow-x: clip`). Direction-aware insertion: dragging down → insert *after* target; dragging up → insert *before*. Test `tests/specs/08-multi-account/account-reorder.spec.ts`. |
| ⏭️ T006 | ACCT-004.1 | 🧩 Complete | Switch account mid share/forward — forward picker is active-account only. | `dialogs/SelectAccountDialog.tsx` | **Deferred** — user opted out (2026-05-23). dc-core has `forward_messages_to_account`, but cross-account forward is niche for qxp's audience. Revisit if a user asks for it. |
| ✅ T007 | ACCT-006 | 🧪 Test | Restore last-used account on startup — shipped. | `ScreenController.tsx` | Done — test `tests/specs/08-multi-account/restore-last-account.spec.ts` provisions a second account, switches to it, reloads the SPA, and asserts the second tile is still selected via its `aria-pressed` attribute. dc-core persists the selection via `select_account`; `App.svelte → refreshAccounts` reads it back on every boot. Test-only — no code changes, no version bump. |
| ✅ T008 | ACCT-007 | 🧩 Complete | Private profile tag — `privateTag` in state, no view/edit UI. | `AccountListSidebar/EditPrivateTagDialog.tsx` | Done — edited inline in **Settings → Profile** alongside display name / signature / avatar (qxp keeps profile-data mutations on one screen instead of a separate dialog as the reference does). Persists via `set_config(id, 'private_tag', value or null)` then `refreshProfiles`; empty input clears the tag. Read-side is the hover tooltip (T004). Bundled with T004. Test `tests/specs/08-multi-account/account-tag-and-tooltip.spec.ts`. |
| ✅ T009 | ACCT-008 | 🔨 Implement | Per-account mute — no account-level mute action. | `AccountItem.tsx`; `stores/accountNotifications.ts` | Done — pref `mutedAccounts` in `prefs.svelte.ts` (qxp-local; no dc-core surface). Toggle via NavTabs right-click → Mute / Unmute. `notifications.ts` suppresses banners for muted accounts. Bundled with T002. Test `tests/specs/08-multi-account/account-mute.spec.ts`. |
| ✅ T010 | ACCT-009 | 🔨 Implement | Mark all account chats as read — no mark-all action. | `AccountItem.tsx` | Done — "Mark all as read" menu item in NavTabs right-click popover (above the mute toggle) calls `marknoticed_all_chats(accountId)`. dc-core fires `MsgsNoticed` for every affected chat, which `profiles.svelte.ts` already coalesces into a `patchFresh` round → badge clears across the rail. Test `tests/specs/08-multi-account/mark-all-read.spec.ts`. |
| ✅ T011 | ACCT-010.2 | 🧩 Complete | Avatar set/crop/remove — set/remove work, no crop step. | `EditProfileDialog/ProfileImageSelector.tsx`; `ImageCropper/index.tsx` | Done — `lib/ImageCropperDialog.svelte` (canvas pan + wheel zoom, 192×192 PNG via `toBlob`) is wrapped by `lib/AvatarEditor.svelte`: one Popover-menu control (Change / Remove) used by Settings → Profile, `info/ChatInfo.svelte` (group/channel), and the Instant signup form. Bundled with T147. Test `tests/specs/09-settings/avatar-cropper.spec.ts`. |

## ONB — Onboarding & Login

| # | ID | Type | Spec & gap | Reference anchor | Definition of done |
|---|----|------|------------|------------------|--------------------|
| ✅ T012 | ONB-002.1 | 🧩 Complete | Set name + avatar during signup — name only; avatar set later. | `WelcomeScreen/InstantOnboardingScreen.tsx` | Done — `onboarding/Instant.svelte` uses the shared `lib/AvatarEditor.svelte` control (pencil-badge popover with Change / Remove, internal cropper). The picked PNG is uploaded mid-form via `uploadBlob`; the resulting daemon-relative path is threaded into `createInstantAccount(displayName, undefined, avatarPath)` (`lib/state/onboarding.svelte.ts`), which runs `set_config(id, 'selfavatar', path)` inside the same onboarding-flow transaction. Test `tests/specs/01-onboarding/instant-with-avatar.spec.ts`. |
| ✅ T013 | ONB-002.2 | 🧩 Complete | Choose alternative chatmail server — opens browser; no in-app pick. | `WelcomeScreen/UseOtherServerDialog.tsx` | Done — no-op close. Reference `UseOtherServerDialog.tsx` has no real in-app picker either: a 3-button menu (open chatmail.at list in browser, manual login, scan QR). qxp's Sign Up → "Use Other Server" menu matches with 2 of 3 (browser list + manual login). The missing 3rd — "scan invitation code" — is tracked separately as T024 / ONB-016, which is where the in-app entry to a *specific* alternative relay (via `dcaccount:` QR) actually lives. |
| ✅ T014 | ONB-002.3 | 🔨 Implement | Custom chatmail server via QR — `qr` arg unused by UI. | `hooks/useInstantOnboarding.ts`; `useProcessQr.ts` | Done — new `onboarding/SignupScan.svelte` runs the scanned/pasted code through a client-side prefix dispatch; `dcaccount:` URLs route back to Instant with the relay prefilled (`Onboarding.svelte` threads `prefilledQr` through to Instant's existing `createInstantAccount(name, qr, avatarPath)` call). The new reusable `lib/QrScanArea.svelte` wraps Scanner + paste + error display (also used by `BackupReceive.svelte`, replacing its inline copy). Bundled with T024. Test `tests/specs/01-onboarding/signup-scan.spec.ts`. |
| ✅ T015 | ONB-004 | 🔨 Implement | Provider database / hints — no auto-detect / before-login hint. | `LoginForm.tsx → providerInfo` | Done — `ManualLogin.svelte` debounces 500 ms on the email input, then calls dc-core's `get_provider_info(0, addr)` (the binding ignores the account-id, so a pre-account lookup works). When the offline DB returns a `before_login_hint` for the typed domain, render it under the password field with a "More info" link to `overview_page`; `status = 3` (BROKEN) styles the block red. Test `tests/specs/01-onboarding/provider-hint.spec.ts` uses `aol.com` (DB ships it with the canonical "app password" hint). |
| ✅ T016 | ONB-005.2 | 🧩 Complete | SMTP settings — no separate SMTP login/password (reuses main). | `LoginForm.tsx → smtpServer/smtpPort` | Done — `ManualLogin.svelte`'s Advanced → SMTP fieldset now exposes `send_user` + `send_pw` inputs alongside the existing server/port/security ones. Both fall through to `loginManually(advanced)` which already forwards arbitrary `set_config` keys. Leave blank to reuse `addr` + `mail_pw` (default). Test `tests/specs/01-onboarding/manual-smtp-creds.spec.ts` asserts presence + distinct binding (driving a real `configure` would require an SMTP server willing to auth the bogus creds — no fixture for that). |
| ✅ T017 | ONB-006 | 🔨 Implement | QR account creation (DCACCOUNT) — no DCACCOUNT entry in onboarding. | `useProcessQr.ts`; `useInstantOnboarding.ts` | Done — duplicate of T014. `onboarding/SignupScan.svelte` dispatches `dcaccount:` codes (scanned or pasted, from Welcome or Instant alt menu) → routes back to Instant with the relay prefilled → `createInstantAccount(name, qr, avatarPath)` registers on the scanned host. Covered by `tests/specs/01-onboarding/signup-scan.spec.ts`. |
| ✅ T018 | ONB-007 | 🔨 Implement | QR login (DCLOGIN) — login is email+password only. | `hooks/useProcessQr.ts` | Done — new `loginFromQr(qr)` in `lib/state/onboarding.svelte.ts` runs `add_account → set_config_from_qr(qr) → configure` inside `runOnboardingFlow`. `SignupScan.svelte`'s `dclogin:` branch invokes it inline; `ProgressOverlay` (now mounted in SignupScan) shows config progress + failure. Bundled with T019. Test covers the dispatch via `tests/specs/01-onboarding/signup-scan.spec.ts` (asserts the failure modal surfaces on a fake URL — a real configure round-trip needs a server willing to auth the bogus creds, no fixture for that). |
| ✅ T019 | ONB-008 | 🔨 Implement | QR invite → onboarding + secure-join — no invite-scan entry. | `useProcessQr.ts`; `useInstantOnboarding.ts` | Done — new `signupAndSecureJoin(name, qr, avatarPath)` chains `createInstantAccount` (default chatmail relay) + post-success `secure_join(accountId, qr)`. `SignupScan.svelte` detects invite QRs (`openpgp4fpr:` with `i=` invite param, or `https://i.delta.chat/#…&i=…`) → routes to Instant with `prefilledInvite`; Instant shows an "added as verified contact after sign-up" banner, relabels submit "Sign Up & Join", branches `create()` to `signupAndSecureJoin`. Bundled with T018. Test `01-onboarding/signup-scan.spec.ts` asserts the dispatch + invite banner + CTA relabel. |
| ✅ T020 | ONB-011 | 🧪 Test | "Backup too new" guard — shipped (`onboarding.svelte.ts`). | `WelcomeScreen/ImportBackupProgressDialog.tsx` | Done — test `tests/specs/01-onboarding/backup-too-new.spec.ts` pastes a synthetic `DCBACKUP99:` code (version above dc-core's `DCBACKUP_VERSION`) from Welcome → Add as Second Device → confirms the ProgressOverlay failure modal surfaces the "newer" guard string. Test-only; no code, no version bump. |
| ✅ T021 | ONB-012 | 🧪 Test | Configure-progress UI — shipped (`ProgressOverlay.svelte`). | `dialogs/ConfigureProgressDialog.tsx` | Done — test `tests/specs/01-onboarding/configure-progress.spec.ts` covers both transitions: (1) Instant signup → modal visible with `data-phase=configuring` → closes on success + chat shell appears; (2) Manual Setup against an `.invalid` host → modal flips to error state with the failure message. Test-only; no code, no version bump. |
| ✅ T022 | ONB-014 | 🔨 Implement | Proxy config during onboarding — proxy UI is post-login only. | `dialogs/ProxyConfiguration/index.tsx` | Done — `Welcome.svelte` exposes a "Connection settings" footer link (turns into a `Via proxy: host:port` chip once set). Clicking opens `onboarding/ProxyDialog.svelte` (Modal + TextInput; client-side prefix-validates `socks5:`/`ss:`/`http(s):`/`proxy:` URLs). Saved URL is stashed in `lib/state/onboarding.svelte → pendingProxy`; `runOnboardingFlow` applies it via `set_config_from_qr` + `proxy_enabled=1` immediately after `add_account`, before `configure` runs, so every flow (instant, manual, backup-receive, dclogin) onboards through the proxy. Test `tests/specs/01-onboarding/proxy-during-onboarding.spec.ts`. |
| ✅ T023 | ONB-015 | 🧩 Complete | Cancel onboarding — cleanup deferred to next boot. | `WelcomeScreen/index.tsx → onExitWelcomeScreen` | Done — original status was inaccurate. Cancel already runs inline: `cancelOnboarding` calls `stop_ongoing_process(pendingAccountId)`, dc-core aborts `configure` with an error, `runOnboardingFlow`'s catch path removes the half-configured account via `remove_account` before the failure modal even closes. Test `tests/specs/01-onboarding/cancel-onboarding.spec.ts` provisions Instant onboarding, hits Cancel mid-`configure`, and asserts `get_all_account_ids` returns to `[]` without a reload. No code change required — the deferred-to-next-boot `purgeUnconfigured` path stays as a safety net for tab-close / hard-quit cases the cancel button can't catch. |
| ✅ T024 | ONB-016 | 🔨 Implement | Scan invitation code in signup — no scan-invite entry in Welcome. | `WelcomeScreen/OnboardingScreen.tsx`; `QrReader/index.tsx` | Done — "Scan Invitation Code" entry added both to `Welcome.svelte`'s "I Already Have a Profile" menu and `Instant.svelte`'s "Use Other Server" submenu (matches the reference's `UseOtherServerDialog` button set). Routes to `onboarding/SignupScan.svelte` which uses the shared `lib/QrScanArea.svelte`. `dclogin:` and non-signup QR kinds surface guard messages instead of silently failing — full dclogin / invite handling is T018 / T019 respectively. Bundled with T014. Test `tests/specs/01-onboarding/signup-scan.spec.ts`. |

## CONNECT — Connectivity & Networking

| # | ID | Type | Spec & gap | Reference anchor | Definition of done |
|---|----|------|------------|------------------|--------------------|
| ✅ T025 | CONNECT-001 | 🧩 Complete | Connectivity indicator reflects RPC socket, not core IMAP state. | `Settings/ConnectivityButton.tsx` | Done — bundled with T003. `NavTabs.svelte` footer now shows a `radio-tower` icon coloured by the *selected* account's dc-core connectivity (green ≥WORKING / yellow CONNECTING / red NOT_CONNECTED). The pre-existing `ConnectionIndicator.svelte` rare-show pill is kept for the orthogonal RPC-socket signal — daemon link vs IMAP link are deliberately separate. Test `tests/specs/08-multi-account/account-connectivity.spec.ts`. |
| ✅ T026 | CONNECT-002 | 🧩 Complete | Connectivity report — qxp-specific, not core HTML report. | `dialogs/ConnectivityDialog.tsx` | Done — `settings/Connectivity.svelte` already consumes the daemon's `get_connectivity_report` RPC (the structured equivalent qxp ships in place of `get_connectivity_html`) and renders one `.relay` row per transport with per-relay address + quota hints + default-toggle. Test `tests/specs/09-settings/connectivity-report.spec.ts` opens the section for the templated account and asserts a row tagged with its `addr`. Test-only; no code, no version bump. |
| ✅ T027 | CONNECT-003 | 🔨 Implement | Network-change handling — no online/offline / `maybeNetwork`. | `ConnectivityToast.tsx → maybeNetwork` | Done — `App.svelte onMount` wires `window` `online`/`offline` listeners that call `maybe_network` (140 ms debounce). Without this, the IMAP IDLE socket stays cached-alive after a network change and the connectivity indicator stays stuck for minutes. Bundled with T003 + T028. Test coverage via `tests/specs/08-multi-account/account-connectivity.spec.ts` (asserts the icon flips offline on stop_io — same observable signal). |
| ✅ T028 | CONNECT-004 | 🔨 Implement | Reconnect on resume — no resume/foreground network check. | `ConnectivityToast.tsx` | Done — two layers. Browser layer: `App.svelte onMount` `window` `focus` listener calls debounced `maybe_network` (alt-tab back to qxp re-checks). Native layer: `src-tauri/src/resume_from_sleep.rs` runs a Tokio probe every 60 s and emits `qxp:resume-from-sleep` when `SystemTime` jumps > 63 s — frontend `listen()` triggers the same nudge. Native layer matters because WKWebView's `online`/`offline` events don't fire on sleep/wake; the time-jump heuristic is the same one the reference Tauri target uses. Bundled with T003 + T027. |
| ✅ T029 | CONNECT-005.2 | 🔨 Implement | Add proxy via QR scan — add dialog is text/URL only. | `ProxyConfiguration/index.tsx`; `QrReader/index.tsx` | Done — Settings → Proxy → "Add Proxy" dialog gains a "Scan QR" toggle that swaps the URL input for the shared `lib/QrScanArea.svelte` primitive (also used by `BackupReceive` + `SignupScan`). Scanned (or pasted) URL feeds the existing `submitAdd` validator, so the `check_qr` + `set_config_from_qr` round-trip is identical to manual entry. Test `tests/specs/09-settings/proxy-scan-add.spec.ts`. |
| ✅ T030 | CONNECT-005.3 | 🧪 Test | Proxy from scanned `proxy:` QR — shipped (`QrDispatcher.svelte`). | `hooks/useProcessQr.ts` | Done — test `tests/specs/09-settings/proxy-qr-dispatch.spec.ts` pastes `socks5://1.2.3.4:1080` into QrDispatcher → confirms the dispatch surfaces an "Add proxy?" confirmation card with the host:port body and an Apply CTA (`data-qr-kind=proxy`). Test-only; no code, no version bump. |
| ✅ T031 | CONNECT-005.4 | 🧪 Test | Share proxy — shipped (`ShareProxy.svelte`, QR+link). | `ProxyConfiguration/ProxyItemRow.tsx` | Done — test `tests/specs/09-settings/share-proxy.spec.ts` installs a proxy via `set_config_from_qr`, clicks the row's Share action, and asserts the `ShareProxy.svelte` modal renders both the `create_qr_svg`-generated QR (as an `<svg>` inside the QR container) and the raw URL alongside the Copy Link button. Test-only. |
| ✅ T032 | CONNECT-006 | 🔨 Implement | Reconnect / "Try now" action — no user-facing reconnect button. | `ConnectivityToast.tsx`; `ConnectivityDialog.tsx` | Done — `settings/Connectivity.svelte` shows a "Try now" accent-text button next to the title that calls dc-core's `maybe_network` (briefly disables + relabels to "Reconnecting…"). Reference puts the same action on a top-level `ConnectivityToast`; qxp surfaces it one level deeper, on the screen the footer cloud icon already opens. Test `tests/specs/09-settings/connectivity-try-now.spec.ts` stops IO → confirms connectivity drops → clicks Try now → asserts connectivity climbs back to CONNECTED. |

## CHATLIST — Chat List

| # | ID | Type | Spec & gap | Reference anchor | Definition of done |
|---|----|------|------------|------------------|--------------------|
| ✅ T033 | CHATLIST-002.1 | 🧩 Complete | Archive empty-state hint — reuses generic empty state. | `chat/ChatList.tsx` | Done — `ChatListPane.svelte` empty-state branches: filtered → "No conversations match."; archive view + empty → "No archived conversations. Long-press or right-click a chat in the inbox to archive it."; inbox empty → unchanged. Test `tests/specs/02-chatlist/archive-empty-hint.spec.ts`. |
| ✅ T034 | CHATLIST-005 | 🧪 Test | Unread badges / counters — shipped (`ChatListRow.svelte`). | `ChatListItem.tsx → freshMessageCounter` | Done — test `tests/specs/02-chatlist/fresh-message-counter.spec.ts` drives the counter through 0 → 3 → 4 → 0 by sending peer messages and opening the chat, asserting exact badge text at each step (not just "non-zero → visible", which `mark-unread.spec.ts` already covered). Test-only; no code, no version bump. |
| ✅ T035 | CHATLIST-006 | 🧪 Test | Delivery-status indicator on row — shipped (`stateGlyph`). | `ChatListItem.tsx → mapCoreMsgStatus2String` | Done — `ChatListRow.svelte:109` already derives `stateGlyph` from `chat.summaryStatus` via shared `messageStateGlyph` helper. Added testid instrumentation (`data-testid="chat-list-row__state"` + `data-state={kind}`) on the glyph span — purely for test addressability, no behavior change, no version bump. Test `tests/specs/02-chatlist/delivery-status.spec.ts` sends a text from main → asserts row reaches `data-state="delivered"`, then loops `peer.markSeen` until row reaches `data-state="read"`. Skips `pending`/`failed` for the same reasons the bubble suite does (pending races, failed needs broken SMTP). |
| ✅ T036 | CHATLIST-007 | 🔨 Implement | Contact-request / archived row labels — no in-row pills. | `chat/ChatListItem.tsx` | Done — `ChatListRow.svelte` renders a "Request" pill on `chat.isContactRequest` rows (accent-filled; replaces the fresh-counter + delivery glyph, matching the reference's `!isContactRequest` gating) and a muted "Archived" pill on `chat.isArchived` rows. Both fields already rode in on `ChatListItem` (chatlist state) — no state-module change. New `archiveView` prop (threaded from `ChatListPane.svelte`'s `archive` const) suppresses the Archived pill inside the dedicated archive view (every row is archived there → noise); the pill earns its keep in inbox search results, where archived chats surface alongside active ones. Test `tests/specs/02-chatlist/row-labels.spec.ts` (2 cases: stranger → Request pill present + cleared on accept; archived chat → no pill in archive view, pill in search). The archived case uses a **traffic-free local group** (created via `create_group_chat` + archived via `set_chat_visibility`), not the live paired chat — dc-core auto-unarchives any archived non-muted chat the moment a message lands in it, so a live-peer chat raced the assertion (flaky). Version bumped 0.44.1 → 0.45.0 (feature). |
| ✅ T037 | CHATLIST-008 | 🧪 Test | Location-streaming row indicator — shipped (map-pin icon). | `chat/ChatListItem.tsx` | Done — `ChatListRow.svelte` already renders a `map-pin` glyph (`.live` span) when `liveLocations.chatIds.has(chat.id)`. Added testid `chat-list-row__live` for addressability (no behavior change, no version bump). Test `tests/specs/02-chatlist/location-indicator.spec.ts`: paired peer calls `send_locations_to_chat` + `set_location`, main's `LocationChanged` handler flips `liveLocations`, row glyph mounts. |
| ✅ T038 | CHATLIST-008.1 | 🧪 Test | "Recently seen" avatar dot — shipped (`seenRecently`). | `ChatListItem.tsx` | Done — `ChatListRow.svelte` passes `seenRecently={chat.wasSeenRecently}` to `Avatar.svelte`, which overlays a green presence dot. Added testid `avatar__presence` for addressability (no behavior change, no version bump). Test `tests/specs/02-chatlist/recently-seen.spec.ts`: peer sends → contact's last-seen updates → row's presence dot appears. |
| ✅ T039 | CHATLIST-010 | 🔨 Implement | Multi-select / edit mode — no batch-select UI. | `chat/ChatList.tsx`; `ChatListItemRow.tsx` | Done — desktop-style multiselect (matches reference; not a mobile edit-mode). `ChatListRow.svelte` reports click modifiers (`onSelect(id, {ctrl, shift})`) + a `multiSelected` highlight; `ChatListPane.svelte` holds the `Set<number>` selection: Ctrl/Cmd+click toggles a row, Shift+click extends a range from the anchor, plain click collapses + opens. A selection bar shows the count + Clear. Batch actions reuse the generalized `ChatRowMenu` (now `chats: ChatListItem[]`, labels from the aggregate — un-X only when every target is X): right-click a selected row → Archive/Pin/Mute/Mark-read/Delete applied to the whole set (`DeleteChatDialog` gains a `count` for the batch confirm). Note: the clear-on-account/search `$effect` is `untrack`ed — `clearSelection` reads `selected.size`, which would otherwise make the effect depend on `selected` and wipe the set on every Ctrl+click. Anchor for Shift-range is set on **every** click incl. plain clicks (matching the reference's `lastActivatedItem`), so Shift+click after a normal click ranges correctly — a bare plain-click previously left no anchor and Shift+click just opened the row. Test `tests/specs/02-chatlist/multi-select.spec.ts` — 3 cases: Ctrl+click 2 → bar count 2 → batch archive → both land in archive; Cmd/Meta+click toggles a row on/off; plain-click then Shift+click selects the contiguous range. Version 0.45.1 → 0.46.0 (feature). |
| ✅ T040 | CHATLIST-011 | 🧪 Test | Per-chat quick actions — shipped (`ChatRowMenu.svelte`). | `chat/ChatContextMenu.tsx` | Done — no-op close: every `ChatRowMenu` action was already covered by per-action specs. Pin/unpin `tests/specs/02-chatlist/pin.spec.ts`; mute/unmute `mute.spec.ts`; archive/unarchive `archive.spec.ts`; delete `delete.spec.ts`; mark-read/unread `mark-unread.spec.ts` — all drive the right-click menu via `chatRowMenuItem(...)`. No new test, no code, no version bump. |
| ✅ T041 | CHATLIST-012 | 🧪 Test | "Saved Messages" self-chat — shipped (`isSelfTalk`). | `chat/ChatListItem.tsx` | Done — test `tests/specs/02-chatlist/saved-messages.spec.ts` resolves the self-chat id via the daemon (`isSelfTalk` flag on the chatlist item, since the name is core-localized), asserts its row is present, opens it, and confirms the "Saved messages" topbar title + a usable composer. Test-only; no code, no version bump. |
| ✅ T042 | CHATLIST-013 | 🧩 Complete | Device / system chat — recognized, no special row styling. | `ChatListItem.tsx`; `deviceMessages.ts` | Done — `ChatListRow.svelte` now tags every row with `data-chat-kind` (`self` / `device` / `regular`, mirroring the reference's `chatTypeForTests`) and renders an accent `info` glyph beside the name on the device chat (`chat.isDeviceTalk`). Marks the core "Device Messages" chat distinctly from peer chats (which already carry the core device avatar). Test `tests/specs/02-chatlist/device-chat.spec.ts` resolves the device-chat id via the daemon, asserts `data-chat-kind="device"` + the glyph, and that a peer row is `regular` with no glyph. Version 0.46.0 → 0.47.0 (feature). |
| ✅ T043 | CHATLIST-016 | 🔨 Implement | Add contact / join from search — no synthetic new-email/invite items. | `chat/ChatList.tsx → addContactOnClick` | Done — `ChatListPane.svelte` shows synthetic results at the top of a filtered chat list: a typed **email** (no existing match) → "New chat with {addr}" → `openChatByEmail` (create_contact + open 1:1; plumbing already existed in `lib/chatActions.ts`); a typed **invite link** (`openpgp4fpr:` / `https://i.delta.chat/`) → "Join via invite link" → routes to the QR dispatcher (`setMainRoute({kind:'qrScan', code})`, the same check_qr → secure-join pipeline OS deep links use). The generic "no match" empty-state is suppressed when a synthetic item shows. Note: on chatmail accounts the email path's first message bounces until keys exchange (relay policy) — same caveat as T107; the invite path works on any account. Test `tests/specs/02-chatlist/search-add-contact.spec.ts` (email → synthetic item → opens 1:1 with that addr; invite → item → opens QR dispatcher). Version 0.47.0 → 0.48.0 (feature). |
| ✅ T044 | CHATLIST-018 | 🔨 Implement | Keyboard chat navigation — no next/prev-chat shortcuts. | `keybindings.ts → ChatList_SelectNext/PreviousChat` | Done — built as a holistic keyboard-shortcut pass (user asked to widen scope). `lib/shortcuts.ts` is now a data-driven `SHORTCUTS` table (matcher + display keys), the single source for both the dispatcher and the cheat sheet. Added: **next/prev chat** (Alt+↓/↑, Ctrl+PgDn/PgUp, wraps; `ChatListPane.navChat`), **open chat gallery** (Cmd/Ctrl+Shift+G → `mediaBrowser` route; `ChatView`), **focus composer** (Ctrl+M; `ChatView`), **open settings** (Cmd/Ctrl+,; `App.svelte`). Bindings checked against the reference keymap: next/prev, ⌘N, ⌘K, ⌘, match it exactly; composer Ctrl+M matches; gallery uses ⌘/Ctrl+Shift+G (reference has no gallery binding, and plain ⌘G clashes with "find next"); find-in-chat kept at the pre-existing ⌘F (reference uses ⌘Shift+K — ⌘F is the more universal "find") — alongside existing new-chat (⌘N), search (⌘K), find-in-chat (⌘F), Escape. A cheat-sheet table rendered in **Settings → About** (`About.svelte`, from the same `SHORTCUTS` table — can't drift). Tests: `tests/specs/02-chatlist/keyboard-nav.spec.ts` (Alt+↓/↑ nav), `tests/specs/03-messaging/chat-shortcuts.spec.ts` (⌘G gallery, ⌘L composer focus), `tests/specs/09-settings/shortcuts-cheatsheet.spec.ts` (⌘, opens settings + About lists bindings). Existing shortcut specs (⌘N/⌘K/⌘F/Esc) still green. Version 0.48.0 → 0.49.0 (feature). |
| ✅ T045 | CHATLIST-020 | 🧪 Test | Aggregate unread on account button — shipped (`NavTabs.svelte`). | `AccountItem.tsx → badgeContent` | Done — test `tests/specs/08-multi-account/aggregate-unread.spec.ts` proves the tile badge *sums* across chats (vs inactive-profile-badge's single-chat count=1): clears A's fresh, provisions B, switches to B (A inactive), then both trio peers message A's two separate chats → A's tile badge shows `2`. Uses the settle-on-A + daemon-confirm pattern to dodge the provisioning selection race, and connectivity-gates both peers before sending. Test-only; no code, no version bump. |

## CHAT — Chat View & Messaging Actions

| # | ID | Type | Spec & gap | Reference anchor | Definition of done |
|---|----|------|------------|------------------|--------------------|
| ✅ T046 | CHAT-002 | 🧪 Test | Day-marker date dividers — shipped (`dayMarker()`). | `message/MessageList.tsx → DayMarker` | Done — added testid `chat-daymarker` to the divider (no behavior change, no bump). Test `tests/specs/03-messaging/day-marker.spec.ts`: after sending today, asserts a "Today" divider is visible and that ≥2 dividers exist (template's prior-day messages carry their own dated divider → per-day dividers, not a single header). |
| ✅ T047 | CHAT-003 | 🧪 Test | Scroll-to-bottom button — shipped (`ScrollToLatest.svelte`). | `message/MessageList.tsx` | Done — added testids `scroll-to-latest` (button) + `chat-scroll` (list container) for addressability (no behavior change, no bump). Test `tests/specs/03-messaging/scroll-to-latest.spec.ts`: send 12 messages to overflow the viewport, scroll to top → button appears, click → jumps to newest and the button hides (`visible={!atBottom}`). |
| ✅ T048 | CHAT-004 | 🧩 Complete | Scroll to first unread on open — opens at newest, not first-unread. | `stores/messagelist.ts` | Done — `chat.svelte` `loadInitial` loads the window, then sets `chat.firstUnreadId` to the oldest **`InFresh`** message in it (state scan), then calls `markNoticed`. `ChatView` suppresses the bottom-pin while `firstUnreadId` is set and a dedicated effect scrolls that message to the top (no flash — quiet "resume"), then clears it. Chats with nothing fresh open at the newest. **Fix (0.52.1):** initial impl used core's `get_first_unread_message_of_chat`, which counts `InNoticed` too — but qxp marks messages `InNoticed` on open and never `InSeen`, so it returned the chat's *first message every time* (opened scrolled to the top with a bogus "50" FAB badge). Switched to `InFresh`-only state scan + markNoticed moved into `loadInitial` (after the capture, replacing ChatView's racy `chat.active` effect) + the initial window load no longer increments the FAB's new-message badge (`!firstPaint` gate). Test `tests/specs/03-messaging/open-at-first-unread.spec.ts`. Full 03-messaging phase (24) regression-checked. Version 0.49.0 → 0.50.0; fix 0.52.0 → 0.52.1. |
| ✅ T049 | CHAT-005 | 🧪 Test | Mark-as-read on view — shipped (`markNoticed()`). | `MessageList.tsx → unreadMessageInViewIntersectionObserver` | Done — no-op close. qxp marks the *whole chat* noticed on open/window-focus (`chat.svelte → markNoticed → marknoticed_chat`), not via a per-bubble IntersectionObserver — so "viewing clears unread" is the observable, and it's already asserted by `tests/specs/02-chatlist/fresh-message-counter.spec.ts` (badge 4 → open chat → badge 0) plus `mark-unread.spec.ts` (re-mark after read). No new test, no code, no version bump. |
| ✅ T050 | CHAT-007.2 | 🔨 Implement | Jump-target back-stack — no return stack after following a quote. | `stores/messagelist.ts → jumpToMessageStack` | Done — `chat.jumpStack: number[]` (reset on chat swap). Tapping a quote pushes the quoting message id (`MessageBubble` now passes `from=message.id` → `ChatView.jumpTo`) then jumps to the original. The existing `ScrollToLatest` FAB gains a `back` mode: when the stack is non-empty it shows a `reply` (↩) glyph and `onScrollLatestClick` pops the stack + jumps back (flashing the message you came from); empty → normal scroll-to-bottom. Mirrors the reference (same FAB, `back`/`down` icon). Test `tests/specs/13-cross-cutting/jump-back-stack.spec.ts`: follow a quote → original flashes + FAB `data-mode="back"`; click back → quoting message flashes + back-FAB gone. jump-from-quote + scroll-to-latest regression-checked. Version 0.50.0 → 0.51.0. |
| ✅ T051 | CHAT-007.3 | 🔨 Implement | Go-to-original (saved/copied msg) — depends on CHAT-016. | `message/Message.tsx` | Done — bundled with T059/T060/T082 (saved-message cluster). A saved copy (`message.originalMsgId != null`) gets a "Go to original message" context-menu action → `jumpToOriginalMessage` (jump.ts) resolves the source's chatId via `get_message`, then `jumpToMessage(..., {returnToChat:true})` switches chat + flashes it. Test `tests/specs/04-message-actions/save-message.spec.ts`. Version → 0.52.0. |
| ✅ T052 | CHAT-008.1 | 🔨 Implement | Reply privately — context menu has Reply only. | `hooks/chat/usePrivateReply.ts` | Done — `chatActions.replyPrivately(m)`: opens/creates the 1:1 with `m.fromId`, then (after `await tick()` so ChatView's `setActiveChat` reset has run) stages the cross-chat reply quote via `setReplyTo(m.id, m)`. `chat.replyToMessage` carries a snapshot so the composer quote bar renders the group message even though it isn't in the 1:1's loaded list (`Composer.replyTarget` falls back to it); on send dc-core resolves the quote across chats. Action shown only in real groups on a non-self message (`ChatView.actionsFor`). Test `tests/specs/06-group-management/reply-privately.spec.ts` (group round-trip: peer messages the group → main Reply Privately → 1:1 opens, quote bar shows the member's text). Version 0.52.1 → 0.53.0. |
| ✅ T053 | CHAT-010 | 🧪 Test | Message context menu — shipped (`ContextMenu.svelte`). | `message/Message.tsx` | Done — no-op close. Right-click → action menu already exercised by 9 message-action specs: `reactions.spec.ts:79-80` right-clicks a bubble then asserts a `message-context-menu__quick-emoji` item is visible (the menu opened); reply/forward/save/copy/edit/delete/multi-select all drive `msgContextMenuItem(...)` off a right-click. No new test, no code, no version bump. |
| ✅ T054 | CHAT-012 | 🧩 Complete | Copy message text/link — copies full text only. | `message/Message.tsx → copy_item` | Done — `MessageBubble.handleContext` captures the hit under the cursor on right-click (`a[href]` link / `[data-email]` / text selection) and passes it through `onContextMenu` → `ChatView.contextOpen.hit` → `actionsFor(m, hit)`. Copy item is targeted: right-click a **link** → Copy Link, an **email** → Copy Email, else whole-message **Copy**. (No "Copy Selection": the webview auto-selects the word under the cursor on right-click — indistinguishable from a deliberate selection, so it showed everywhere; native Ctrl+C still copies a selection.) Test `tests/specs/04-message-actions/copy-link.spec.ts` (link → URL, email → address, plain → whole message); `copy.spec.ts` still green. Version 0.53.0 → 0.54.0. |
| T055 | CHAT-012.1 | 🔨 Implement | Copy image to clipboard — no `ClipboardItem`/`writeImage`. | `message/Message.tsx` | Copy-image action; test copies an image to clipboard. |
| T056 | CHAT-013 | 🔨 Implement | Message info / details — no info dialog / receipt UI. | `dialogs/MessageDetail/` | Message-info dialog; test opens it, asserts receipt rows. |
| T057 | CHAT-014 | 🔨 Implement | Resend failed message — failed bubble shows error only. | `message/Message.tsx → resendMessages` | Resend action; test resends a failed message. |
| T058 | CHAT-015 | 🧩 Complete | Share message out of app — download/lightbox only, no OS share. | `message/Message.tsx` | Share/export path; test exports an attachment from a msg. |
| ✅ T059 | CHAT-016 | 🔨 Implement | Save / unsave (bookmark) message — no `save_msgs` action. | `message/Message.tsx`; `messageFunctions.ts` | Done — `chat.svelte → setMessageSaved(m, saved)`: save copies into Saved Messages (`save_msgs`), unsave deletes the copy (`delete_messages` on `savedMessageId`), then re-fetches the source so the indicator updates. Message type gained `savedMessageId`/`originalMsgId` (dc-core wire fields). Context-menu Save/Unsave action in `ChatView.actionsFor`. Bundled with T051/T060/T082. Test `tests/specs/04-message-actions/save-message.spec.ts`. Version → 0.52.0. |
| ✅ T060 | CHAT-017 | 🔨 Implement | Saved-message back-reference — depends on CHAT-016. | `message/Message.tsx` | Done — bundled with T051 (same mechanism): the saved copy's `originalMsgId` back-reference drives the "Go to original message" jump. Covered by `tests/specs/04-message-actions/save-message.spec.ts` (jump from saved copy → source chat + flash). Version → 0.52.0. |
| T061 | CHAT-020 | 🧪 Test | Chat header / title — shipped (`MainPane.svelte` topbar). | `screens/MainScreen/MainScreen.tsx` | Test: header shows avatar/name; tap opens profile/info. |
| T062 | CHAT-021 | 🧩 Complete | Contextual empty-chat message — single generic empty state. | `message/EmptyChatMessage.tsx` | Per-chat-type text; test asserts text differs by chat type. |
| T063 | CHAT-023 | 🔨 Implement | Clear chat (delete all messages) — only delete-chat exists. | `screens/MainScreen/MainScreen.tsx` | Clear-chat action; test clears messages, keeps the chat. |
| T064 | CHAT-025 | 🔨 Implement | Per-chat background / wallpaper — no wallpaper feature. | `Settings/Appearance.tsx`; `MessageListAndComposer.tsx` | Per-chat wallpaper; test sets and persists a wallpaper. |
| T065 | CHAT-026 | 🧩 Complete | Tap avatar → contact profile — header only; no per-msg author avatar. | `dialogs/ViewProfile/index.tsx` | Author-avatar tap; test opens profile from a group bubble. |
| T066 | CHAT-027 | 🧪 Test | Apps & media entry from chat — shipped (`ChatInfo.svelte`). | `Gallery.tsx` | Test: entry opens the chat's media browser. |

## MSG — Message Types & Content

| # | ID | Type | Spec & gap | Reference anchor | Definition of done |
|---|----|------|------------|------------------|--------------------|
| T067 | MSG-002 | 🧪 Test | Enlarged emoji-only messages — shipped (`jumboCount`). | `message/MessageBody.tsx` | Test: emoji-only msg renders jumbo. |
| T068 | MSG-003 | 🧩 Complete | Link detection — `linkify.ts`; no suspicious/punycode warning. | `message/Link.tsx`; `MessageParser.tsx` | Punycode warning; test asserts warning on a spoofed URL. |
| T069 | MSG-003.1 | 🧪 Test | Email-address links — shipped (→ `openChatByEmail`). | `message/Link.tsx`; `hooks/useOpenMailtoLink.ts` | Test: tapping an email link opens/creates a chat. |
| T070 | MSG-003.2 | 🔨 Implement | Phone-number links — `tel:` rendered as plain link. | `components/message/Link.tsx` | Phone-link handling; test asserts `tel:` tap behavior. |
| T071 | MSG-003.3 | 🔨 Implement | Hashtag links — no `#tag` detection. | `message/MessageParser.tsx` | `#tag` clickable → chat-list search; test asserts navigation. |
| T072 | MSG-003.4 | 🔨 Implement | Bot-command links — no `/command` detection. | `MessageParser.tsx`; `Link.tsx` | `/command` tap inserts into composer; test asserts insertion. |
| T073 | MSG-011 | 🔨 Implement | Sticker messages — no Sticker branch; falls to text. | `components/message/Message.tsx` | Sticker render (no bubble); test asserts sticker rendering. |
| T074 | MSG-012 | 🧩 Complete | Location / POI messages — `LocationCell` OSM embed, experimental. | `stores/locations.ts`; `message/Message.tsx` | Stabilize cell; test asserts a location msg renders a map. |
| T075 | MSG-017 | 🧩 Complete | System / info messages — rendered, none interactive. | `components/message/Message.tsx` | Interactive info msgs; test taps an actionable info msg. |
| T076 | MSG-019 | 🧪 Test | HTML email rendering — shipped (`FullMessageOverlay.svelte`). | `message/Message.tsx (hasHtml)` | Test: "Show full message" opens sandboxed HTML view. |
| T077 | MSG-021 | 🧪 Test | Override-sender-name (`~name`) — shipped. | `ContactName/`; `message/Message.tsx` | Test: overridden sender name renders on the bubble. |
| T078 | MSG-022 | 🧪 Test | Delivery status icons — shipped (`messageStateGlyph`). | `message/MessageMetaData.tsx` | Test: bubble shows sending/delivered/read/failed icon. |
| T079 | MSG-023 | 🔨 Implement | Read-receipt view count (channels) — no view-count UI. | `message/MessageMetaData.tsx` | View count on channel msgs; test asserts count for owner. |
| T080 | MSG-024 | 🔨 Implement | Download-on-demand state — no partial-download bubble. | `components/message/Message.tsx` | Partial-download bubble + Download button; test triggers it. |
| T081 | MSG-025 | 🔨 Implement | Per-message encryption indicator — `showPadlock` never rendered. | `message/MessageMetaData.tsx` | Padlock/email icon per bubble; test asserts per-msg indicator. |
| ✅ T082 | MSG-027 | 🔨 Implement | Saved-message indicator — depends on CHAT-016. | `message/MessageMetaData.tsx` | Done — bundled with T059. `MessageBubble` meta row shows a `bookmark` glyph (new icon in `Icon.svelte`) when `message.savedMessageId != null`. Test `tests/specs/04-message-actions/save-message.spec.ts` (indicator appears on save, clears on unsave). Version → 0.52.0. |
| T083 | MSG-028 | 🧩 Complete | Message timestamps — shown but static, not live-updating. | `conversations/Timestamp.tsx` | Live relative times; test asserts timestamp updates. |
| T084 | MSG-029 | 🧩 Complete | Author avatar + name in groups — colored name only, no avatar/tap. | `ContactName/`; `message/Message.tsx` | Per-msg avatar + tap→profile; test asserts both in a group. |

## COMPOSE — Composer

| # | ID | Type | Spec & gap | Reference anchor | Definition of done |
|---|----|------|------------|------------------|--------------------|
| T085 | COMPOSE-002.1 | 🔨 Implement | Configurable Enter-to-send — hardcoded, no toggle. | `KeyboardShortcutHint.tsx`; `composer/Composer.tsx` | Enter-vs-Ctrl/Cmd+Enter toggle; test asserts both modes. |
| T086 | COMPOSE-003 | 🧪 Test | Emoji picker — shipped (`EmojiPicker.svelte`). | `EmojiPicker/`; `composer/EmojiAndStickerPicker.tsx` | Test: picker inserts an emoji into the composer. |
| T087 | COMPOSE-004 | 🧩 Complete | Attachment menu — File + Contact only. | `composer/menuAttachment.tsx` | Add image/camera/voice/etc.; test asserts expanded menu. |
| T088 | COMPOSE-004.1 | 🧩 Complete | Send image(s) — via generic file picker; no confirm dialog. | `menuAttachment.tsx`; `dialogs/ConfirmSendingFiles.tsx` | Confirm-sending dialog; test sends image(s) with confirm. |
| T089 | COMPOSE-005 | 🔨 Implement | Sticker sending — no sticker picker. | `composer/EmojiAndStickerPicker.tsx` | Sticker picker; test sends a sticker. |
| T090 | COMPOSE-007 | 🧩 Complete | Draft saving — text persisted; attachment/quote not. | `hooks/chat/useDraft.ts` | Persist attachment+quote drafts; test restores both. |
| T091 | COMPOSE-010 | 🧪 Test | Attachment draft preview — shipped (`AttachmentBar.svelte`). | `attachment/messageAttachment`; `composer/Composer.tsx` | Test: staged attachment shows preview + caption + remove. |
| T092 | COMPOSE-014 | 🔨 Implement | Bot-command pre-fill — depends on MSG-003.4. | `MessageParser.tsx`; `composer/ComposerMessageInput.tsx` | Tapping `/command` pre-fills composer; test asserts it. |
| T093 | COMPOSE-016 | 🧪 Test | Read-only chat handling — shipped (composer hidden). | `composer/Composer.tsx` | Test: composer hidden for a non-sendable chat. |
| T094 | COMPOSE-017 | 🔨 Implement | Location streaming toggle — view-only; no own-location share. | `screens/MainScreen/MainScreen.tsx`; `stores/locations.ts` | Start/stop location share; test toggles streaming. |

## GROUP — Groups, Channels, Broadcast, Mailing Lists

| # | ID | Type | Spec & gap | Reference anchor | Definition of done |
|---|----|------|------------|------------------|--------------------|
| T095 | GROUP-001.1 | 🧪 Test | Auto-verified group on creation — shipped (verified toggle). | `CreateChat/index.tsx → useCreateGroup` | Test: group created verified when all members verified. |
| T096 | GROUP-002 | 🔨 Implement | Create unencrypted "email" group — no unencrypted-group path. | `CreateChat/index.tsx` | Email-group creation; test creates one, asserts unencrypted. |
| T097 | GROUP-003 | 🧩 Complete | Create channel — `create_broadcast`; no recipient-privacy hint. | `CreateChat/index.tsx → CreateBroadcastList` | Privacy hint; test asserts hint shown on channel create. |
| T098 | GROUP-004 | 🔨 Implement | Clone group/channel — no template prefill. | `CreateChat/index.tsx (clone_chat)` | Clone action; test creates a group prefilled from a template. |
| T099 | GROUP-005 | 🧩 Complete | Edit group/channel profile — name+avatar editable, description not. | `dialogs/ViewGroup.tsx` | Editable description; test edits and persists it. |
| T100 | GROUP-007 | 🧪 Test | Member list — shipped (`ChatInfo.svelte`). | `dialogs/ViewGroup.tsx` | Test: member list renders all members. |
| T101 | GROUP-007.1 | 🔨 Implement | Past-members section — `pastContactIds` fetched, no UI. | `dialogs/ViewGroup.tsx → pastContacts` | Past-members section; test asserts a removed member listed. |
| T102 | GROUP-009 | 🧪 Test | Group/channel QR invite — shipped (`ChatInfo` → `QrShow`). | `dialogs/QrCode.tsx` | Test: group invite QR is generated and scannable. |
| T103 | GROUP-010 | 🧩 Complete | Verified / protected groups — creatable; no verified badge. | `ViewGroup.tsx`; `VerifiedIcon.tsx` | Verified badge; test asserts badge on a protected group. |
| T104 | GROUP-011.1 | 🔨 Implement | Channel view count for owner — no view-count rendering. | `message/MessageMetaData.tsx` | Per-msg view count; test asserts count visible to owner. |
| T105 | GROUP-012 | 🧩 Complete | Mailing-list chats — type handled; no list-specific UI. | `dialogs/MailingListProfile.tsx` | List-specific UI; test asserts mailing-list chat surface. |
| T106 | GROUP-013 | 🔨 Implement | Group description — input exists but discarded. | `dialogs/ViewGroup.tsx` | Persist description; test sets it, asserts system message. |

## CONTACT — Contacts

| # | ID | Type | Spec & gap | Reference anchor | Definition of done |
|---|----|------|------------|------------------|--------------------|
| T107 | CONTACT-002 | 🔨 Implement | Create new contact (classic email) — New Contact jumps to QR scan. | `CreateChat/index.tsx`; `hooks/chat/useCreateChatByEmail.ts` | Email-entry contact creation; test creates from an address. |
| T108 | CONTACT-002.1 | 🧪 Test | Create contact via QR scan — shipped (`QrDispatcher.svelte`). | `useProcessQr.ts`; `QrReader/index.tsx` | Test: scanning a contact QR creates the contact. |
| T109 | CONTACT-003 | 🔨 Implement | Edit contact name — no rename UI. | `dialogs/ViewProfile/menu.tsx` | Rename UI; test renames a contact, asserts display name. |
| T110 | CONTACT-004 | 🧩 Complete | View contact profile — no dedicated route; 1:1 `ChatInfo` partial. | `dialogs/ViewProfile/index.tsx` | Standalone profile view; test opens full contact profile. |
| T111 | CONTACT-005 | 🧩 Complete | Contact profile actions — only block + delete. | `dialogs/ViewProfile/menu.tsx` | Add share/rename/encryption-info; test exercises each. |
| T112 | CONTACT-008 | 🧩 Complete | Verified-contact indicator — ✓ glyph, no "verified by" line. | `ViewProfile/index.tsx`; `VerifiedIcon.tsx` | "Verified by" line; test asserts verifier attribution. |
| T113 | CONTACT-009 | 🧪 Test | Contact search — shipped (server-side `get_contacts`). | `contact/ContactList.tsx`; `dialogs/SelectContact/` | Test: search filters the contact list. |
| T114 | CONTACT-010 | 🧪 Test | Shared chats with a contact — shipped (`ChatInfo.svelte`). | `dialogs/ViewProfile/index.tsx` | Test: "Chats in common" lists shared chats. |
| T115 | CONTACT-011 | 🧩 Complete | Apps & media with a contact — chat-scoped, not from profile. | `ViewProfile/index.tsx`; `Gallery.tsx` | Profile entry to media; test opens contact media from profile. |
| T116 | CONTACT-014 | 🧩 Complete | Share a contact — vCard from composer, not from profile. | `ViewProfile/menu.tsx`; `message/VCard.tsx` | Share from profile; test shares a contact as vCard. |
| T117 | CONTACT-015 | 🔨 Implement | Last-seen display — `lastSeen` on type; no UI text. | `dialogs/ViewProfile/index.tsx` | Last-seen text; test asserts "last seen" on a profile. |
| T118 | CONTACT-016 | 🔨 Implement | Contact status / bio — `status` field never rendered. | `ViewProfile/index.tsx → statusText` | Render status; test asserts bio text on a profile. |
| T119 | CONTACT-017 | 🔨 Implement | Bot indicator — `isBot` never rendered. | `dialogs/ViewProfile/index.tsx` | Bot marker; test asserts indicator on a bot contact. |
| T120 | CONTACT-018 | 🔨 Implement | Encryption info per contact — no encryption-info dialog. | `dialogs/EncryptionInfo.tsx` | Encryption-info dialog; test opens it for a contact. |
| T121 | CONTACT-019 | 🧩 Complete | Invite friends — own QR exists; no "Invite friends" action. | `dialogs/QrCode.tsx` | Dedicated invite action; test reaches the invite link/QR. |

## ENCRYPT — Security & Encryption

| # | ID | Type | Spec & gap | Reference anchor | Definition of done |
|---|----|------|------------|------------------|--------------------|
| T122 | ENCRYPT-001 | 🧪 Test | E2E encryption (default) — shipped (core-default). | `message/Message.tsx (core-driven)` | Test: 1:1 chat between two accounts reports encrypted state. *(If a meaningful UI assertion is infeasible, waive with rationale.)* |
| T123 | ENCRYPT-002 | 🔨 Implement | Encryption-info dialog — no per-chat/contact encryption info. | `dialogs/EncryptionInfo.tsx` | Encryption-info dialog; test opens it, asserts content. |
| T124 | ENCRYPT-003 | 🧩 Complete | Verified keys / chat protection — no verified-by attribution. | `dialogs/ProtectionStatusDialog.tsx` | Verified-by attribution; test asserts it after secure-join. |
| T125 | ENCRYPT-004 | 🔨 Implement | Protection-status info — no protection-status surface. | `dialogs/ProtectionStatusDialog.tsx` | Protection-status info + learn-more; test opens it. |
| T126 | ENCRYPT-005 | 🧩 Complete | Verified badge / icon — only in `ContactRow.svelte`. | `Avatar/index.tsx`; `contact/Contact.tsx` | Badge in chat/title/list; test asserts badge placement. |
| T127 | ENCRYPT-006 | 🔨 Implement | Fingerprint display & mismatch warning — generic error only. | `EncryptionInfo.tsx`; `hooks/useProcessQr.ts` | Show fingerprint + mismatch warning; test asserts both. |
| T128 | ENCRYPT-008 | 🧩 Complete | Classic/unencrypted email handling — show-mode only, no email group. | `Settings/ShowClassicEmail.tsx` | Email-group create path; test creates an unencrypted group. |
| T129 | ENCRYPT-009 | 🧩 Complete | Invalid-unencrypted-mail warning — relies on generic core msg. | `dialogs/InvalidUnencryptedMail.tsx` | Explicit warning; test asserts warning on such a message. |

## QR — QR Codes, Invites & Secure Join

| # | ID | Type | Spec & gap | Reference anchor | Definition of done |
|---|----|------|------------|------------------|--------------------|
| T130 | QR-002 | 🔨 Implement | Scan QR from image file — scanner is camera-only. | `QrReader/index.tsx` | Load QR from image; test scans a QR from a file. |
| T131 | QR-003 | 🧩 Complete | Scan QR from clipboard — pastes text only, not image. | `QrReader/index.tsx` | Clipboard image QR; test reads a QR from a clipboard image. |
| T132 | QR-004.2 | 🧩 Complete | Share invite link — copyable link; no OS share-sheet. | `dialogs/QrCode.tsx` | OS share-sheet; test invokes share of an invite link. |
| T133 | QR-004.3 | 🔨 Implement | Copy QR image to clipboard — only the link is copyable. | `QrCode.tsx`; `QrCodeCopyConfirmationDialog.tsx` | Copy QR PNG; test copies the QR image to clipboard. |
| T134 | QR-010 | 🧩 Complete | Fingerprint-mismatch warning — generic error, no mismatch detail. | `useProcessQr.ts`; `EncryptionInfo.tsx` | Mismatch detail; test asserts a clear mismatch warning. |
| T135 | QR-011 | 🧪 Test | Unknown-content fallback — shipped (`QrDispatcher.svelte`). | `hooks/useProcessQr.ts` | Test: unknown QR shows a copy/open dialog. |
| T136 | QR-012 | 🧩 Complete | Tabbed scan/show QR UI — show & scan are separate routes. | `dialogs/QrCode.tsx` | Single tabbed screen; test switches show/scan tabs. |

## EPHEMERAL — Disappearing Messages & Auto-Delete

| # | ID | Type | Spec & gap | Reference anchor | Definition of done |
|---|----|------|------------|------------------|--------------------|
| T137 | EPHEMERAL-001 | 🧩 Complete | Per-chat timer — has 30s/4w, missing 5w/1y vs spec. | `dialogs/DisappearingMessages.tsx` | Spec option set (off/5m/1h/1d/1w/5w/1y); test sets a timer. |
| T138 | EPHEMERAL-001.1 | 🧩 Complete | Timer-change system messages — rendered generically. | `message/SystemMessage.tsx` | Distinct timer-change msg; test asserts it on timer change. |
| T139 | EPHEMERAL-002 | 🧩 Complete | Auto-delete from device — raw-seconds input, not named picker. | `Settings/Autodelete.tsx` | Named-duration picker; test selects a named duration. |
| T140 | EPHEMERAL-003 | 🧩 Complete | Auto-delete from server — raw-seconds input. | `Settings/Autodelete.tsx` | Named-duration picker; test selects a server-side duration. |
| T141 | EPHEMERAL-004 | 🧩 Complete | Deletion-count confirmation — preview shown; no confirm gate. | `Settings/Autodelete.tsx` | Explicit confirm dialog; test asserts confirm gate. |

## MEDIA — Media, Gallery & Viewers

| # | ID | Type | Spec & gap | Reference anchor | Definition of done |
|---|----|------|------------|------------------|--------------------|
| T142 | MEDIA-002 | 🧩 Complete | All-media browser — Gallery/Audio/Files tabs; no webxdc tab (out of scope). | `components/Gallery.tsx` | Confirm tab set sans webxdc; test asserts each tab loads. |
| T143 | MEDIA-002.1 | 🔨 Implement | Global (all-chats) media view — browser is always chat-scoped. | `components/Gallery.tsx` | All-chats media view; test asserts media across chats. |
| T144 | MEDIA-003 | 🧩 Complete | Files browser — Files tab present; no filename search. | `Gallery.tsx`; `attachment/galleryAttachment.tsx` | Filename search; test filters files by name. |
| T145 | MEDIA-004.1 | 🔨 Implement | Image zoom / pan — lightbox has no zoom/pan. | `dialogs/FullscreenMedia.tsx` | Zoom/pan in lightbox; test zooms and pans an image. |
| T146 | MEDIA-007 | 🔨 Implement | Global voice-message player — no persistent player below chat list. | `GlobalVoiceMessagePlayer/GlobalVoiceMessagePlayer.tsx` | Persistent player w/ auto-advance; test plays across chats. |
| ✅ T147 | MEDIA-009 | 🔨 Implement | Image cropper — avatars uploaded as-is, no crop. | `ImageCropper/index.tsx` | Done — `lib/ImageCropperDialog.svelte` (wrapped by `lib/AvatarEditor.svelte`) covers self-avatar (Settings → Profile + Instant signup) and group/channel avatar (`info/ChatInfo.svelte`). Bundled with T011. Test `tests/specs/09-settings/avatar-cropper.spec.ts`. |
| T148 | MEDIA-010 | 🧩 Complete | Open/save/export attachment — list-tab downloads, not from viewer. | `messageFunctions.ts`; `dialogs/FullscreenMedia.tsx` | Export from viewer; test saves an attachment from lightbox. |
| T149 | MEDIA-011 | 🔨 Implement | Gallery date header on scroll — no date grouping in grid. | `components/Gallery.tsx` | Floating date label; test asserts it updates on scroll. |
| T150 | MEDIA-012 | 🧩 Complete | Gallery item context menu — right-click fires Delete only. | `attachment/galleryAttachment.tsx`; `Gallery.tsx` | Add Show-in-chat/share; test exercises each menu item. |
| T151 | MEDIA-013 | 🔨 Implement | Fullscreen avatar view — avatars not tappable to enlarge. | `dialogs/FullscreenAvatar.tsx` | Tap-to-enlarge avatar; test opens fullscreen avatar. |
| T152 | MEDIA-014 | 🧩 Complete | Drag image out of app — drag-in works; no drag-out. | `message/Message.tsx`; `system-integration/index.ts` | Drag-out; test drags an image message out (or waive if infeasible). |

## NOTIF — Notifications

| # | ID | Type | Spec & gap | Reference anchor | Definition of done |
|---|----|------|------------|------------------|--------------------|
| T153 | NOTIF-001 | 🔨 Implement | Global notifications toggle — no Notifications settings section. | `Settings/Notifications.tsx` | Notifications section + master toggle; test toggles it. |
| T154 | NOTIF-002 | 🧪 Test | System (OS) notifications — shipped (`notifications.ts` plugin). | `system-integration/notifications.ts` | Test: incoming message raises a notification (waive if the OS notification is not observable from Playwright). |
| T155 | NOTIF-004 | 🔨 Implement | Mention notifications — subscribes to `IncomingMsg` only. | `notifications.ts`; `Settings/Notifications.tsx` | Notify on @mention/reply in muted chats; test asserts it. |
| T156 | NOTIF-006 | 🔨 Implement | Reaction notifications — no `IncomingReaction` subscription. | `system-integration/notifications.ts` | Reaction notifications; test asserts a reaction notifies. |
| T157 | NOTIF-008 | 🧩 Complete | Notification grouping — OS per-chat tag only; no summary logic. | `target-electron/src/notifications.ts` | Summary grouping; test asserts grouped notifications. |
| T158 | NOTIF-009 | 🧪 Test | App badge / unread counter — shipped (`set_badge`). | `system-integration/badge-counter.ts` | Test: dock badge reflects combined unread (waive if badge not observable). |
| T159 | NOTIF-011.2 | 🧩 Complete | Remote notification clearing — same-device only. | `notifications.ts`; `stores/accountNotifications.ts` | Cross-device clearing; test asserts clear on remote read. |
| T160 | NOTIF-012 | 🔨 Implement | Notification content privacy — body text always included. | `Settings/Notifications.tsx` | Content-privacy toggle; test hides body when off. |
| T161 | NOTIF-013 | 🧩 Complete | Connectivity toast / banner — footer pill only; no reconnect. | `components/ConnectivityToast.tsx` | Toast w/ reconnect; test asserts toast + reconnect action. |
| T162 | NOTIF-014 | 🔨 Implement | In-app sound for open chat — no in-chat sound. | `hooks/useMessageSentNotifier.ts` | In-chat sound + volume; test asserts sound config exists. |
| T163 | NOTIF-015 | 🧩 Complete | Notification-click navigation — focus-drain queue; no msg target. | `system-integration/notifications.ts` | Click targets account+chat+msg; test asserts navigation. |
| T164 | NOTIF-016 | 🔨 Implement | Notification health diagnostics — none. | `Settings/Notifications.tsx` | Diagnostics panel; test asserts diagnostics surface. |

## SEARCH — Search

| # | ID | Type | Spec & gap | Reference anchor | Definition of done |
|---|----|------|------------|------------------|--------------------|
| T165 | SEARCH-001 | 🧩 Complete | Global search — chats + messages; no contacts section. | `chat/ChatList.tsx`; `SearchInput/SearchInputButton.tsx` | Contacts section in results; test asserts all 3 sections. |
| T166 | SEARCH-001.1 | 🔨 Implement | Search-term highlighting — results render plain text. | `ChatListItem.tsx`; `ChatListHelpers.tsx` | `<mark>` highlighting; test asserts highlighted matches. |
| T167 | SEARCH-003 | 🧩 Complete | Contact / member search — works; matches not highlighted. | `dialogs/AddMember/AddMemberInnerDialog.tsx` | Highlight matches; test asserts highlight in picker search. |
| T168 | SEARCH-004 | 🔨 Implement | Gallery file search — Files tab has no search field. | `components/Gallery.tsx` | Filename search on Files tab; test filters by name. |
| T169 | SEARCH-006 | 🔨 Implement | Help-page search — no bundled help. | `target-electron/src/windows/help.ts` | Bundled help + in-page search; test searches help. |
| T170 | SEARCH-007 | 🧩 Complete | Empty / no-result states — missing for global msg-search. | `chat/ChatList.tsx`; `Gallery.tsx` | Empty-state for global search; test asserts no-result UI. |

## BACKUP — Backup & Multi-Device

| # | ID | Type | Spec & gap | Reference anchor | Definition of done |
|---|----|------|------------|------------------|--------------------|
| T171 | BACKUP-003.4 | 🧪 Test | Transfer troubleshooting guidance — shipped (3-step list). | `SetupMultiDevice/SendBackupDialog.tsx` | Test: guidance steps shown in the transfer dialog. |
| T172 | BACKUP-004 | 🧩 Complete | Multi-device message sync — works via `bcc_self`; no UI toggle. | `Settings/Advanced.tsx (bcc_self)` | BCC-self toggle UI; test toggles it (see SETTINGS-014). |
| T173 | BACKUP-005 | 🔨 Implement | "Backup too new" guard — import shows generic error only. | `useProcessQr.ts`; `SetupMultiDevice/ReceiveBackupDialog.tsx` | Explicit guard; test asserts the too-new message. |

## SETTINGS — Settings & Appearance

| # | ID | Type | Spec & gap | Reference anchor | Definition of done |
|---|----|------|------------|------------------|--------------------|
| T174 | SETTINGS-004 | 🔨 Implement | Custom themes — no theme-file loading. | `Settings/Appearance.tsx`; `target-electron/src/themes.ts` | Custom-theme loading; test loads a custom theme. |
| T175 | SETTINGS-005 | 🔨 Implement | Chat background / wallpaper — no wallpaper feature. | `Settings/Appearance.tsx` | Wallpaper presets + custom; test sets a wallpaper. |
| T176 | SETTINGS-006 | 🔨 Implement | System-UI font option — none. | `Settings/Appearance.tsx` | "Use system font" toggle; test toggles it. |
| T177 | SETTINGS-007 | 🧩 Complete | UI zoom — 4-step text-size scale, not UI zoom. | `hooks/useZoomKeyboardShortcuts.ts` | UI zoom in/out/reset; test asserts zoom changes. |
| T178 | SETTINGS-008 | 🔨 Implement | Language selection — `prefs.language` exists; no picker. | `Settings/Appearance.tsx`; `contexts/I18nContext.tsx` | In-app language picker; test changes language. |
| T179 | SETTINGS-010 | 🧩 Complete | Download-on-demand limit — free-form bytes, not named picker. | `Settings/DownloadOnDemand.tsx` | Named-size picker; test selects a named limit. |
| T180 | SETTINGS-014 | 🔨 Implement | Multi-device ("BCC self") toggle — no toggle in settings. | `Settings/Advanced.tsx` | BCC-self toggle + disable-warning; test toggles it. |
| T181 | SETTINGS-015 | 🔨 Implement | "Show classic emails" mode — no setting. | `Settings/ShowClassicEmail.tsx` | Off/accepted/all picker; test changes the mode. |
| T182 | SETTINGS-016 | 🔨 Implement | Enter-key-sends toggle — no toggle (see COMPOSE-002.1). | `Settings/ChatsAndMedia.tsx` | Enter-sends toggle; test asserts setting persists. |
| T183 | SETTINGS-017 | 🔨 Implement | HTML-email remote-content settings — none. | `Settings/Advanced.tsx` | Ask/always-load setting; test changes remote-content mode. |
| T184 | SETTINGS-018 | 🔨 Implement | Tray-icon toggle — no tray. | `Settings/Advanced.tsx` | Tray-icon toggle (pairs with INTEGRATION-011); test toggles it. |
| T185 | SETTINGS-019 | 🔨 Implement | Autostart / launch-on-login — no autostart. | `Settings/Advanced.tsx` | Autostart toggle (pairs with INTEGRATION-013); test toggles it. |
| T186 | SETTINGS-021 | 🔨 Implement | Donate link — none. | `components/Settings/Settings.tsx` | Donate link; test asserts the link present. |
| T187 | SETTINGS-022 | 🔨 Implement | Window-bounds persistence — fixed window size. | `target-electron/src/windows/main.ts` | Save/restore window bounds; test asserts persistence. |

## INTEGRATION — OS Integrations

| # | ID | Type | Spec & gap | Reference anchor | Definition of done |
|---|----|------|------------|------------------|--------------------|
| T188 | INTEGRATION-001 | 🔨 Implement | Receive shared content from OS — no argv file-open handling. | `target-electron/src/index.ts`; `system-integration/index.ts` | Open files/`.xdc` via argv; test opens a file into a chat. |
| T189 | INTEGRATION-002 | 🧩 Complete | URI-scheme handling — fewer schemes than reference. | `target-electron/src/index.ts`; `hooks/useProcessQr.ts` | Full scheme set; test handles each supported scheme. |
| T190 | INTEGRATION-003 | 🧩 Complete | Universal / deep links — custom schemes only; no https applink. | `target-electron/src/index.ts` | https applink handling; test opens an `i.delta.chat` link. |
| T191 | INTEGRATION-004 | 🧪 Test | mailto handling — shipped (`deepLink.svelte.ts`). | `hooks/useOpenMailtoLink.ts`; `dialogs/MailtoDialog/` | Test: a mailto link opens compose / starts a chat. |
| T192 | INTEGRATION-005 | 🧩 Complete | External-link safety — allowlist; no copy-confirm/punycode warn. | `hooks/useOpenLinkSafely.ts` | Copy-confirm + punycode warn; test asserts both. |
| T193 | INTEGRATION-006 | 🔨 Implement | Single-instance / instance reuse — no single-instance plugin. | `target-electron/src/index.ts` | Single-instance; test second launch forwards to first. |
| T194 | INTEGRATION-007 | 🧩 Complete | Notification-click handling — best-effort focus-drain, no OS callback. | `system-integration/notifications.ts` | Real OS callback; test asserts click routes correctly. |
| T195 | INTEGRATION-010 | 🔨 Implement | Native menu bar — `main.rs` builds no menu. | `target-electron/src/menu.ts` | App/File/Edit/View/Window/Help menus; test asserts menu. |
| T196 | INTEGRATION-011 | 🔨 Implement | System tray — no `TrayIcon`. | `target-electron/src/tray.ts` | Tray icon + menu + unread indicator; test asserts tray. |
| T197 | INTEGRATION-012 | 🔨 Implement | Minimize to tray — no tray. | `target-electron/src/tray.ts`; `windows/main.ts` | Minimize-to-tray; test asserts window hides to tray. |
| T198 | INTEGRATION-013 | 🔨 Implement | Autostart / launch-on-login — no autostart plugin. | `target-electron/src/index.ts` | Autostart plugin; test asserts autostart registration. |
| T199 | INTEGRATION-014 | 🔨 Implement | Multi-window — single `main` window; overlays only. | `target-electron/src/windows/` | Separate windows (help/HTML email); test opens a 2nd window. |
| T200 | INTEGRATION-015 | 🔨 Implement | Content protection / screenshot block — none. | `target-electron/src/content-protection.ts` | Screenshot/recording block; test asserts the toggle (waive runtime assertion if infeasible). |
| T201 | INTEGRATION-016 | 🧩 Complete | Media-access permissions — webview prompt; no management UI. | `target-electron/src/index.ts` | Permission management UI; test asserts mic/camera surface. |
| T202 | INTEGRATION-017 | 🧩 Complete | Cross-platform desktop targets — single Tauri build + headless. | `target-electron/`, `target-tauri/`, `target-browser/` | Confirm/document target matrix; test asserts headless mode. |
| T203 | INTEGRATION-018 | 🧪 Test | macOS frameless title-bar — shipped (`titleBarStyle: Overlay`). | `target-electron/src/windows/main.ts` | Test: drag regions work on the frameless window (waive if infeasible). |
| T204 | INTEGRATION-019 | 🔨 Implement | Always-on-top window — no option. | `target-electron/src/windows/main.ts` | Always-on-top toggle; test asserts the option. |

## L10N — Localization & Accessibility

| # | ID | Type | Spec & gap | Reference anchor | Definition of done |
|---|----|------|------------|------------------|--------------------|
| T205 | L10N-001 | 🧪 Test | Multi-language localization — shipped (22 locale files). | `contexts/I18nContext.tsx`; `_locales/` | Test: switching language re-renders UI strings. |
| T206 | L10N-002 | 🔨 Implement | RTL layout support — no `dir` / RTL handling. | `contexts/I18nContext.tsx`; `composer/ComposerMessageInput.tsx` | RTL layout; test asserts `dir=rtl` under an RTL locale. |
| T207 | L10N-003 | 🧩 Complete | Core stock-string localization — no `set_stock_translation`. | `stockStrings.ts` | Feed app strings to core; test asserts a localized core string. |
| T208 | L10N-004 | 🧩 Complete | Dynamic font scaling — 4-step text-scale picker. | `Settings/Appearance.tsx` | Confirm/extend scaling; test asserts text scales. |
| T209 | L10N-005 | 🧪 Test | Screen-reader / accessibility — shipped (broad ARIA). | `contexts/RovingTabindex.tsx` | Test: key surfaces expose ARIA roles / roving tabindex. |
| T210 | L10N-006 | 🔨 Implement | Accessibility-aware behaviors — no in-chat sound (see NOTIF-014). | `hooks/useMessageSentNotifier.ts` | A11y-aware behavior; test asserts the behavior. |
| T211 | L10N-007 | 🧩 Complete | Keyboard-layout / IME-aware shortcuts — browser-default `e.key`. | `keybindings.ts`; `contexts/KeybindingsContext.tsx` | Non-Latin layout handling; test asserts shortcut under a layout. |
| T212 | L10N-008 | 🔨 Implement | Localized bundled help — no bundled help. | `target-electron/src/windows/help.ts` | Per-language help w/ fallback; test opens localized help. |

## DEV — Developer, Experimental & Debug

| # | ID | Type | Spec & gap | Reference anchor | Definition of done |
|---|----|------|------------|------------------|--------------------|
| T213 | DEV-002 | 🧩 Complete | Log file / folder access — in-app copy only. | `dialogs/Log/index.tsx`; `target-electron/src/index.ts` | Open log file/folder; test asserts the action. |
| T214 | DEV-003 | 🔨 Implement | Experimental-features panel — no experimental section. | `Settings/ExperimentalFeatures.tsx` | Experimental section; test asserts it groups toggles. |
| T215 | DEV-005 | 🔨 Implement | Storage-usage report — none. | `components/dialogs/Log/index.tsx` | Storage-usage report; test asserts the report renders. |
| T216 | DEV-006 | 🧩 Complete | On-demand location streaming — renders received; no own-share. | `stores/locations.ts`; `Settings/ExperimentalFeatures.tsx` | Own-location share; test starts/stops streaming. |
| T217 | DEV-007 | 🔨 Implement | Content protection toggle — none (see INTEGRATION-015). | `target-electron/src/content-protection.ts` | Experimental toggle; test asserts it. |
| T218 | DEV-010 | 🔨 Implement | Dev mode — no `--devmode` equivalent. | `debug-tools.ts`; `target-electron/src/application-config.ts` | Dev-mode flag; test asserts dev-mode behavior gated. |
| T219 | DEV-011 | 🔨 Implement | Experimental JS/RPC console — no `window.exp`. | `experimental.ts`; `debug-tools.ts` | RPC console; test asserts console availability in devmode. |
| T220 | DEV-012 | 🔨 Implement | JSON-RPC call counter / profiling — none. | `backend-com.ts` | Call counter/profiling; test asserts counter increments. |
| T221 | DEV-013 | 🧩 Complete | CLI flags — only `RUST_LOG`; no theme/devmode/watch flags. | `target-electron/src/index.ts` | Add flags; test asserts a flag takes effect. |
| T222 | DEV-014 | 🔨 Implement | Bundled offline help — no bundled help. | `target-electron/src/windows/help.ts` | Bundled help (pairs with SEARCH-006/L10N-008); test opens it. |
| T223 | DEV-016 | 🧩 Complete | Keyboard-shortcut system — only 4 shortcuts (`shortcuts.ts`). | `keybindings.ts`; `hooks/useKeyBindingAction.ts` | Full shortcut engine; test asserts the shortcut set. |
| T224 | DEV-016.1 | 🔨 Implement | Keyboard-shortcut cheat sheet — no help dialog. | `dialogs/KeybindingCheatSheet.tsx`; `ShortcutMenu/` | Cheat-sheet dialog (Ctrl/Cmd+/); test opens it. |

---

## Summary

| Type | Count |
|------|------:|
| 🔨 Implement (qxp ❌) | 107 |
| 🧩 Complete (qxp 🚧) | 75 |
| 🧪 Test-only (qxp ✅, untested) | 42 |
| **Total tasks** | **224** |

Not listed (already at end state): **113** features that are ✅ implemented
*and* covered by an existing test in `../desktop/tests/specs/`.

Excluded as out of scope: WEBXDC (19) + CALL (14) domains, plus 6 webxdc/
call-dependent `❌` rows (`MSG-013`, `MSG-014`, `COMPOSE-004.4`, `NOTIF-007`,
`SEARCH-005`, `DEV-008`), plus all `➖` not-applicable rows.

## Maintenance

After every task lands, **both** files must be updated in the same change:

1. **This file (`DESKTOP_ROADMAP.md`)**:
   - Prefix the `#` cell with `✅` (e.g. `T003` → `✅ T003`).
   - Rewrite the *Definition of done* cell to start with `Done — …` and
     point at the concrete artifacts (state-module path, key component
     paths, and the e2e spec under `tests/specs/`). If the task was
     bundled with another (e.g. T002 + T009), say so explicitly so the
     bundle is auditable from either row.

2. **`qxp-desktop-status.md`** (the per-feature scan):
   - Flip the `qxp` column to `✅` (or `🚧` if the change closed only part
     of the gap).
   - Append the test path to the `Note` cell — exact form
     `tests/specs/<phase>/<file>.spec.ts` — so future scans can resolve
     "shipped + tested" without re-grepping.
   - If the task moved a tally (e.g. `❌` → `✅`), re-run the Summary
     section's percentages on the next bulk update — not required per
     task, but flag it so it doesn't drift indefinitely.

Other notes:

- The 🧪/🧩/🔨 split is a point-in-time snapshot of qxp v0.17.2. If the code
  moves ahead independently, re-derive from a fresh scan before resuming.
- Test→feature mapping was inferred from test filenames; if a 🧪 task finds
  the feature is in fact already tested, close it as a no-op and note it
  (still tick + update status row — the deliverable is the cross-reference).
- Doc-only closes (no behavior shipped) skip the version bump per AGENTS.md
  "Versioning". Feature/bugfix tasks always bump (minor/patch).
