# Delta Chat reference — Feature ID → source map

Maps every [`SPEC.md`](./SPEC.md) feature ID to its implementing source file(s) in the two
official Delta Chat reference clients. Companion to `SPEC.md` (feature definitions) and
[`qxp-desktop-status.md`](./qxp-desktop-status.md) (qxp implementation status).

- **deltachat-desktop** paths relative to `qxp/references/deltachat-desktop/`
- **deltachat-ios** paths relative to `qxp-ios/references/deltachat-ios/`
- `—` = feature absent on that platform (`SPEC.md` status `❌` or `➖`).
- File-level, sometimes `file → Symbol`. **No line numbers** — they rot when the reference
  checkouts update; file + symbol survives.
- Generated 2026-05-18 from a source scan. Re-scan when bumping the reference checkouts.

> Some IDs resolve to a shared file (e.g. iOS `ChatViewController.swift` carries most CHAT
> actions; desktop `AppPicker/index.tsx` carries all webxdc-store features). Symbol hints
> disambiguate where given.

## ACCT — Accounts & Profiles

| ID | Feature | deltachat-desktop | deltachat-ios |
|----|---------|-------------------|---------------|
| ACCT-001 | Multi-account support | ScreenController.tsx → selectAccount; components/AccountListSidebar/AccountListSidebar.tsx | deltachat-ios/Controller/ProfileSwitchViewController.swift |
| ACCT-002 | Account list / switcher | components/AccountListSidebar/AccountListSidebar.tsx | deltachat-ios/Controller/ProfileSwitchViewController.swift |
| ACCT-002.1 | Per-account unread badge | components/AccountListSidebar/AccountItem.tsx → badgeContent | deltachat-ios/Controller/ProfileSwitchViewController.swift |
| ACCT-002.2 | Per-account muted indicator | components/AccountListSidebar/AccountItem.tsx → accountMutedIcon | deltachat-ios/Controller/ProfileSwitchViewController.swift |
| ACCT-002.3 | Per-account connectivity state | components/AccountListSidebar/AccountHoverInfo.tsx → Connectivity | deltachat-ios/Controller/ProfileSwitchViewController.swift |
| ACCT-002.4 | Background-sync-disabled indicator | components/AccountListSidebar/AccountItem.tsx | — |
| ACCT-002.5 | Account hover info tooltip | components/AccountListSidebar/AccountHoverInfo.tsx | — |
| ACCT-002.6 | Manual account reordering | hooks/useAccountDragAndDrop.ts; components/AccountListSidebar/AccountListSidebar.tsx | deltachat-ios/Controller/ProfileSwitchViewController.swift |
| ACCT-002.7 | Encrypted-database warning | — | deltachat-ios/Controller/ProfileSwitchViewController.swift |
| ACCT-003 | Add account | ScreenController.tsx → addAndSelectAccount | deltachat-ios/Controller/ProfileSwitchViewController.swift; deltachat-ios/Coordinator/AppCoordinator.swift |
| ACCT-004 | Switch active account | ScreenController.tsx → selectAccount | deltachat-ios/Controller/ProfileSwitchViewController.swift; deltachat-ios/Coordinator/AppCoordinator.swift |
| ACCT-004.1 | Switch account mid share/forward | components/dialogs/SelectAccountDialog.tsx; components/dialogs/ForwardMessage/ | deltachat-ios/Helper/RelayHelper.swift; deltachat-ios/Controller/ChatListViewController.swift |
| ACCT-005 | Delete account | components/screens/AccountDeletionScreen/; components/AccountListSidebar/AccountItem.tsx | deltachat-ios/Controller/ProfileSwitchViewController.swift |
| ACCT-005.1 | Device-owner auth gate on delete | — | deltachat-ios/Controller/ProfileSwitchViewController.swift; deltachat-ios/Helper/Utils.swift |
| ACCT-006 | Restore last-used account on startup | ScreenController.tsx | deltachat-ios/Coordinator/AppCoordinator.swift; deltachat-ios/AppDelegate.swift |
| ACCT-007 | Private profile tag/label | components/AccountListSidebar/EditPrivateTagDialog.tsx; AccountItem.tsx | deltachat-ios/Controller/Settings/SelfProfileViewController.swift |
| ACCT-008 | Per-account mute | components/AccountListSidebar/AccountItem.tsx; stores/accountNotifications.ts | deltachat-ios/Controller/ProfileSwitchViewController.swift; deltachat-ios/Helper/MuteDialog.swift |
| ACCT-009 | Mark all account chats as read | components/AccountListSidebar/AccountItem.tsx | deltachat-ios/Controller/ChatListViewController.swift |
| ACCT-010 | Edit own profile | components/dialogs/EditProfileDialog/index.tsx | deltachat-ios/Controller/Settings/SelfProfileViewController.swift |
| ACCT-010.1 | Display name | components/dialogs/EditProfileDialog/index.tsx → displayname | deltachat-ios/Controller/Settings/SelfProfileViewController.swift |
| ACCT-010.2 | Avatar set / crop / remove | components/dialogs/EditProfileDialog/ProfileImageSelector.tsx; components/ImageCropper/index.tsx | deltachat-ios/Controller/Settings/SelfProfileViewController.swift; deltachat-ios/View/AvatarSelectionCell.swift |
| ACCT-010.3 | Status / signature text | components/dialogs/EditProfileDialog/index.tsx → selfstatus | deltachat-ios/Controller/Settings/SelfProfileViewController.swift |
| ACCT-011 | No-account / unconfigured state | components/screens/NoAccountSelectedScreen/ | deltachat-ios/Controller/ProfileSetup/WelcomeViewController.swift; deltachat-ios/Coordinator/AppCoordinator.swift |

## ONB — Onboarding & Login

| ID | Feature | deltachat-desktop | deltachat-ios |
|----|---------|-------------------|---------------|
| ONB-001 | First-run welcome screen | components/screens/WelcomeScreen/index.tsx | deltachat-ios/Controller/ProfileSetup/WelcomeViewController.swift |
| ONB-002 | Instant onboarding (chatmail) | components/screens/WelcomeScreen/InstantOnboardingScreen.tsx; hooks/useInstantOnboarding.ts | deltachat-ios/Controller/ProfileSetup/InstantOnboardingViewController.swift |
| ONB-002.1 | Set name + avatar during signup | components/screens/WelcomeScreen/InstantOnboardingScreen.tsx | deltachat-ios/Controller/ProfileSetup/InstantOnboardingViewController.swift |
| ONB-002.2 | Choose alternative chatmail server | components/screens/WelcomeScreen/UseOtherServerDialog.tsx | deltachat-ios/Controller/ProfileSetup/InstantOnboardingViewController.swift |
| ONB-002.3 | Custom chatmail server via QR | hooks/useInstantOnboarding.ts; hooks/useProcessQr.ts | deltachat-ios/Controller/ProfileSetup/InstantOnboardingViewController.swift |
| ONB-002.4 | User agreement / privacy hint | components/screens/WelcomeScreen/UserAgreement.tsx | deltachat-ios/Controller/ProfileSetup/InstantOnboardingView.swift |
| ONB-003 | Email + password login | components/LoginForm.tsx; components/screens/AccountSetupScreen.tsx | deltachat-ios/Controller/Settings/Transports/EditTransportViewController.swift |
| ONB-004 | Provider database / hints | components/LoginForm.tsx → providerInfo | deltachat-ios/Controller/Settings/Transports/EditTransportViewController.swift; deltachat-ios/DC/DcProvider.swift |
| ONB-005 | Advanced server configuration | components/LoginForm.tsx | deltachat-ios/Controller/Settings/Transports/EditTransportViewController.swift |
| ONB-005.1 | IMAP settings | components/LoginForm.tsx → imapServer/imapPort | deltachat-ios/Controller/Settings/Transports/EditTransportViewController.swift |
| ONB-005.2 | SMTP settings | components/LoginForm.tsx → smtpServer/smtpPort | deltachat-ios/Controller/Settings/Transports/EditTransportViewController.swift |
| ONB-005.3 | Certificate-check mode | components/LoginForm.tsx → certificateChecks | deltachat-ios/Controller/Settings/Transports/CertificateCheckViewController.swift |
| ONB-005.4 | Security mode | components/LoginForm.tsx → imapSecurity/smtpSecurity | deltachat-ios/Controller/Settings/Transports/SecuritySettingsViewController.swift |
| ONB-006 | QR account creation (DCACCOUNT) | hooks/useProcessQr.ts; hooks/useInstantOnboarding.ts | deltachat-ios/Controller/QrCodeReaderController.swift; deltachat-ios/Controller/ProfileSetup/WelcomeViewController.swift |
| ONB-007 | QR login (DCLOGIN) | hooks/useProcessQr.ts | deltachat-ios/Controller/ProfileSetup/WelcomeViewController.swift; deltachat-ios/Controller/QrCodeReaderController.swift |
| ONB-008 | QR invite → onboarding + secure-join | hooks/useProcessQr.ts; hooks/useInstantOnboarding.ts | deltachat-ios/Controller/ProfileSetup/WelcomeViewController.swift; deltachat-ios/Coordinator/AppCoordinator.swift |
| ONB-009 | Backup import from file | components/screens/WelcomeScreen/AlternativeSetupsDialog.tsx; ImportBackupProgressDialog.tsx | deltachat-ios/Controller/ProfileSetup/WelcomeViewController.swift |
| ONB-010 | Add as second device | components/dialogs/SetupMultiDevice/ReceiveBackupDialog.tsx | deltachat-ios/Controller/BackupTransferViewController.swift; deltachat-ios/Controller/ProfileSetup/WelcomeViewController.swift |
| ONB-011 | "Backup too new" guard | components/screens/WelcomeScreen/ImportBackupProgressDialog.tsx | deltachat-ios/Controller/ProfileSetup/WelcomeViewController.swift |
| ONB-012 | Configure-progress UI | components/dialogs/ConfigureProgressDialog.tsx | deltachat-ios/Handler/ProgressAlertHandler.swift; deltachat-ios/Controller/ProfileSetup/InstantOnboardingViewController.swift |
| ONB-013 | Transport management | components/dialogs/Transports/index.tsx | deltachat-ios/Controller/Settings/Transports/TransportListViewController.swift |
| ONB-013.1 | Add transport via QR | components/dialogs/Transports/index.tsx; hooks/useProcessQr.ts | deltachat-ios/Controller/Settings/Transports/TransportListViewController.swift |
| ONB-013.2 | Edit transport credentials | components/dialogs/EditAccountAndPasswordDialog.tsx | deltachat-ios/Controller/Settings/Transports/EditTransportViewController.swift |
| ONB-013.3 | Set default sending transport | components/dialogs/Transports/index.tsx → isDefault | deltachat-ios/Controller/Settings/Transports/TransportListViewController.swift |
| ONB-013.4 | Hide transport from contacts | components/dialogs/Transports/index.tsx | deltachat-ios/Controller/Settings/Transports/EditTransportViewController.swift |
| ONB-014 | Proxy config during onboarding | components/dialogs/ProxyConfiguration/index.tsx | deltachat-ios/Controller/Settings/Proxy/ProxySettingsViewController.swift |
| ONB-015 | Cancel onboarding | components/screens/WelcomeScreen/index.tsx → onExitWelcomeScreen | deltachat-ios/Controller/ProfileSetup/WelcomeViewController.swift |
| ONB-016 | Scan invitation code in signup | components/screens/WelcomeScreen/OnboardingScreen.tsx; components/QrReader/index.tsx | deltachat-ios/Controller/ProfileSetup/WelcomeViewController.swift; deltachat-ios/Controller/QrCodeReaderController.swift |

