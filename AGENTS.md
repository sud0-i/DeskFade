# DeskFade
- Build on stable Rust for Windows x64. Keep one portable executable and an event-driven message pump.
- Keep parsing and state decisions safe. Isolate Win32 calls, validate the desktop host and release hooks, timers, handles and GDI resources on exit.
- Never touch desktop files, persist Explorer preferences or change startup without explicit user action. Forward input. Fail closed when the shell is ambiguous.
- Run cargo fmt --check, cargo clippy --locked --all-targets -- -D warnings, cargo test --locked and cargo build --release --locked.
- Use disposable windows for automated visibility tests. Ask before changing the real desktop or startup. Distinguish measured results from manual checks pending.
- Keep both READMEs and the example configuration in sync.
