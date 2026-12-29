# Implementation notes

The hook forwards input and posts coordinates to the owning thread. The message pump serializes gestures, hotkeys, timers and CLI requests. The shell module resolves the desktop afresh and checks its process. Settings controls exist only while open.

## Prior art

Reviewed as references, all MIT. No source was imported.

- [DeskHider](https://github.com/iandiv/DeskHider) counts presses over a short interval and uses WinHide/WinShow. Simple, but its fixed timing ignores the user's double-click interval.
- [HideMyIcon](https://github.com/bceenaeiklmr/HideMyIcon) periodically adjusts transparency. Smooth transitions are possible, but alpha alone does not establish hidden hit targets.
- [DesktopIconToggle](https://github.com/KONEWS/DesktopIconToggle) separates shell discovery and ShowWindow calls from a WPF UI. We use a native window and asynchronous visibility requests to avoid waiting indefinitely on Explorer.

## Shell choices

[IFolderView2::SetCurrentFolderFlags](https://learn.microsoft.com/windows/win32/api/shobjidl_core/nf-shobjidl_core-ifolderview2-setcurrentfolderflags) requires FVO_CUSTOMPOSITION on modern Windows. Changing folder flags or toggling private command 0x7402 risks altering user preferences. [ShowWindowAsync](https://learn.microsoft.com/windows/win32/api/winuser/nf-winuser-showwindowasync) targets only the discovered child list. Its hierarchy is an implementation detail and may change.

Version 0.3 uses instant visibility changes only. The previous fade changed the extended style of Explorer's list and was associated with Frame Rust restarts. No Explorer styles are edited by DeskFade. Legacy fade_ms values are accepted on import.

## Input and recovery in 0.4

[AccessibleObjectFromPoint](https://learn.microsoft.com/windows/win32/api/oleacc/nf-oleacc-accessibleobjectfrompoint) supplies an object and a child ID. The worker asks for [its role](https://learn.microsoft.com/windows/win32/api/oleacc/nf-oleacc-iaccessible-get_accrole). Both clicks on the visible list must return ROLE_SYSTEM_LIST with CHILDID_SELF. Hidden icons leave no accessible list surface, so revealing them uses the verified view or host. The helper accepts one request at a time. Responses after 400 ms are discarded. A stalled provider can prevent new probes until it returns, while CLI and hotkeys remain independent.

Drag reveal starts from a list item in a supported Explorer window. Only one movement notification is queued at once. The destination is checked against cached desktop handles, then validated again on entry. This filters text selections in other apps but cannot prove a file payload.

Visibility requests are asynchronous. A short-lived timer checks for acknowledgement and retries within a bounded window. A rapid reversal uses the requested state until Explorer catches up. Normal exit queues restoration. A crash or unresponsive Explorer can still leave icons hidden.

Run `cargo test --locked native_list_hit_test -- --ignored --nocapture` in an interactive Windows session to test MSAA on a temporary list. It does not change the desktop.