## CONNECT — Connectivity & Networking

| ID | Feature | deltachat-desktop | deltachat-ios |
|----|---------|-------------------|---------------|
| CONNECT-001 | Connectivity status indicator | components/Settings/ConnectivityButton.tsx; components/AccountListSidebar/AccountHoverInfo.tsx | deltachat-ios/Controller/ChatListViewController.swift; deltachat-ios/View/ChatTitleView.swift |
| CONNECT-002 | Connectivity detail report | components/dialogs/ConnectivityDialog.tsx | deltachat-ios/Controller/ConnectivityViewController.swift |
| CONNECT-003 | Network-change handling | components/ConnectivityToast.tsx → maybeNetwork | deltachat-ios/AppDelegate.swift |
| CONNECT-004 | Reconnect on resume from sleep | components/ConnectivityToast.tsx | deltachat-ios/AppDelegate.swift |
| CONNECT-005 | Proxy configuration | components/dialogs/ProxyConfiguration/index.tsx; ProxyItemRow.tsx | deltachat-ios/Controller/Settings/Proxy/ProxySettingsViewController.swift |
| CONNECT-005.1 | Add proxy by URL | components/dialogs/ProxyConfiguration/index.tsx | deltachat-ios/Controller/Settings/Proxy/ProxySettingsViewController.swift |
| CONNECT-005.2 | Add proxy via QR scan | components/dialogs/ProxyConfiguration/index.tsx; components/QrReader/index.tsx | deltachat-ios/Controller/Settings/Proxy/ProxySettingsViewController.swift; deltachat-ios/Controller/QrCodeReaderController.swift |
| CONNECT-005.3 | Proxy from scanned `proxy:` QR | hooks/useProcessQr.ts | deltachat-ios/Controller/QrCodeReaderController.swift; deltachat-ios/Coordinator/AppCoordinator.swift |
| CONNECT-005.4 | Share proxy | components/dialogs/ProxyConfiguration/ProxyItemRow.tsx | deltachat-ios/Controller/Settings/Proxy/ShareProxyViewController.swift |
| CONNECT-006 | Reconnect / "Try now" action | components/ConnectivityToast.tsx; components/dialogs/ConnectivityDialog.tsx | deltachat-ios/Controller/ConnectivityViewController.swift; deltachat-ios/AppDelegate.swift |
| CONNECT-007 | Multiple transports per account | components/dialogs/Transports/index.tsx | deltachat-ios/Controller/Settings/Transports/TransportListViewController.swift |
| CONNECT-008 | IMAP folder handling | components/Settings/ImapFolderHandling.tsx; components/Settings/Advanced.tsx | — |
| CONNECT-009 | Background message sync | components/Settings/ExperimentalFeatures.tsx | deltachat-ios/AppDelegate.swift |
| CONNECT-010 | Background fetch / push wakeups | — | deltachat-ios/AppDelegate.swift |

## CHATLIST — Chat List

| ID | Feature | deltachat-desktop | deltachat-ios |
|----|---------|-------------------|---------------|
| CHATLIST-001 | Chat list rendering | components/chat/ChatList.tsx; ChatListItem.tsx | deltachat-ios/Controller/ChatListViewController.swift; deltachat-ios/ViewModel/ChatListViewModel.swift |
| CHATLIST-002 | Archived chats + archive view | components/chat/ChatList.tsx; components/screens/MainScreen/MainScreen.tsx | deltachat-ios/Controller/ChatListViewController.swift; deltachat-ios/ViewModel/ChatListViewModel.swift |
| CHATLIST-002.1 | Archive empty-state hint | components/chat/ChatList.tsx | deltachat-ios/Controller/ChatListViewController.swift |
| CHATLIST-003 | Pinned chats | components/chat/ChatContextMenu.tsx; ChatListItem.tsx | deltachat-ios/Controller/ChatListViewController.swift; deltachat-ios/ViewModel/ChatListViewModel.swift |
| CHATLIST-004 | Muted indicator | components/chat/ChatListItem.tsx | deltachat-ios/ViewModel/ChatListViewModel.swift |
| CHATLIST-005 | Unread badges / counters | components/chat/ChatListItem.tsx → freshMessageCounter | deltachat-ios/ViewModel/ChatListViewModel.swift |
| CHATLIST-006 | Delivery-status indicator on row | components/chat/ChatListItem.tsx → mapCoreMsgStatus2String | deltachat-ios/ViewModel/ChatListViewModel.swift |
| CHATLIST-007 | Contact-request / archived row labels | components/chat/ChatListItem.tsx | deltachat-ios/ViewModel/ChatListViewModel.swift |
| CHATLIST-008 | Location-streaming row indicator | components/chat/ChatListItem.tsx | deltachat-ios/View/LocationStreamingIndicator.swift; deltachat-ios/ViewModel/ChatListViewModel.swift |
| CHATLIST-008.1 | "Recently seen" avatar dot | components/chat/ChatListItem.tsx | deltachat-ios/ViewModel/ChatListViewModel.swift; deltachat-ios/View/InitialsBadge.swift |
| CHATLIST-009 | Mark chat read / unread | components/chat/ChatContextMenu.tsx | deltachat-ios/Controller/ChatListViewController.swift; deltachat-ios/ViewModel/ChatListViewModel.swift |
| CHATLIST-010 | Multi-select / edit mode | components/chat/ChatList.tsx; ChatListItemRow.tsx | deltachat-ios/Controller/ChatListViewController.swift; deltachat-ios/View/ChatListEditingBar.swift |
| CHATLIST-011 | Per-chat quick actions | components/chat/ChatContextMenu.tsx | deltachat-ios/Controller/ChatListViewController.swift |
| CHATLIST-012 | "Saved Messages" self-chat | components/chat/ChatListItem.tsx; components/chat/ChatList.tsx | deltachat-ios/Controller/ChatListViewController.swift; deltachat-ios/ViewModel/ChatListViewModel.swift |
| CHATLIST-013 | Device / system chat | components/chat/ChatListItem.tsx; deviceMessages.ts | deltachat-ios/ViewModel/ChatListViewModel.swift |
| CHATLIST-014 | New-chat entry point | components/screens/MainScreen/MainScreen.tsx; components/chat/ChatList.tsx | deltachat-ios/Controller/ChatListViewController.swift; deltachat-ios/Controller/NewChatViewController.swift |
| CHATLIST-015 | Chat-list search | components/chat/ChatList.tsx; components/SearchInput/ | deltachat-ios/Controller/ChatListViewController.swift; deltachat-ios/ViewModel/ChatListViewModel.swift |
| CHATLIST-016 | Add contact / join from search | components/chat/ChatList.tsx → addContactOnClick | deltachat-ios/ViewModel/ChatListViewModel.swift |
| CHATLIST-017 | Live re-sort on new activity | components/chat/ChatList.tsx | deltachat-ios/ViewModel/ChatListViewModel.swift; deltachat-ios/Controller/ChatListViewController.swift |
| CHATLIST-018 | Keyboard chat navigation | keybindings.ts → ChatList_SelectNext/PreviousChat | — |
| CHATLIST-019 | Add/remove chat from widget | — | deltachat-ios/Controller/ChatListViewController.swift |
| CHATLIST-020 | Aggregate unread on account button | components/AccountListSidebar/AccountItem.tsx → badgeContent | deltachat-ios/Controller/ChatListViewController.swift |

## CHAT — Chat View & Messaging Actions

