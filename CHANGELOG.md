# Changelog

## 0.4.0 — Stability & Optimization (prerelease)

- Verify visible desktop clicks using MSAA roles on a worker thread. Ignore ambiguous or late results.
- Limit drag reveal to Explorer list items and coalesce pending movement messages.
- Confirm visibility changes on a bounded timer while the event loop continues processing input.
- Replace settings via a flushed sibling file and keep the original on replacement failure.
- Add a multi-size application icon, Windows version metadata and bilingual screenshots.

## 0.3.1

- Count down from each reveal independently of Windows input. Retain the idle_seconds key and ignore stale timer messages.
- Smooth switch, button and panel edges in settings with native GDI+.

## 0.3.0

- Removed the Explorer layered-window fade after a reported Frame Rust restart. Old fade_ms settings are accepted and ignored.
- Grouped settings, combined shortcut input, localized theme and language choices and updated light and dark styling.

## 0.2.0

- Switched from a private Explorer menu command to session-local list visibility.
- Added native bilingual settings, configurable shortcuts, CLI, optional tray, startup, drag reveal and experimental fade.
- Added bounded recovery, adaptive idle scheduling, locked dependencies and Windows quality checks.

## 0.1.0

- Initial double-click, Ctrl+Alt shortcut and idle timer prototype.
