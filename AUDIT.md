# WinFerris 0.13.0 readiness audit

**Recommendation:** use companion mode. Keep Explorer as the sign-in shell on a daily-use account. This is a functional review of the source and local release tests, limited to one Windows 11 setup.

## What exists

| Area | Implemented | Remaining limits |
| --- | --- | --- |
| [Taskbar](src/dock.rs) and [Start](src/ui.rs) | Full-width or floating layout, monitors, compact labels, live windows, pin import, search, Win+X-style menu, quick settings and appearance controls | No reserved work area. Grouping and pin order are approximate. App menus cover selected tasks. Standalone Start reads a cached layout. |
| [Files](src/filemenu.rs) | Folder titles and icons, navigation, selection, file actions, type-specific menus, native extended menu | Check drag and drop, multi-selection, large transfers, network locations and conflicts before claiming Explorer parity. |
| [Shell integration](src/shellwin.rs) and [Properties](src/properties.rs) | IShellWindows registration for selected locations, one-item reveal, themed native property sheets | Direct explorer.exe launches bypass the adapter. Custom extension controls can keep their colors. Third-party tabs require individual testing. |
| [Task Manager](src/manager.rs) | Processes, Performance, App history, Startup apps, Users, Details, Services, row actions, Efficiency mode and hardware graphs | Per-process disk/network needs the optional elevated ETW helper. Impact is estimated from existing reports. History is session-local. Test service and startup writes on disposable entries. |
| [Tray](src/tray.rs) and [notifications](src/notifications.rs) | Standalone icon callbacks, balloons, in-memory history and optional Windows toast listener | The tray protocol is version-sensitive. Toast access needs package identity and user permission. The ordinary installer alone cannot provide it. |
| [Desktops](src/spaces.rs) and [shortcuts](src/keys.rs) | Window groups, move, pin, switch, restore, Win and Win+E | Desktops use window visibility. Elevated windows may remain visible. Check recovery after a crash. |
| [Startup](src/inventory.rs) and [installer](installer/Setup.cs) | Per-user opt-in, supervisor, recovery command, enabled Run and Startup folder subset | Startup inventory is broader than automatic launch. RunOnce and packaged tasks are outside the launcher. Windows handles scheduled tasks and services. Setup blocks shell replacement on Home. |

## Evidence from the local release

- Formatting and Clippy passed. 32 regular tests passed. Six opt-in unit tests were skipped. The separate [standalone test](tests/shell.rs) passed on an inactive desktop. It covered tray callbacks, a notification, desktop switching, frame geometry, resize, a 24-entry native menu with two Git entries, six property tabs, and Downloads → This PC → Downloads.
- On the active desktop, place a black/white split behind an empty area of Files and reverse it between samples. Check the center and both sides after launch, navigation, Back, focus loss and reactivation. Before the fix the red channel was flat at 82. Afterward it ranged from 53 to 141 with intermediate values around the boundary in all five states. This manual regression check is outside CI. Task Manager shares the activation handler but was not sampled separately.
- Check the top strip as well as client dimensions. A native title bar painted over the client on deactivation even when the dimensions matched. With borderless test windows, the original flash produced red values of 195–210 near the top. In the final Files run, 465 samples at fixed top-edge points showed no such bright band during navigation, deactivation or reactivation. The background flipped three times while inactive. This check can miss a flash between samples.
- Resize plus paint over 48 synthetic samples per window took 2.06 ms median / 2.83 ms p95 in Files and 3.78 ms / 6.94 ms in Task Manager. Rapid direction changes peaked at 8.18 ms and 25.12 ms respectively. These timings exclude display and physical input latency.
- Standard, identity and test-identity installers built and passed build-time verification. No sign-in policy was changed.

## Release gates

1. **Sign-in and recovery.** On a disposable supported account, install alongside Explorer, enable the shell, sign out and back in. Verify a single taskbar, no Explorer shell, startup entries exactly once, disabled entries skipped, tray callbacks and working hotkeys. Exercise UI crash recovery and check hidden windows return. Restore the policy with Setup, sign in again and verify Explorer persists through a second sign-in.
2. **Desktop compatibility.** Exercise maximized and full-screen apps, mixed DPI, monitor unplug, sleep and unlock. Compare physical fast drags against Explorer on the same display. Test the notification identity with permission granted and denied.
3. **Data and application compatibility.** Use disposable files, services and startup tasks to verify cancellation, access denied, undo or recovery and persistence. Test Show in folder from other apps, extension tabs and menus with Explorer absent.