| ID | Feature | deltachat-desktop | deltachat-ios |
|----|---------|-------------------|---------------|
| CHAT-001 | Open chat / message list | components/message/MessageList.tsx; stores/messagelist.ts | deltachat-ios/Chat/ChatViewController.swift |
| CHAT-002 | Day-marker date dividers | components/message/MessageList.tsx → DayMarker | deltachat-ios/Chat/ChatViewController.swift |
| CHAT-003 | Scroll-to-bottom button | components/message/MessageList.tsx | deltachat-ios/Chat/ChatViewController.swift → updateScrollDownButtonVisibility |
| CHAT-004 | Scroll to first unread on open | components/message/MessageList.tsx; stores/messagelist.ts | deltachat-ios/Chat/ChatViewController.swift → scrollToLastUnseenMessage |
| CHAT-005 | Mark-as-read on view | components/message/MessageList.tsx → unreadMessageInViewIntersectionObserver | deltachat-ios/Chat/ChatViewController.swift → markSeenMessagesInVisibleArea |
| CHAT-006 | In-chat unread divider | — | deltachat-ios/Chat/ChatViewController.swift (DC_MSG_ID_MARKER1) |
| CHAT-007 | Jump to message | stores/messagelist.ts → jumpToMessage | deltachat-ios/Chat/ChatViewController.swift → scrollToMessage |
| CHAT-007.1 | Jump to quoted message | components/message/Message.tsx; stores/messagelist.ts | deltachat-ios/Chat/ChatViewController.swift → scrollToMessage; deltachat-ios/Chat/Views/QuoteView.swift |
| CHAT-007.2 | Jump-target back-stack | stores/messagelist.ts → jumpToMessageStack | — |
| CHAT-007.3 | Go-to-original (saved/copied) | components/message/Message.tsx | deltachat-ios/Chat/ChatViewController.swift; deltachat-ios/Controller/ContextMenuController.swift |
| CHAT-008 | Reply / quote a message | components/message/Message.tsx; hooks/chat/useDraft.ts | deltachat-ios/Chat/ChatViewController.swift → replyToMessage |
| CHAT-008.1 | Reply privately | hooks/chat/usePrivateReply.ts | deltachat-ios/Chat/ChatViewController.swift → replyPrivatelyToMessage |
| CHAT-009 | Forward message(s) | components/dialogs/ForwardMessage/ | deltachat-ios/Chat/ChatViewController.swift → forward |
| CHAT-009.1 | Swipe-to-reply | — | deltachat-ios/Chat/ChatViewController.swift → leadingSwipeActionsConfigurationForRowAt |
| CHAT-010 | Message context menu | components/message/Message.tsx | deltachat-ios/Chat/ChatViewController.swift → contextMenuConfiguration; deltachat-ios/Controller/ContextMenuController.swift |
| CHAT-011 | Delete message — for me | components/dialogs/ConfirmDeleteMessage.tsx | deltachat-ios/Chat/ChatViewController.swift → deleteMessages |
| CHAT-011.1 | Delete message — for everyone | components/dialogs/ConfirmDeleteMessage.tsx | deltachat-ios/Chat/ChatViewController.swift → deleteMessages |
| CHAT-012 | Copy message text / link | components/message/Message.tsx → copy_item | deltachat-ios/Chat/ChatViewController.swift → copyTextToClipboard |
| CHAT-012.1 | Copy image to clipboard | components/message/Message.tsx | deltachat-ios/Chat/ChatViewController.swift → copyImageToClipboard |
| CHAT-013 | Message info / details | components/dialogs/MessageDetail/ | deltachat-ios/Controller/MessageInfoViewController.swift |
| CHAT-014 | Resend failed message | components/message/Message.tsx → resendMessages | deltachat-ios/Chat/ChatViewController.swift → resendSingle |
| CHAT-015 | Share message out of app | components/message/Message.tsx | deltachat-ios/Chat/ChatViewController.swift → shareSingle |
| CHAT-016 | Save / unsave (bookmark) message | components/message/Message.tsx; components/message/messageFunctions.ts | deltachat-ios/Chat/ChatViewController.swift |
| CHAT-017 | Saved-message back-reference | components/message/Message.tsx | deltachat-ios/Chat/ChatViewController.swift |
| CHAT-018 | Multi-select messages | — | deltachat-ios/Chat/ChatViewController.swift; deltachat-ios/Chat/Views/ChatEditingBar.swift |
| CHAT-019 | Contact-request bar | components/composer/Composer.tsx | deltachat-ios/Chat/Views/ChatContactRequestBar.swift |
| CHAT-020 | Chat header / title | components/screens/MainScreen/MainScreen.tsx | deltachat-ios/Chat/ChatViewController.swift → updateTitle; deltachat-ios/Chat/Views/ChatTitleView.swift |
| CHAT-021 | Contextual empty-chat message | components/message/EmptyChatMessage.tsx | deltachat-ios/Chat/ChatViewController.swift → showEmptyStateView |
| CHAT-022 | Search within current chat | components/screens/MainScreen/MainScreen.tsx | deltachat-ios/Chat/ChatViewController.swift → searchPressed; deltachat-ios/Chat/Views/ChatSearchAccessoryBar.swift |
| CHAT-023 | Clear chat (delete all messages) | components/screens/MainScreen/MainScreen.tsx | deltachat-ios/Controller/ProfileViewController.swift |
| CHAT-024 | Delete chat | components/chat/ChatContextMenu.tsx | deltachat-ios/Controller/ProfileViewController.swift |
| CHAT-025 | Per-chat background / wallpaper | components/Settings/Appearance.tsx; components/message/MessageListAndComposer.tsx | deltachat-ios/Chat/Views/BackgroundContainer.swift; deltachat-ios/Controller/Settings/WallpaperViewController.swift |
| CHAT-026 | Tap avatar → contact profile | components/screens/MainScreen/MainScreen.tsx; components/dialogs/ViewProfile/index.tsx | deltachat-ios/Chat/ChatViewController.swift → chatProfilePressed |
| CHAT-027 | Apps & media entry from chat | components/screens/MainScreen/MainScreen.tsx; components/Gallery.tsx | deltachat-ios/Chat/ChatViewController.swift → appsAndMediaPressed |
| CHAT-028 | Responsive single-pane mode | components/screens/MainScreen/MainScreen.tsx | — |

## MSG — Message Types & Content

| ID | Feature | deltachat-desktop | deltachat-ios |
|----|---------|-------------------|---------------|
| MSG-001 | Text messages | components/message/Message.tsx; MessageBody.tsx | deltachat-ios/Chat/Views/Cells/TextMessageCell.swift; BaseMessageCell.swift |
| MSG-002 | Enlarged emoji-only messages | components/message/MessageBody.tsx; MessageParser.tsx | deltachat-ios/Chat/Views/Cells/BaseMessageCell.swift |
| MSG-003 | Link detection & open | components/message/Link.tsx; MessageParser.tsx | deltachat-ios/Chat/Views/MessageLabel.swift; DetectorType.swift |
| MSG-003.1 | Email-address links | components/message/Link.tsx; hooks/useOpenMailtoLink.ts | deltachat-ios/Chat/Views/MessageLabel.swift; MessageLabelDelegate.swift |
| MSG-003.2 | Phone-number links | components/message/Link.tsx | deltachat-ios/Chat/Views/MessageLabel.swift |
| MSG-003.3 | Hashtag links | components/message/MessageParser.tsx | deltachat-ios/Chat/Views/DetectorType.swift; MessageLabel.swift |
| MSG-003.4 | Bot-command links | components/message/MessageParser.tsx; Link.tsx | deltachat-ios/Chat/Views/MessageLabel.swift; MessageLabelDelegate.swift |
| MSG-003.5 | Mention detection | components/message/MessageParser.tsx | deltachat-ios/Chat/Views/DetectorType.swift |
| MSG-004 | Image messages | components/message/Message.tsx; components/attachment/ | deltachat-ios/Chat/Views/Cells/ImageTextCell.swift |
| MSG-005 | GIF messages | components/attachment/ | deltachat-ios/Chat/Views/Cells/ImageTextCell.swift |
| MSG-006 | Video messages | components/attachment/ | deltachat-ios/Chat/Views/Cells/ImageTextCell.swift |
| MSG-007 | Audio-file messages | components/attachment/ | deltachat-ios/Chat/Views/Cells/AudioMessageCell.swift |
| MSG-008 | Voice messages | components/AudioPlayer/; components/message/Message.tsx | deltachat-ios/Chat/Views/Cells/AudioMessageCell.swift; AudioPlayerView.swift |
| MSG-009 | File / document attachments | components/attachment/messageAttachment | deltachat-ios/Chat/Views/Cells/FileTextCell.swift; FileView.swift |
| MSG-010 | vCard / contact-card messages | components/message/VCard.tsx | deltachat-ios/Chat/Views/Cells/ContactCardCell.swift; ContactCardView.swift |
| MSG-011 | Sticker messages | components/message/Message.tsx | deltachat-ios/Chat/Views/Cells/ImageTextCell.swift |
| MSG-012 | Location / POI messages | stores/locations.ts; components/message/Message.tsx | deltachat-ios/Controller/MapViewController.swift |
| MSG-013 | Webxdc message bubble | components/message/Message.tsx | deltachat-ios/Chat/Views/Cells/WebxdcCell.swift |
| MSG-014 | Call messages | components/message/Message.tsx | deltachat-ios/Chat/Views/Cells/BaseMessageCell.swift |
| MSG-015 | Reactions on messages | components/Reactions/; components/message/Message.tsx | deltachat-ios/Chat/Views/Reactions/ReactionsView.swift; EmojiView.swift |
| MSG-016 | Reaction detail (who reacted) | components/dialogs/ReactionsDialog/ | deltachat-ios/Chat/Reactions/ReactionsOverviewViewController.swift |
| MSG-017 | System / info messages | components/message/Message.tsx | deltachat-ios/Chat/Views/Cells/InfoMessageCell.swift |
| MSG-018 | Forwarded-message indicator | components/message/Message.tsx | deltachat-ios/Chat/Views/Cells/BaseMessageCell.swift |
| MSG-019 | HTML email rendering | components/message/Message.tsx (hasHtml) | deltachat-ios/Controller/FullMessageViewController.swift |
| MSG-020 | Quoted-reply rendering | components/message/Message.tsx | deltachat-ios/Chat/Views/QuoteView.swift |
| MSG-021 | Override-sender-name | components/ContactName/; components/message/Message.tsx | deltachat-ios/Chat/Views/Cells/BaseMessageCell.swift |
| MSG-022 | Delivery status icons | components/message/MessageMetaData.tsx | deltachat-ios/Chat/Views/StatusView.swift |
| MSG-023 | Read-receipt view count (channels) | components/message/MessageMetaData.tsx | deltachat-ios/Chat/Views/StatusView.swift |
| MSG-024 | Download-on-demand state | components/message/Message.tsx | deltachat-ios/Chat/Views/Cells/BaseMessageCell.swift |
| MSG-025 | Per-message encryption indicator | components/message/MessageMetaData.tsx | deltachat-ios/Chat/Views/Cells/InfoMessageCell.swift |
| MSG-026 | Edited-message indicator | components/message/MessageMetaData.tsx | deltachat-ios/Chat/Views/Cells/BaseMessageCell.swift |
| MSG-027 | Saved-message indicator | components/message/MessageMetaData.tsx | deltachat-ios/Chat/Views/StatusView.swift; BaseMessageCell.swift |
| MSG-028 | Message timestamps | components/conversations/Timestamp.tsx | deltachat-ios/Chat/Views/StatusView.swift |
| MSG-029 | Author avatar + name in groups | components/ContactName/; components/message/Message.tsx | deltachat-ios/Chat/Views/Cells/BaseMessageCell.swift |

