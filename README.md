# WinRust

A Windows 11 companion shell by [ccjakje](https://github.com/ccjakje), written in Rust with Win32, Direct2D and DirectWrite.

**0.4.0 · experimental** &nbsp; [Build](#build) · [Controls](#controls) · [Windows pins](#windows-pins) · [Task Manager](#task-manager) · [Contributing](CONTRIBUTING.md)

WinRust runs alongside Explorer. It leaves the Windows taskbar, Start layout, theme and startup settings in place. No installer or theme patcher is required.

## Build

Use Windows 11 x64, stable Rust with the MSVC toolchain, and Visual Studio Build Tools with **Desktop development with C++** and a Windows SDK.

```powershell
git clone https://github.com/ccjakje/WinRust.git
cd WinRust
cargo build --release --locked
.\target\release\winrust.exe
```

Run it as a standard user. To exit, right-click the dock or clock and choose **Exit WinRust**. The red button only hides the current window.

## Controls

| Surface | What to do |
| --- | --- |
| Dock | Open Start, search, Task View or a pinned app. Scroll through overflow. Right-click for Files, Task Manager, refresh and exit. |
| Start | Type to search, press Enter to launch the first match or choose **All apps**. Recent paths stay in memory. |
| Files | Click a folder, double-click a file or type to filter. Backspace goes back with an empty filter. F5 reloads. |
| Context menu | Right-click an item or folder background. Choose a location, terminal or properties. Ctrl+C copies the path while the menu is open. |
| Clock | Open quick settings, adjust default output volume or send media keys. Connectivity and display links open Windows Settings. |
| Windows | Green minimizes, yellow expands or restores, red hides. Reopen Files from the dock menu. |

## Windows pins

WinRust reads the current user's layout at launch. Choose **Refresh Windows pins** after changing pins in Windows. No shortcut list is bundled.

- **Dock** reads local taskbar shortcuts and estimates their order from Explorer's Taskband data. Pins without a shortcut can be missing. Start, Search and Task View are fixed controls.
- **Start** runs the embedded [PowerShell script](src/start-layout.ps1) in the background without loading a profile. It reads a temporary Windows Start layout export, removes it and resolves app names through Get-StartApps. Folders are flattened. The first import can take several seconds.
- **All apps** includes user and shared Start menu shortcuts, packaged apps when available, and WinRust Task Manager. Shortcut search still works if PowerShell or layout export is blocked.
- **Icons** come from Windows and installed applications. WIC scales them with transparency. An app can supply its own opaque tile or low-resolution image. The standard File Explorer shortcut opens WinRust Files. The context menu can open the system Explorer.

## Task Manager

Right-click the dock or clock and select Task Manager. Type a process name or PID to filter and use F5 to refresh. Grouping by windows and executable paths is approximate. End task asks one visible window to close after confirmation.

- Performance shows the last 60 samples. Select a thumbnail to change the graph. CPU frequency is estimated from base frequency and a performance counter. Memory per process is the working set. GPU usage is the busiest engine. GPU numbering follows local counter discovery order. Disk shows busiest physical disk activity and combined throughput. Network shows busiest interface utilization and combined adapter throughput. Virtual adapters may count the same traffic more than once.
- For per-process disk and network data, select Disk & network details, then Enable per-process disk and network monitoring. If Windows requests administrator approval, it applies to a separate copy of the executable in monitoring mode. The UI remains unelevated. This real-time ETW helper counts disk bytes by issuing thread and TCP/UDP bytes by PID. No packet contents, file names or addresses are stored. Short-lived threads or buffered events can lead to missing or delayed samples. Dashes indicate missing data. Closing Task Manager stops the helper. No permanent service is installed.
- Efficiency mode asks for confirmation, then changes EcoQoS and priority on the selected process. Toggle it again to restore the previous policy in the same WinRust session. Changes can outlast WinRust. Protected processes, system processes, Explorer and WinRust itself are excluded.
- App history is temporary and measures CPU and available network data for observed foreground apps. Delete usage history clears only WinRust counters. Notifications and startup impact are unavailable.
- Users lists interactive sessions. Click a session to expand. Details shows available process metadata. Startup apps reads Run entries and startup folders, so some packaged apps may be missing. Services reads the Service Control Manager. Use Startup settings or Open Services to make changes.
- Settings can pause sampling and open the system Task Manager.

## Preview limits

The dock floats above normal windows on the primary display. It does not reserve desktop space or track all running windows. File operations are limited. Tray glyphs and quick settings highlights are illustrative. Blur, rounded corners and accent borders depend on Windows composition and theme settings.

## License

Copyright © 2026 [ccjakje](https://github.com/ccjakje), original author of WinRust.

[GNU GPL version 3 only](LICENSE). Keep copyright and license notices when redistributing. See the license for source distribution requirements. Windows and application icons are loaded locally and remain the property of their respective owners.
