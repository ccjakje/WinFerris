# WinRust

A Windows 11 companion shell by [ccjakje](https://github.com/ccjakje), written in Rust with Win32, Direct2D and DirectWrite.

**0.5.0 · experimental** &nbsp; [Build](#build) · [Controls](#controls) · [Windows pins](#windows-pins) · [Task Manager](#task-manager) · [Contributing](CONTRIBUTING.md)

WinRust runs alongside Explorer. It leaves the Windows taskbar, Start layout, theme and startup settings in place. No installer or theme patcher is required.

## Build

Use Windows 11 x64, stable Rust with the MSVC toolchain, and Visual Studio Build Tools with **Desktop development with C++** and a Windows SDK.

```powershell
git clone https://github.com/ccjakje/WinRust.git
cd WinRust
cargo build --release --locked
.\target\release\winrust.exe
```

Run it as a standard user. To exit, right-click empty taskbar space or the clock and choose **Exit WinRust**. The red button only hides the current window.

## Controls

| Surface | What to do |
| --- | --- |
| Taskbar | Click to switch, restore or minimize. Click a group to pick a window. Middle-click to launch another instance where supported. Scroll for overflow. |
| Window list | The overlapping rectangles button lists open windows. Bypass the list by clicking a single running app. The far right edge toggles the desktop. |
| Start | Type to search, press Enter to launch the first match or choose **All apps**. Recent paths stay in memory. |
| Files | Click once to select a drive, folder or file. Double-click or press Enter to open. Sidebar links open immediately. Type to filter. Backspace goes back with an empty filter. F5 reloads. |
| Context menu | Right-click an item or folder background. Choose a location, terminal or properties. Ctrl+C copies the path. **Show more options** requests the Windows Shell context menu. |
| Clock | Open quick settings, adjust default output volume or send media keys. Connectivity and display links open Windows Settings. |
| Windows | Green minimizes, yellow expands or restores, red hides. Reopen Files from the dock menu. |

## Taskbar and appearance

Right-click empty taskbar space and choose **Appearance**. Click a row to cycle its value. Changes apply immediately and are stored in `%LOCALAPPDATA%\WinRust\dock.txt` with your local pin overrides.

| Setting | Default | Other options |
| --- | --- | --- |
| Taskbar | Full width | Floating with rounded corners |
| Height | 40 px | 34, 48 or 56 px |
| Glass opacity | 54% | 35% or 80% |
| Icons | Medium | Small or large, limited by bar height |
| Labels | Off | Window titles |
| Screens | All monitors | Primary only |

Visible application windows are grouped by executable. A short mark means running and a longer mark indicates focus. Right-click an application for launch, pin and window commands. Browser shortcuts cover Firefox, Edge, Chrome and Brave. Files lists common folders. These menus do not import arbitrary Jump Lists. **End task** can force a process to exit after confirmation. Unsaved work may be lost.

## Windows pins

WinRust reads the current user's layout at launch. It checks for shortcut and Start layout changes about every three seconds. Use **Refresh Windows pins** if a change is missed. WinRust pin overrides leave Windows pins untouched. No shortcut list is bundled.

- **Dock** reads local taskbar shortcuts and estimates their order from Explorer's Taskband data. Pins without a shortcut can be missing. Start, Search and Task View are fixed controls.
- **Start** runs the embedded [PowerShell script](src/start-layout.ps1) in the background without loading a profile. It reads a temporary Windows Start layout export, removes it and resolves app names through Get-StartApps. Folders are flattened. The first import can take several seconds.
- **All apps** includes user and shared Start menu shortcuts, packaged apps when available, and WinRust Task Manager. Shortcut search still works if PowerShell or layout export is blocked.
- **Icons** come from Windows and installed applications. WinRust prefers unplated package artwork when available. WIC scales icons with transparency. An app can supply its own opaque tile or low-resolution image. The standard File Explorer shortcut opens WinRust Files. The context menu can open the system Explorer.

## Task Manager

Right-click empty taskbar space or the clock and select Task Manager. Type a process name or PID to filter and use F5 to refresh. Grouping by windows and executable paths is approximate. End task asks one visible window to close after confirmation.

- Performance shows the last 60 samples. Select a thumbnail to change the graph. CPU frequency is estimated from base frequency and a performance counter. Memory per process is the working set. GPU usage is the busiest engine. GPU numbering follows local counter discovery order. Disk shows busiest physical disk activity plus total read and write speeds. Network charts combined throughput on an adaptive scale and shows busiest interface utilization. Virtual adapters may count the same traffic more than once.
- For per-process disk and network data, choose **Enable disk & network** on Processes or use Task Manager settings. If Windows requests administrator approval, it applies to a separate copy of the executable in monitoring mode. The UI remains unelevated. This real-time ETW helper counts disk bytes by issuing thread and TCP/UDP bytes by PID. No packet contents, file names or addresses are stored. Short-lived threads or buffered events can lead to missing or delayed samples. Dashes indicate missing data. Closing Task Manager stops the helper. No permanent service is installed.
- Efficiency mode asks for confirmation, then changes EcoQoS and priority on the selected process. Toggle it again to restore the previous policy in the same WinRust session. Changes can outlast WinRust. Protected processes, system processes, Explorer and WinRust itself are excluded.
- App history is temporary and measures CPU and available network data for observed foreground apps. Delete usage history clears only WinRust counters. Notifications and startup impact are unavailable.
- Users lists interactive sessions. Click a session to expand. Details shows available process metadata. Startup apps reads Run entries and startup folders, so some packaged apps may be missing. Services reads the Service Control Manager. Use Startup settings or Open Services to make changes.
- Settings can pause sampling and open the system Task Manager.

## Experimental desktop

Run `./target/release/winrust.exe --smoke --desktop-preview` to test the desktop for 6.5 seconds alongside Explorer. Smoke mode skips preference writes.

The experimental `--shell` entry point is for an isolated test session where Explorer is already absent. It refuses to displace an active Explorer. It starts a supervised WinRust desktop with primary-screen icons, a desktop menu, an application switcher and a Run dialog for program names or paths. It attempts to register Win+E, Win+R, Win+D and Win+S. The supervisor tries to launch Explorer when the UI exits. If recovery fails, press Ctrl+Shift+Esc and use **Run new task** to start `explorer.exe`.

There is no installer or automatic logon takeover. The desktop does not host third-party tray icons, implement virtual desktops or replace Windows notification services. Keep the system shell available for everyday use.

## Preview limits

The taskbar overlays the bottom of each work area. In companion mode it sits above the original Windows taskbar. It does not reserve desktop space. Apps hosted by another executable may group differently from Windows. File operations are limited. Tray glyphs and quick settings highlights are illustrative. Blur, rounded corners and accent borders depend on Windows composition and theme settings.

## License

Copyright © 2026 [ccjakje](https://github.com/ccjakje), original author of WinRust.

[GNU GPL version 3 only](LICENSE). Keep copyright and license notices when redistributing. See the license for source distribution requirements. Windows and application icons are loaded locally and remain the property of their respective owners.