## COMPOSE — Composer

| ID | Feature | deltachat-desktop | deltachat-ios |
|----|---------|-------------------|---------------|
| COMPOSE-001 | Multi-line text input | components/composer/ComposerMessageInput.tsx | deltachat-ios/Chat/InputBarAccessoryView/InputTextView.swift; ChatInputTextView.swift |
| COMPOSE-002 | Send button | components/composer/Composer.tsx | deltachat-ios/Chat/InputBarAccessoryView/Controls/InputBarSendButton.swift |
| COMPOSE-002.1 | Configurable Enter-to-send | components/KeyboardShortcutHint.tsx; components/composer/Composer.tsx | — |
| COMPOSE-003 | Emoji picker | components/EmojiPicker/; components/composer/EmojiAndStickerPicker.tsx | deltachat-ios/Chat/Views/ChatInputTextView.swift |
| COMPOSE-004 | Attachment menu | components/composer/menuAttachment.tsx | deltachat-ios/Chat/ChatViewController.swift → clipperButtonMenu; deltachat-ios/Helper/MediaPicker.swift |
| COMPOSE-004.1 | Send image(s) | components/composer/menuAttachment.tsx; components/dialogs/ConfirmSendingFiles.tsx | deltachat-ios/Helper/MediaPicker.swift → showGallery |
| COMPOSE-004.2 | Send file/document | components/composer/menuAttachment.tsx | deltachat-ios/Helper/MediaPicker.swift → showFilesLibrary |
| COMPOSE-004.3 | Send contact (vCard) | components/composer/menuAttachment.tsx; components/dialogs/SelectContact/ | deltachat-ios/Chat/Send Contact/SendContactViewController.swift |
| COMPOSE-004.4 | Send webxdc app | components/composer/menuAttachment.tsx; components/AppPicker/ | deltachat-ios/Chat/Apps/AppPickerViewController.swift |
| COMPOSE-004.5 | Camera capture | components/composer/menuAttachment.tsx | deltachat-ios/Helper/MediaPicker.swift → showCamera |
| COMPOSE-005 | Sticker sending | components/composer/EmojiAndStickerPicker.tsx | deltachat-ios/Chat/ChatViewController.swift; deltachat-ios/Helper/MediaPicker.swift |
| COMPOSE-006 | Voice-message recording | components/AudioRecorder/ | deltachat-ios/Controller/AudioRecorderController.swift |
| COMPOSE-007 | Draft saving / restoring | hooks/chat/useDraft.ts | deltachat-ios/Chat/DraftModel.swift |
| COMPOSE-008 | Paste image into composer | components/composer/Composer.tsx | deltachat-ios/Chat/InputBarAccessoryView/InputTextView.swift; ChatInputTextView.swift |
| COMPOSE-009 | Drag-and-drop attach | components/message/MessageListAndComposer.tsx | deltachat-ios/Chat/InputBarAccessoryView/InputBarAccessoryView.swift |
| COMPOSE-010 | Attachment draft preview | components/attachment/messageAttachment; components/composer/Composer.tsx | deltachat-ios/Chat/Views/DraftArea.swift; DraftPreview.swift |
| COMPOSE-011 | Reply / quote bar | components/composer/Composer.tsx | deltachat-ios/Chat/Views/QuotePreview.swift; DraftArea.swift |
| COMPOSE-012 | Select reply-to via keyboard | keybindings.ts → Composer_SelectReplyToUp/Down | — |
| COMPOSE-013 | Edit a sent message | components/composer/Composer.tsx | deltachat-ios/Chat/Views/ChatEditingBar.swift; deltachat-ios/Chat/DraftModel.swift |
| COMPOSE-014 | Bot-command pre-fill | components/message/MessageParser.tsx; components/composer/ComposerMessageInput.tsx | deltachat-ios/Chat/Views/MessageLabelDelegate.swift; deltachat-ios/Chat/ChatViewController.swift |
| COMPOSE-015 | Send quick reaction | components/ReactionsBar/; components/message/Message.tsx | deltachat-ios/Chat/ChatViewController.swift; deltachat-ios/Chat/Send Reaction/DefaultReactions.swift |
| COMPOSE-016 | Read-only chat handling | components/composer/Composer.tsx | deltachat-ios/Chat/ChatViewController.swift |
| COMPOSE-017 | Location streaming toggle in menu | components/screens/MainScreen/MainScreen.tsx; stores/locations.ts | deltachat-ios/Chat/ChatViewController.swift → clipperButtonMenu |

## GROUP — Groups, Channels, Broadcast, Mailing Lists

| ID | Feature | deltachat-desktop | deltachat-ios |
|----|---------|-------------------|---------------|
| GROUP-001 | Create encrypted group | components/dialogs/CreateChat/index.tsx → CreateGroup | deltachat-ios/Controller/NewGroupController.swift |
| GROUP-001.1 | Auto-verified group on creation | components/dialogs/CreateChat/index.tsx → useCreateGroup | deltachat-ios/Controller/NewGroupController.swift |
| GROUP-002 | Create unencrypted "email" group | components/dialogs/CreateChat/index.tsx | deltachat-ios/Controller/NewGroupController.swift → createEmail |
| GROUP-003 | Create channel / broadcast | components/dialogs/CreateChat/index.tsx → CreateBroadcastList | deltachat-ios/Controller/NewGroupController.swift → createBroadcast |
| GROUP-004 | Clone group/channel | components/dialogs/CreateChat/index.tsx (clone_chat) | deltachat-ios/Controller/NewGroupController.swift (templateChat) |
| GROUP-005 | Edit group/channel profile | components/dialogs/ViewGroup.tsx | deltachat-ios/Controller/EditGroupViewController.swift |
| GROUP-006 | Add members | components/dialogs/AddMember/; components/dialogs/ViewGroup.tsx | deltachat-ios/Controller/AddGroupMembersViewController.swift; GroupMembersViewController.swift |
| GROUP-006.1 | Remove members | components/dialogs/ViewGroup.tsx | deltachat-ios/Controller/ProfileViewController.swift |
| GROUP-007 | Member list | components/dialogs/ViewGroup.tsx | deltachat-ios/Controller/GroupMembersViewController.swift; ProfileViewController.swift |
| GROUP-007.1 | Past-members section | components/dialogs/ViewGroup.tsx → pastContacts | deltachat-ios/Controller/ProfileViewController.swift |
| GROUP-008 | Leave group / channel | components/dialogs/LeaveGroupDialog.tsx | deltachat-ios/Controller/ProfileViewController.swift |
| GROUP-009 | Group/channel QR invite | components/dialogs/QrCode.tsx | deltachat-ios/Controller/QrViewController.swift; QrPageController.swift |
| GROUP-010 | Verified / protected groups | components/dialogs/ViewGroup.tsx; components/VerifiedIcon.tsx | deltachat-ios/Controller/ProfileViewController.swift |
| GROUP-011 | Channels (receiver side) | components/dialogs/CreateChat/index.tsx; MailingListProfile.tsx | deltachat-ios/Controller/ProfileViewController.swift; NewGroupController.swift |
| GROUP-011.1 | Channel view count for owner | components/message/MessageMetaData.tsx | deltachat-ios/Chat/Views/StatusView.swift; deltachat-ios/Controller/MessageInfoViewController.swift |
| GROUP-011.2 | Add channel members by QR | components/dialogs/QrCode.tsx; hooks/useProcessQr.ts | deltachat-ios/Controller/AddGroupMembersViewController.swift; QrViewController.swift |
| GROUP-012 | Mailing-list chats | components/dialogs/MailingListProfile.tsx | deltachat-ios/Controller/ProfileViewController.swift |
| GROUP-013 | Group description | components/dialogs/ViewGroup.tsx | deltachat-ios/Controller/EditGroupViewController.swift |
| GROUP-014 | Broadcast subscriber sync | components/dialogs/ViewGroup.tsx | deltachat-ios/DC/DcContext.swift |

