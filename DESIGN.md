# Implementation notes

The hook forwards input and posts coordinates to the owning thread. The message pump serializes gestures, hotkeys, timers and CLI requests. The shell module resolves the desktop afresh and checks its process. Settings controls exist only while open.

## Prior art

Reviewed as references, all MIT. No source was imported.

- [DeskHider](https://github.com/iandiv/DeskHider) counts presses over a short interval and uses WinHide/WinShow. Simple, but its fixed timing ignores the user's double-click interval.
- [HideMyIcon](https://github.com/bceenaeiklmr/HideMyIcon) periodically adjusts transparency. Smooth transitions are possible, but alpha alone does not establish hidden hit targets.
- [DesktopIconToggle](https://github.com/KONEWS/DesktopIconToggle) separates shell discovery and ShowWindow calls from a WPF UI. We use a native window and asynchronous visibility requests to avoid waiting indefinitely on Explorer.

## Shell choices

[IFolderView2::SetCurrentFolderFlags](https://learn.microsoft.com/windows/win32/api/shobjidl_core/nf-shobjidl_core-ifolderview2-setcurrentfolderflags) requires FVO_CUSTOMPOSITION on modern Windows. Changing folder flags or toggling private command 0x7402 risks altering user preferences. [ShowWindowAsync](https://learn.microsoft.com/windows/win32/api/winuser/nf-winuser-showwindowasync) targets only the discovered child list. Its hierarchy is an implementation detail and may change.

[SetLayeredWindowAttributes](https://learn.microsoft.com/windows/win32/api/winuser/nf-winuser-setlayeredwindowattributes) applies to a whole window. The optional effect targets only the list, skips an existing layered style and removes its temporary style after the transition. This cannot guarantee per-glyph isolation. The host, wallpaper and taskbar are never animation targets. No screenshots, foreign-process memory or DLL injection are used.
