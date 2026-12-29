<p align="center"><img src="assets/icon.png" width="80" alt=""></p>
<h1 align="center">DeskFade</h1>
<p align="center">Double-click the desktop to hide your icons. Double-click again to bring them back.</p>
<p align="center"><a href="https://github.com/sud0-i/DeskFade/releases/tag/v0.4.0">Download for Windows 11 x64</a> · <a href="README.ru.md">Русский</a> · <a href="https://github.com/sud0-i/DeskFade/actions/workflows/windows.yml">Windows CI</a></p>

<p align="center"><img src="assets/settings-light.png" width="43%" alt="Light settings"> &nbsp; <img src="assets/settings-dark.png" width="43%" alt="Dark settings"></p>

**0.4.0 is a prerelease.** To upgrade, quit DeskFade from Settings. Replace just the executable to keep your TOML file.

Portable desktop icon toggle for Windows 11 x64. Rust and Win32, no service, administrator access, network client or web runtime.

## Try it

Extract the release ZIP. Put deskfade.exe in a writable folder and launch it. Toggle with **Ctrl + Alt + D** or double-click empty desktop space. Launch again to open Settings. Save applies changes and rewrites deskfade.toml next to the executable. Quit restores the visibility observed at startup if DeskFade changed it. Closing Settings leaves the utility running.

## Commands

Use one argument per invocation. `--show`, `--hide`, `--toggle` and `--settings` start a resident instance if necessary. `--restore` requests the initial visibility and stays running. `--quit` restores and exits. Both are harmless when stopped. `--version` prints the version. Commands to an existing instance are asynchronous. Use a waiting shell or pipe output in PowerShell.

## Preferences

See [example](deskfade.example.toml). For a single key enter just the key in Shortcut or use `modifiers = []`. Keys include A–Z, digits and F1–F24 except F12. Separate Ctrl, Alt, Shift and Win with + in the window. A global single letter can interfere with typing. Disable hotkey and double_click independently.

idle_seconds sets the time icons stay visible after each reveal (0–86400 seconds). If already visible, the countdown starts at launch or when you change the interval. Keyboard and mouse input never postpone hiding, including during drags. Zero disables the timer. Legacy fade_ms is ignored and removed on save. hide_on_start, show_on_drag and tray default to false. Theme accepts system, light or dark. Language accepts system, ru or en. Startup is independent of TOML and only changed by saving a changed checkbox (current user's Run entry). Disable it before moving the EXE.

## Limitations

Explorer must expose its desktop list. For visible icons, both click positions must resolve to the list background through Microsoft Active Accessibility. Unknown or slow providers and wallpaper overlays can prevent a toggle. Optional drag reveal checks for an Explorer list item and a held left button. Some Explorer views or non-file items may behave differently. The actual drop payload is never read. Visibility changes are instant to avoid the reported Frame Rust restart with the former fade effect. Recovery after a crash is not guaranteed. Restart Explorer if the list stays hidden. See [validation](ROADMAP.md) and [design](DESIGN.md).

## Build

Rust stable x64 MSVC, Visual Studio C++ Build Tools and Windows SDK. Run `cargo build --release --locked`. The output is target/release/deskfade.exe. See [contributing](CONTRIBUTING.md). MIT license.