## CONTACT — Contacts

| ID | Feature | deltachat-desktop | deltachat-ios |
|----|---------|-------------------|---------------|
| CONTACT-001 | Contact list | components/contact/ContactList.tsx | deltachat-ios/Controller/NewChatViewController.swift |
| CONTACT-002 | Create new contact (classic email) | components/dialogs/CreateChat/index.tsx; hooks/chat/useCreateChatByEmail.ts | deltachat-ios/Controller/NewContactController.swift |
| CONTACT-002.1 | Create contact via QR scan | hooks/useProcessQr.ts; components/QrReader/index.tsx | deltachat-ios/Controller/QrCodeReaderController.swift; NewChatViewController.swift |
| CONTACT-003 | Edit contact name | components/dialogs/ViewProfile/menu.tsx | deltachat-ios/Controller/EditContactController.swift |
| CONTACT-004 | View contact profile | components/dialogs/ViewProfile/index.tsx | deltachat-ios/Controller/ProfileViewController.swift |
| CONTACT-005 | Contact profile actions | components/dialogs/ViewProfile/menu.tsx | deltachat-ios/Controller/ProfileViewController.swift |
| CONTACT-006 | Block / unblock contact | components/dialogs/ViewProfile/menu.tsx | deltachat-ios/Controller/ProfileViewController.swift |
| CONTACT-007 | Blocked-contacts list | components/dialogs/UnblockContacts.tsx | deltachat-ios/Controller/Settings/BlockedContactsViewController.swift |
| CONTACT-008 | Verified-contact indicator | components/dialogs/ViewProfile/index.tsx; components/VerifiedIcon.tsx | deltachat-ios/Controller/ProfileViewController.swift |
| CONTACT-009 | Contact search | components/contact/ContactList.tsx; components/dialogs/SelectContact/ | deltachat-ios/Controller/NewChatViewController.swift; AddGroupMembersViewController.swift |
| CONTACT-010 | Shared chats with a contact | components/dialogs/ViewProfile/index.tsx | deltachat-ios/Controller/ProfileViewController.swift |
| CONTACT-011 | Apps & media with a contact | components/dialogs/ViewProfile/index.tsx; components/Gallery.tsx | deltachat-ios/Controller/ProfileViewController.swift; AllMediaViewController.swift |
| CONTACT-012 | Delete contact | components/dialogs/ViewProfile/menu.tsx | deltachat-ios/Controller/ProfileViewController.swift |
| CONTACT-013 | Start chat from contact | hooks/chat/useCreateChatByContactId.ts | deltachat-ios/Controller/ProfileViewController.swift; NewChatViewController.swift |
| CONTACT-014 | Share a contact | components/dialogs/ViewProfile/menu.tsx; components/message/VCard.tsx | deltachat-ios/Chat/Send Contact/; deltachat-ios/Controller/ProfileViewController.swift |
| CONTACT-015 | Last-seen display | components/dialogs/ViewProfile/index.tsx | deltachat-ios/Controller/ProfileViewController.swift |
| CONTACT-016 | Contact status / bio | components/dialogs/ViewProfile/index.tsx → statusText | deltachat-ios/Controller/ProfileViewController.swift |
| CONTACT-017 | Bot indicator | components/dialogs/ViewProfile/index.tsx | deltachat-ios/Controller/ProfileViewController.swift; deltachat-ios/View/ContactCell.swift |
| CONTACT-018 | Encryption info per contact | components/dialogs/EncryptionInfo.tsx | deltachat-ios/Controller/ProfileViewController.swift |
| CONTACT-019 | Invite friends (share invite link) | components/dialogs/QrCode.tsx | deltachat-ios/Controller/QrViewController.swift; QrPageController.swift |

## ENCRYPT — Security & Encryption

| ID | Feature | deltachat-desktop | deltachat-ios |
|----|---------|-------------------|---------------|
| ENCRYPT-001 | End-to-end encryption (default) | components/message/Message.tsx (core-driven) | deltachat-ios/DC/DcContext.swift |
| ENCRYPT-002 | Encryption-info dialog | components/dialogs/EncryptionInfo.tsx | deltachat-ios/Controller/ProfileViewController.swift |
| ENCRYPT-003 | Verified keys / chat protection | components/dialogs/ProtectionStatusDialog.tsx; components/dialogs/ViewProfile/ | deltachat-ios/Controller/ProfileViewController.swift |
| ENCRYPT-004 | Protection-status info | components/dialogs/ProtectionStatusDialog.tsx | deltachat-ios/Controller/ProfileViewController.swift |
| ENCRYPT-005 | Verified badge / icon | components/Avatar/index.tsx; components/contact/Contact.tsx | deltachat-ios/Controller/ProfileViewController.swift |
| ENCRYPT-006 | Fingerprint display & mismatch warning | components/dialogs/EncryptionInfo.tsx; hooks/useProcessQr.ts | deltachat-ios/Controller/ProfileViewController.swift; Coordinator/AppCoordinator.swift |
| ENCRYPT-007 | Read receipts (MDN) toggle | components/Settings/ChatsAndMedia.tsx | deltachat-ios/Controller/Settings/ChatsAndMediaViewController.swift |
| ENCRYPT-008 | Classic / unencrypted email handling | components/Settings/ShowClassicEmail.tsx | deltachat-ios/Controller/NewGroupController.swift; Settings/ChatsAndMediaViewController.swift |
| ENCRYPT-009 | Invalid-unencrypted-mail warning | components/dialogs/InvalidUnencryptedMail.tsx | deltachat-ios/Chat/Views/Cells/InfoMessageCell.swift |
| ENCRYPT-010 | Secondary verified key handling | components/dialogs/EncryptionInfo.tsx (core-driven) | deltachat-ios/DC/DcContext.swift |
| ENCRYPT-011 | Autocrypt setup message / key export | — | — |
| ENCRYPT-012 | AEAP (address change) | components/message/SystemMessage.tsx (core-driven) | deltachat-ios/DC/DcContext.swift |

## QR — QR Codes, Invites & Secure Join

| ID | Feature | deltachat-desktop | deltachat-ios |
|----|---------|-------------------|---------------|
| QR-001 | Scan QR via camera | components/QrReader/index.tsx; components/dialogs/BasicScanner.tsx | deltachat-ios/Controller/QrCodeReaderController.swift |
| QR-002 | Scan QR from image file | components/QrReader/index.tsx | deltachat-ios/Controller/QrPageController.swift |
| QR-003 | Scan QR from clipboard | components/QrReader/index.tsx | deltachat-ios/Controller/QrPageController.swift |
| QR-004 | Show own QR code | components/dialogs/QrCode.tsx | deltachat-ios/Controller/QrViewController.swift |
| QR-004.1 | Copy invite link | components/dialogs/QrCode.tsx | deltachat-ios/Controller/QrViewController.swift |
| QR-004.2 | Share invite link | components/dialogs/QrCode.tsx | deltachat-ios/Controller/QrViewController.swift |
| QR-004.3 | Copy QR image to clipboard | components/dialogs/QrCode.tsx; QrCodeCopyConfirmationDialog.tsx | deltachat-ios/Controller/QrViewController.swift |
| QR-005 | Secure-join protocol | hooks/useSecureJoin.ts; hooks/useProcessQr.ts | deltachat-ios/Controller/QrPageController.swift; Coordinator/AppCoordinator.swift |
| QR-006 | Group / channel join QR | components/dialogs/QrCode.tsx; components/dialogs/ViewGroup.tsx | deltachat-ios/Controller/QrViewController.swift |
| QR-007 | Withdraw QR invite | hooks/useProcessQr.ts | deltachat-ios/Controller/QrViewController.swift |
| QR-008 | Revive QR invite | hooks/useProcessQr.ts | deltachat-ios/Controller/QrViewController.swift |
| QR-009 | QR URI-scheme processing | hooks/useProcessQr.ts | deltachat-ios/Coordinator/AppCoordinator.swift; DC/DcContext.swift |
| QR-010 | Fingerprint-mismatch warning | hooks/useProcessQr.ts; components/dialogs/EncryptionInfo.tsx | deltachat-ios/Controller/QrPageController.swift; Coordinator/AppCoordinator.swift |
| QR-011 | Unknown-content fallback | hooks/useProcessQr.ts | deltachat-ios/Controller/QrPageController.swift |
| QR-012 | Tabbed scan/show QR UI | components/dialogs/QrCode.tsx | deltachat-ios/Controller/QrPageController.swift |

## EPHEMERAL — Disappearing Messages & Auto-Delete

