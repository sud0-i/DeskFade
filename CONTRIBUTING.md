# Contributing

See AGENTS.md. Use stable Rust on Windows x64 with MSVC and the Windows SDK. Run the following in a clean checkout.

```powershell
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo build --release --locked
```

Include the Windows build, DPI, shell configuration and reproduction steps in bug reports. Redact personal paths. Test visibility changes in a disposable Windows session. Add regression tests and update both languages. Use semantic versions and focused commits.
