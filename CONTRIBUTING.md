# Contributing to WinFerris

Start with the [Windows build instructions](README.md#build). Keep pull requests focused and describe how to reproduce the issue and verify the change.

```powershell
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo build --release --locked
.\target\release\winferris.exe --smoke
```

The smoke run opens real windows and exits after about 6.5 seconds. Check Start, the dock, Files and the affected menus manually. Confirm Explorer stays active and that Exit WinFerris closes the companion.

For UI bugs include your Windows build, display scale, theme and steps to reproduce. Crop screenshots and redact personal details. Never attach raw Start exports, shortcuts, traces or credentials.

Explain any new unsafe Win32 calls, resource ownership and privilege requirements. Keep monitoring optional. Contributions are licensed under GPL-3.0-only.