| ID | Feature | deltachat-desktop | deltachat-ios |
|----|---------|-------------------|---------------|
| EPHEMERAL-001 | Per-chat disappearing-message timer | components/dialogs/DisappearingMessages.tsx | deltachat-ios/Controller/EphemeralMessagesViewController.swift |
| EPHEMERAL-001.1 | Timer-change system messages | components/message/SystemMessage.tsx | deltachat-ios/Chat/Views/Cells/InfoMessageCell.swift |
| EPHEMERAL-002 | Auto-delete from device | components/Settings/Autodelete.tsx | deltachat-ios/Controller/Settings/ChatsAndMediaViewController.swift |
| EPHEMERAL-003 | Auto-delete from server | components/Settings/Autodelete.tsx | deltachat-ios/Controller/Settings/ChatsAndMediaViewController.swift |
| EPHEMERAL-004 | Deletion-count confirmation | components/Settings/Autodelete.tsx | deltachat-ios/Controller/Settings/ChatsAndMediaViewController.swift |

## MEDIA — Media, Gallery & Viewers

| ID | Feature | deltachat-desktop | deltachat-ios |
|----|---------|-------------------|---------------|
| MEDIA-001 | Per-chat gallery | components/Gallery.tsx | deltachat-ios/Controller/GalleryViewController.swift |
| MEDIA-002 | All-media browser | components/Gallery.tsx | deltachat-ios/Controller/AllMediaViewController.swift |
| MEDIA-002.1 | Global (all-chats) media view | components/Gallery.tsx | deltachat-ios/Controller/AllMediaViewController.swift |
| MEDIA-003 | Files / documents browser | components/Gallery.tsx; components/attachment/galleryAttachment.tsx | deltachat-ios/Controller/FilesViewController.swift |
| MEDIA-004 | Fullscreen media viewer | components/dialogs/FullscreenMedia.tsx | deltachat-ios/Controller/PreviewController.swift |
| MEDIA-004.1 | Image zoom / pan | components/dialogs/FullscreenMedia.tsx | deltachat-ios/Controller/PreviewController.swift |
| MEDIA-004.2 | Prev/next media navigation | components/dialogs/FullscreenMedia.tsx | deltachat-ios/Controller/PreviewController.swift; GalleryViewController.swift |
| MEDIA-005 | Audio / video playback | components/dialogs/FullscreenMedia.tsx; components/AudioPlayer/index.tsx | deltachat-ios/Chat/AudioController.swift; Controller/PreviewController.swift |
| MEDIA-006 | Voice-message playback | components/AudioPlayer/index.tsx; components/message/Message.tsx | deltachat-ios/Chat/AudioController.swift; Chat/Views/AudioPlayerView.swift |
| MEDIA-007 | Global voice-message player | components/GlobalVoiceMessagePlayer/GlobalVoiceMessagePlayer.tsx | — |
| MEDIA-008 | Voice-message recorder | components/AudioRecorder/AudioRecorder.tsx | deltachat-ios/Controller/AudioRecorderController.swift |
| MEDIA-009 | Image cropper | components/ImageCropper/index.tsx | deltachat-ios/Helper/MediaPicker.swift |
| MEDIA-010 | Open / save / export attachment | components/message/messageFunctions.ts; components/dialogs/FullscreenMedia.tsx | deltachat-ios/Controller/PreviewController.swift; FilesViewController.swift |
| MEDIA-011 | Gallery date header on scroll | components/Gallery.tsx | deltachat-ios/Controller/GalleryViewController.swift |
| MEDIA-012 | Gallery item context menu | components/attachment/galleryAttachment.tsx; components/Gallery.tsx | deltachat-ios/Controller/GalleryViewController.swift; FilesViewController.swift |
| MEDIA-013 | Fullscreen avatar view | components/dialogs/FullscreenAvatar.tsx | deltachat-ios/Controller/ProfileViewController.swift |
| MEDIA-014 | Drag image out of app | components/message/Message.tsx; system-integration/index.ts | deltachat-ios/Helper/ChatDropInteraction.swift |
| MEDIA-015 | Gallery aspect-ratio option | components/Gallery.tsx | — |

## WEBXDC — Webxdc Apps

| ID | Feature | deltachat-desktop | deltachat-ios |
|----|---------|-------------------|---------------|
| WEBXDC-001 | Run webxdc apps | system-integration/webxdc.ts; packages/target-electron/src/deltachat/webxdc.ts | deltachat-ios/Controller/WebxdcViewController.swift |
| WEBXDC-002 | Webxdc message bubble | components/message/Message.tsx | deltachat-ios/Chat/Views/Cells/WebxdcCell.swift |
| WEBXDC-003 | Webxdc status updates | hooks/useWebxdcMessageSent.ts; packages/target-electron/src/deltachat/webxdc.ts | deltachat-ios/Controller/WebxdcViewController.swift |
| WEBXDC-004 | Webxdc realtime channels | packages/target-electron/src/deltachat/webxdc.ts | deltachat-ios/Controller/WebxdcViewController.swift |
| WEBXDC-005 | Send webxdc to a chat | components/dialogs/WebxdcSendToChat/; components/AppPicker/index.tsx | deltachat-ios/Chat/Apps/AppPickerViewController.swift |
| WEBXDC-006 | Webxdc app picker | components/AppPicker/index.tsx | deltachat-ios/Chat/Apps/AppPickerViewController.swift; RecentWebxdcAppsViewController.swift |
| WEBXDC-007 | Webxdc app store | components/AppPicker/index.tsx | deltachat-ios/Chat/Apps/WebxdcStoreViewController.swift |
| WEBXDC-007.1 | Configurable store URL | — | deltachat-ios/Controller/Settings/AdvancedViewController.swift |
| WEBXDC-008 | Recently-used webxdc apps | components/AppPicker/index.tsx | deltachat-ios/Chat/Apps/RecentWebxdcAppsViewController.swift |
| WEBXDC-009 | Webxdc info / metadata | components/message/Message.tsx; components/dialogs/WebxdcSendToChat/ | deltachat-ios/Controller/WebxdcViewController.swift |
| WEBXDC-009.1 | Source-code link | components/message/Message.tsx | deltachat-ios/Controller/WebxdcViewController.swift |
| WEBXDC-010 | Webxdc info messages | components/message/SystemMessage.tsx | deltachat-ios/Helper/NotificationManager.swift; Controller/WebxdcViewController.swift |
| WEBXDC-011 | Webxdc `sendToChat` | components/dialogs/WebxdcSendToChat/; system-integration/webxdc.ts | deltachat-ios/Controller/WebxdcViewController.swift |
| WEBXDC-012 | Webxdc `importFiles` | system-integration/webxdc.ts; packages/target-electron/src/deltachat/webxdc.ts | deltachat-ios/Controller/WebxdcViewController.swift |
| WEBXDC-013 | Webxdc notifications | system-integration/notifications.ts; packages/target-electron/src/deltachat/webxdc.ts | deltachat-ios/Helper/NotificationManager.swift |
| WEBXDC-014 | Webxdc instance lifecycle cleanup | packages/target-electron/src/deltachat/webxdc.ts | deltachat-ios/DC/DcContext.swift |
| WEBXDC-015 | Webxdc devtools | packages/target-electron/src/deltachat/webxdc.ts; components/Settings/ExperimentalFeatures.tsx | — |
| WEBXDC-016 | Webxdc → home-screen widget | — | deltachat-ios/Extensions/UserDefaults+Widgets.swift |
| WEBXDC-017 | Maps webxdc / location map | components/AppPicker/index.tsx | deltachat-ios/Controller/MapViewController.swift; WebxdcViewController.swift |

## CALL — Calls

| ID | Feature | deltachat-desktop | deltachat-ios |
|----|---------|-------------------|---------------|
| CALL-001 | Audio & video calls (1:1) | packages/target-electron/src/windows/video-call.ts; components/message/Message.tsx → CallIconButton | deltachat-ios/Calls/CallManager.swift; CallViewController.swift |
| CALL-002 | Outgoing call | packages/target-electron/src/windows/video-call.ts → startOutgoingVideoCall | deltachat-ios/Calls/CallManager.swift |
| CALL-003 | Incoming call handling | packages/target-electron/src/windows/video-call.ts | deltachat-ios/Calls/CallManager.swift |
| CALL-003.1 | Answer-elsewhere handling | packages/target-electron/src/windows/video-call.ts | deltachat-ios/Calls/CallManager.swift |
| CALL-004 | In-call controls | packages/target-electron/static/calls-webapp-preload.js | deltachat-ios/Calls/CallViewController.swift; CallUIToggleButton.swift |
| CALL-005 | CallKit / system call UI | — | deltachat-ios/Calls/CallManager.swift |
| CALL-006 | VoIP push | — | deltachat-ios/Calls/VoIPPushManager.swift |
| CALL-007 | Picture-in-Picture | — | deltachat-ios/Calls/PiPVideoView.swift; PiPFrameProcessor.swift |
| CALL-008 | Dedicated call window/UI | packages/target-electron/src/windows/video-call.ts | deltachat-ios/Calls/CallWindow.swift; CallViewController.swift |
| CALL-009 | ICE / TURN servers | packages/target-electron/src/windows/video-call.ts → iceServers | deltachat-ios/Calls/CallViewController.swift; WebRTC+Extensions.swift |
| CALL-010 | Call state in message bubble | components/message/Message.tsx → CallIconButton | deltachat-ios/Chat/Views/Cells/BaseMessageCell.swift; DC/DcMsg.swift |
| CALL-011 | Calls enable/disable setting | components/Settings/Notifications.tsx (who_can_call_me) | deltachat-ios/Controller/Settings/NotificationsViewController.swift |
| CALL-012 | Ringtone | packages/target-electron/src/windows/video-call.ts | deltachat-ios/Calls/CallViewController.swift |
| CALL-013 | Camera-on/off call start | packages/target-electron/src/windows/video-call.ts | deltachat-ios/Calls/CallManager.swift; CallViewController.swift |

## NOTIF — Notifications

| ID | Feature | deltachat-desktop | deltachat-ios |
|----|---------|-------------------|---------------|
| NOTIF-001 | Global notifications toggle | components/Settings/Notifications.tsx | deltachat-ios/Controller/Settings/NotificationsViewController.swift |
| NOTIF-002 | System (OS) notifications | system-integration/notifications.ts; packages/target-electron/src/notifications.ts | deltachat-ios/Helper/NotificationManager.swift; DcNotificationService/NotificationService.swift |
| NOTIF-003 | Per-chat mute with durations | components/dialogs/MuteChat.tsx | deltachat-ios/Helper/MuteDialog.swift; Controller/ChatListViewController.swift |
| NOTIF-004 | Mention notifications | system-integration/notifications.ts; components/Settings/Notifications.tsx | deltachat-ios/Controller/Settings/NotificationsViewController.swift; Helper/NotificationManager.swift |
| NOTIF-005 | Call notifications toggle | components/Settings/Notifications.tsx | deltachat-ios/Controller/Settings/NotificationsViewController.swift → callsCell |
| NOTIF-006 | Reaction notifications | system-integration/notifications.ts | deltachat-ios/Helper/NotificationManager.swift; DcNotificationService/NotificationService.swift |
| NOTIF-007 | Webxdc notifications | system-integration/notifications.ts | deltachat-ios/Helper/NotificationManager.swift; DcNotificationService/NotificationService.swift |
| NOTIF-008 | Notification grouping / threading | packages/target-electron/src/notifications.ts | DcNotificationService/NotificationService.swift; deltachat-ios/Helper/NotificationManager.swift |
| NOTIF-009 | App badge / unread counter | system-integration/badge-counter.ts | deltachat-ios/Helper/NotificationManager.swift → updateBadgeCounters |
| NOTIF-010 | Push notifications | — | deltachat-ios/AppDelegate.swift → didRegisterForRemoteNotifications |
| NOTIF-011 | Notification Service Extension | — | DcNotificationService/NotificationService.swift |
| NOTIF-011.1 | Silent badge-only notification | — | DcNotificationService/NotificationService.swift → silentNotification |
| NOTIF-011.2 | Remote notification clearing | system-integration/notifications.ts; stores/accountNotifications.ts | deltachat-ios/Helper/NotificationManager.swift; DcNotificationService/NotificationService.swift |
| NOTIF-012 | Notification content privacy | components/Settings/Notifications.tsx | DcNotificationService/NotificationService.swift → silentNotification |
| NOTIF-013 | Connectivity toast / banner | components/ConnectivityToast.tsx | deltachat-ios/Controller/ChatListViewController.swift; ConnectivityViewController.swift |
| NOTIF-014 | In-app sound for open chat | hooks/useMessageSentNotifier.ts; components/Settings/Notifications.tsx | deltachat-ios/Chat/ChatViewController.swift |
| NOTIF-015 | Notification-click navigation | system-integration/notifications.ts; packages/target-electron/src/notifications.ts | deltachat-ios/AppDelegate.swift → userNotificationCenter didReceive |
| NOTIF-016 | Notification health diagnostics | components/Settings/Notifications.tsx | deltachat-ios/Controller/Settings/NotificationsViewController.swift → updateNotificationWarning |
| NOTIF-017 | Notify-token in debug log | — | deltachat-ios/Controller/LogViewController.swift; AppDelegate.swift |

## SEARCH — Search

| ID | Feature | deltachat-desktop | deltachat-ios |
|----|---------|-------------------|---------------|
| SEARCH-001 | Global search | components/chat/ChatList.tsx; components/SearchInput/SearchInputButton.tsx | deltachat-ios/Controller/ChatListViewController.swift; ViewModel/ChatListViewModel.swift |
| SEARCH-001.1 | Search-term highlighting | components/chat/ChatListItem.tsx; ChatListHelpers.tsx | deltachat-ios/ViewModel/ChatListViewModel.swift; ContactCellViewModel.swift |
| SEARCH-002 | In-chat message search | components/chat/ChatList.tsx; ChatListHelpers.tsx | deltachat-ios/Chat/ChatViewController.swift; Chat/Views/ChatSearchAccessoryBar.swift |
| SEARCH-003 | Contact / member search | components/dialogs/AddMember/AddMemberInnerDialog.tsx; CreateChat/index.tsx | deltachat-ios/Controller/NewChatViewController.swift; AddGroupMembersViewController.swift |
| SEARCH-004 | Gallery file search | components/Gallery.tsx | — |
| SEARCH-005 | App-store search | components/AppPicker/index.tsx | deltachat-ios/Chat/Apps/WebxdcStoreViewController.swift |
| SEARCH-006 | Help-page search | packages/target-electron/src/windows/help.ts | deltachat-ios/Controller/HelpViewController.swift |
| SEARCH-007 | Empty / no-result states | components/chat/ChatList.tsx; components/Gallery.tsx | deltachat-ios/Controller/ChatListViewController.swift; Chat/Apps/WebxdcStoreViewController.swift |

## BACKUP — Backup & Multi-Device

| ID | Feature | deltachat-desktop | deltachat-ios |
|----|---------|-------------------|---------------|
| BACKUP-001 | Backup export to file | components/Settings/Backup.tsx | deltachat-ios/Controller/Settings/ChatsAndMediaViewController.swift |
| BACKUP-002 | Backup import from file | components/screens/WelcomeScreen/ImportBackupProgressDialog.tsx | deltachat-ios/Controller/ProfileSwitchViewController.swift; AppDelegate.swift |
| BACKUP-003 | Backup transfer over local network | components/dialogs/SetupMultiDevice/ | deltachat-ios/Controller/BackupTransferViewController.swift |
| BACKUP-003.1 | Transfer sender (provide backup) | components/dialogs/SetupMultiDevice/SendBackupDialog.tsx | deltachat-ios/Controller/BackupTransferViewController.swift |
| BACKUP-003.2 | Transfer receiver (scan QR) | components/dialogs/SetupMultiDevice/ReceiveBackupDialog.tsx | deltachat-ios/Controller/QrCodeReaderController.swift; Helper/RelayHelper.swift |
| BACKUP-003.3 | Copy transfer QR to clipboard | components/dialogs/SetupMultiDevice/SendBackupDialog.tsx | deltachat-ios/Controller/BackupTransferViewController.swift |
| BACKUP-003.4 | Transfer troubleshooting guidance | components/dialogs/SetupMultiDevice/SendBackupDialog.tsx | deltachat-ios/Controller/BackupTransferViewController.swift |
| BACKUP-004 | Multi-device message sync | components/Settings/Advanced.tsx (bcc_self) | deltachat-ios/Controller/Settings/SettingsViewController.swift → bcc_self |
| BACKUP-005 | "Backup too new" guard | hooks/useProcessQr.ts; components/dialogs/SetupMultiDevice/ReceiveBackupDialog.tsx | deltachat-ios/Controller/ProfileSwitchViewController.swift |

## SETTINGS — Settings & Appearance

| ID | Feature | deltachat-desktop | deltachat-ios |
|----|---------|-------------------|---------------|
| SETTINGS-001 | Settings screen with sections | components/Settings/Settings.tsx | deltachat-ios/Controller/Settings/SettingsViewController.swift |
| SETTINGS-002 | Profile settings | components/Settings/Profile.tsx; components/dialogs/EditProfileDialog/index.tsx | deltachat-ios/Controller/Settings/SelfProfileViewController.swift |
| SETTINGS-003 | Light / dark / system theme | components/Settings/Appearance.tsx; ThemeManager.tsx | — |
| SETTINGS-004 | Custom themes | components/Settings/Appearance.tsx; packages/target-electron/src/themes.ts | — |
| SETTINGS-005 | Chat background / wallpaper | components/Settings/Appearance.tsx | deltachat-ios/Controller/Settings/WallpaperViewController.swift |
| SETTINGS-006 | System-UI font option | components/Settings/Appearance.tsx | — |
| SETTINGS-007 | UI zoom | hooks/useZoomKeyboardShortcuts.ts; components/Settings/Appearance.tsx | — |
| SETTINGS-008 | Language selection | components/Settings/Appearance.tsx; contexts/I18nContext.tsx | deltachat-ios/Controller/Settings/SettingsViewController.swift |
| SETTINGS-009 | Outgoing media quality | components/Settings/OutgoingMediaQuality.tsx | deltachat-ios/Controller/Settings/MediaQualityViewController.swift |
| SETTINGS-010 | Download-on-demand size limit | components/Settings/DownloadOnDemand.tsx | deltachat-ios/Controller/Settings/DownloadOnDemandViewController.swift |
| SETTINGS-011 | Read receipts toggle | components/Settings/ChatsAndMedia.tsx | deltachat-ios/Controller/Settings/ChatsAndMediaViewController.swift |
| SETTINGS-012 | Blocked-contacts management | components/dialogs/UnblockContacts.tsx | deltachat-ios/Controller/Settings/BlockedContactsViewController.swift |
| SETTINGS-013 | Auto-delete settings | components/Settings/Autodelete.tsx | deltachat-ios/Controller/Settings/AutodelOptionsViewController.swift |
| SETTINGS-014 | Multi-device ("BCC self") toggle | components/Settings/Advanced.tsx | deltachat-ios/Controller/Settings/SettingsViewController.swift → bcc_self |
| SETTINGS-015 | "Show classic emails" mode | components/Settings/ShowClassicEmail.tsx | deltachat-ios/Controller/Settings/SettingsViewController.swift → show_emails |
| SETTINGS-016 | Enter-key-sends toggle | components/Settings/ChatsAndMedia.tsx | — |
| SETTINGS-017 | HTML-email remote-content settings | components/Settings/Advanced.tsx | deltachat-ios/Controller/FullMessageViewController.swift (no settings VC) |
| SETTINGS-018 | Tray-icon toggle | components/Settings/Advanced.tsx | — |
| SETTINGS-019 | Autostart / launch-on-login | components/Settings/Advanced.tsx | — |
| SETTINGS-020 | App version display | components/dialogs/About/index.tsx; components/Settings/Settings.tsx | deltachat-ios/Controller/Settings/SettingsViewController.swift |
| SETTINGS-021 | Donate link | components/Settings/Settings.tsx | deltachat-ios/Controller/Settings/SettingsViewController.swift |
| SETTINGS-022 | Window-bounds persistence | packages/target-electron/src/windows/main.ts | — |

## INTEGRATION — OS Integrations

| ID | Feature | deltachat-desktop | deltachat-ios |
|----|---------|-------------------|---------------|
| INTEGRATION-001 | Receive shared content from OS | packages/target-electron/src/index.ts; system-integration/index.ts | DcShare/Controller/ShareViewController.swift |
| INTEGRATION-001.1 | Direct-share target | — | deltachat-ios/ViewModel/ChatListViewModel.swift; Helper/Utils.swift |
| INTEGRATION-002 | URI-scheme handling | packages/target-electron/src/index.ts; hooks/useProcessQr.ts | deltachat-ios/AppDelegate.swift; Helper/RelayHelper.swift |
| INTEGRATION-003 | Universal / deep links | packages/target-electron/src/index.ts | deltachat-ios/AppDelegate.swift; deltachat-ios.entitlements |
| INTEGRATION-004 | mailto handling | hooks/useOpenMailtoLink.ts; components/dialogs/MailtoDialog/ | deltachat-ios/AppDelegate.swift; Helper/RelayHelper.swift |
| INTEGRATION-005 | External-link safety | hooks/useOpenLinkSafely.ts | deltachat-ios/Helper/Utils.swift |
| INTEGRATION-006 | Single-instance / instance reuse | packages/target-electron/src/index.ts | — |
| INTEGRATION-007 | Notification-click handling | system-integration/notifications.ts; packages/target-electron/src/notifications.ts | deltachat-ios/AppDelegate.swift → userNotificationCenter didReceive |
| INTEGRATION-008 | Drag-and-drop | components/composer/Composer.tsx; components/message/Message.tsx | deltachat-ios/Helper/ChatDropInteraction.swift |
| INTEGRATION-009 | Spellcheck | packages/target-electron/src/index.ts | — |
| INTEGRATION-010 | Native menu bar | packages/target-electron/src/menu.ts | — |
| INTEGRATION-011 | System tray | packages/target-electron/src/tray.ts | — |
| INTEGRATION-012 | Minimize to tray | packages/target-electron/src/tray.ts; windows/main.ts | — |
| INTEGRATION-013 | Autostart / launch-on-login | packages/target-electron/src/index.ts | — |
| INTEGRATION-014 | Multi-window | packages/target-electron/src/windows/ | — |
| INTEGRATION-015 | Content protection / screenshot block | packages/target-electron/src/content-protection.ts | — |
| INTEGRATION-016 | Media-access permissions | packages/target-electron/src/index.ts | deltachat-ios/Helper/MediaPicker.swift; Info.plist |
| INTEGRATION-017 | Cross-platform desktop targets | packages/target-electron/, target-tauri/, target-browser/ | — |
| INTEGRATION-018 | macOS frameless title-bar handling | packages/target-electron/src/windows/main.ts | — |
| INTEGRATION-019 | Always-on-top window | packages/target-electron/src/windows/main.ts | — |
| INTEGRATION-020 | Home-screen widget | — | DcWidget/DcWidget.swift; DcWidget/WidgetProvider.swift |
| INTEGRATION-021 | App Clip | — | DcAppClip/AppClipApp.swift |
| INTEGRATION-022 | Files-app integration | — | deltachat-ios/Controller/Settings/ChatsAndMediaViewController.swift; Info.plist |
| INTEGRATION-023 | iCloud key-value store | — | deltachat-ios/AppDelegate.swift; deltachat-ios.entitlements |
| INTEGRATION-024 | Siri / Intents donation | — | deltachat-ios/Helper/Utils.swift; ViewModel/ChatListViewModel.swift |
| INTEGRATION-025 | App Group + shared keychain | — | deltachat-ios/deltachat-ios.entitlements; DcCore/DcCore/Helper/DcUtils.swift |

## L10N — Localization & Accessibility

| ID | Feature | deltachat-desktop | deltachat-ios |
|----|---------|-------------------|---------------|
| L10N-001 | Multi-language localization | contexts/I18nContext.tsx; packages/target-electron/src/load-translations.ts; _locales/ | deltachat-ios/*.lproj/ |
| L10N-002 | RTL layout support | contexts/I18nContext.tsx; components/composer/ComposerMessageInput.tsx | deltachat-ios/*.lproj/ (UIKit RTL via locale) |
| L10N-003 | Core stock-string localization | stockStrings.ts | DcCore/DcCore/Helper/DcUtils.swift |
| L10N-004 | Dynamic font scaling | components/Settings/Appearance.tsx | deltachat-ios/Chat/Views/Cells/BaseMessageCell.swift (app-wide UIFontMetrics) |
| L10N-005 | Screen-reader / accessibility | contexts/RovingTabindex.tsx | deltachat-ios/ (app-wide accessibilityLabel) |
| L10N-006 | Accessibility-aware behaviors | hooks/useMessageSentNotifier.ts | deltachat-ios/Chat/ChatViewController.swift |
| L10N-007 | Keyboard-layout / IME-aware shortcuts | keybindings.ts; contexts/KeybindingsContext.tsx | — |
| L10N-008 | Localized bundled help | packages/target-electron/src/windows/help.ts; getLocaleDirectory.ts | deltachat-ios/Controller/HelpViewController.swift |
| L10N-009 | High-contrast mode | — | — |
| L10N-010 | Orientation support | — | deltachat-ios/Info.plist (UISupportedInterfaceOrientations) |

## DEV — Developer, Experimental & Debug

| ID | Feature | deltachat-desktop | deltachat-ios |
|----|---------|-------------------|---------------|
| DEV-001 | Log viewer | components/dialogs/Log/index.tsx | deltachat-ios/Controller/LogViewController.swift |
| DEV-002 | Log file / folder access | components/dialogs/Log/index.tsx; packages/target-electron/src/index.ts | deltachat-ios/Controller/LogViewController.swift; Settings/AdvancedViewController.swift |
| DEV-003 | Experimental-features panel | components/Settings/ExperimentalFeatures.tsx | deltachat-ios/Controller/Settings/AdvancedViewController.swift |
| DEV-004 | About dialog | components/dialogs/About/index.tsx | deltachat-ios/Controller/Settings/SettingsViewController.swift |
| DEV-005 | Storage-usage report | components/dialogs/Log/index.tsx | deltachat-ios/Controller/LogViewController.swift → usageReport |
| DEV-006 | On-demand location streaming | stores/locations.ts; components/Settings/ExperimentalFeatures.tsx | deltachat-ios/Helper/LocationManager.swift; Settings/AdvancedViewController.swift |
| DEV-007 | Content protection toggle | packages/target-electron/src/content-protection.ts; components/Settings/ExperimentalFeatures.tsx | — |
| DEV-008 | Webxdc developer options | components/Settings/ExperimentalFeatures.tsx; packages/target-electron/src/deltachat/webxdc.ts | deltachat-ios/Controller/Settings/AdvancedViewController.swift |
| DEV-009 | Encrypted-accounts experiment | — | deltachat-ios/Controller/ProfileSwitchViewController.swift |
| DEV-010 | Dev mode | debug-tools.ts; packages/target-electron/src/application-config.ts | — |
| DEV-011 | Experimental JS/RPC console | experimental.ts; debug-tools.ts | — |
| DEV-012 | JSON-RPC call counter / profiling | backend-com.ts | — |
| DEV-013 | CLI flags | packages/target-electron/src/index.ts | — |
| DEV-014 | Bundled offline help | packages/target-electron/src/windows/help.ts | deltachat-ios/Controller/HelpViewController.swift |
| DEV-015 | NSE debug ring buffer | — | DcNotificationService/NotificationService.swift; deltachat-ios/AppDelegate.swift |
| DEV-016 | Keyboard-shortcut system | keybindings.ts; hooks/useKeyBindingAction.ts | — |
| DEV-016.1 | Keyboard-shortcut cheat sheet | components/dialogs/KeybindingCheatSheet.tsx; components/ShortcutMenu/ | — |
| DEV-017 | Browser build target | packages/target-browser/ | — |
| DEV-018 | Device-owner auth gate | — | deltachat-ios/Helper/Utils.swift → authenticate (LAContext) |

---

## Maintenance

- One row per `SPEC.md` ID, in the same order — keep in lock-step.
- Paths are file-level by design. When a reference checkout updates, files survive renames
  better than line numbers; re-scan a domain if a path 404s.
- `qxp-desktop-status.md` omits WEBXDC and CALL (out of qxp scope); this map keeps them —
  it indexes the reference apps, which do implement them.
- Regenerate via a source scan when bumping the `references/` checkouts.
