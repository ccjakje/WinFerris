# WinFerris

A Windows 11 companion shell by [ccjakje](https://github.com/ccjakje), written in Rust with Win32, Direct2D and DirectWrite.

**0.13.0 · experimental** &nbsp; [Build](#build) · [Controls](#controls) · [Windows pins](#windows-pins) · [Task Manager](#task-manager) · [Contributing](CONTRIBUTING.md)

Run WinFerris alongside Explorer by default. An optional per-user installer supports an experimental sign-in shell. Keep a working copy of Setup and try companion mode first.

Formerly ccjakje/WinRust. WinFerris reads earlier dock preferences when no new settings exist. Setup recognizes the previous per-user shell command for migration or recovery.

## Install and recover

Build the installer with `.\installer\build.ps1` from PowerShell in the repository root. The build uses the Windows .NET Framework 4.x C# compiler for a Windows Forms bootstrapper and embeds the Rust executable and license. Setup is unsigned.

- **Install or update** writes to `%LOCALAPPDATA%\Programs\WinFerris` without changing the sign-in shell. **Run alongside Explorer** also starts the app. Use this once before switching so Start can cache your pins.
- **Use WinFerris at next sign-in** enables the Windows [Custom User Interface policy](https://learn.microsoft.com/en-us/windows/client-management/mdm/policy-csp-admx-winlogon#customshell) for the current account after confirmation. Windows Home is excluded. Managed devices may block the setting. The installer refuses to overwrite a different shell policy. Elevation, when requested, must use the same account.
- **Restore Windows Explorer at next sign-in** removes only WinFerris's own policy. Run Setup again or open **Manage sign-in shell** on the standalone taskbar. Save your work and sign out and back in to apply the change. Restore before deleting any installed files.
- If the UI fails, press **Ctrl+Shift+Esc**, select **Run new task** and run `%LOCALAPPDATA%\Programs\WinFerris\WinFerris-Setup.exe`. Select **Restore Windows Explorer at next sign-in**. Run `explorer.exe` for the current session. A one-session return does not reset the policy.

## Build

Use Windows 11 x64, stable Rust with the MSVC toolchain, and Visual Studio Build Tools with **Desktop development with C++** and a Windows SDK.

```powershell
git clone https://github.com/ccjakje/WinFerris.git
cd WinFerris
cargo build --release --locked
.\target\release\winferris.exe
```

Run it as a standard user. To exit, right-click empty taskbar space or the clock and choose **Exit WinFerris**. The red button only hides the current window.

## Controls

| Surface | What to do |
| --- | --- |
| Taskbar | Click to switch, restore or minimize. Click a group to pick a window. Middle-click to launch another instance where supported. Scroll for overflow. Right-click Start for system tools and power options. Right-click empty space for window arrangement, Task Manager and taskbar settings. **WinFerris Settings** groups appearance, monitor preferences, pin refresh and recovery. **Properties** includes exit commands. |
| Window list | The overlapping rectangles open Task View in companion mode or WinFerris desktops and windows in standalone mode. Bypass the list by clicking a single running app. The far right edge toggles the desktop. |
| Start | Type to search, press Enter to launch the first match or choose **All apps**. Recent paths stay in memory. |
| Files | Click once to select a drive, folder or file. Double-click or press Enter to open. Sidebar links open immediately. Type to filter. Backspace goes back with an empty filter. F5 reloads. Alt+Enter opens a single acrylic sheet with the actual Windows and extension tabs. Custom-drawn controls may retain their original colors. High contrast keeps the native appearance. |
| Context menu | Right-click an item for file-specific actions and registered extensions. Open folders in another WinFerris window, choose a file handler in **Open with**, or create a sibling ZIP with Windows tar. Use Ctrl+C to copy and Ctrl+Shift+C to copy the path. **Show more options** keeps the original Shell menu, including Git and classic submenus. Shift+F10 opens the extended menu. F2 renames the selected item. Commands available only inside Explorer may be absent. |
| Clock | Click the time for notifications. Click network or sound for quick settings, volume and media keys. Connectivity and display links open Windows Settings. |
| Windows | Drag any edge or corner to resize Files or Task Manager. Windows handles pointer sizing with a capture fallback. On supported Windows 11 builds the system acrylic backdrop stays active during sizing. Windows can suppress transparency. Mouse side buttons navigate back and forward in Files. Files and the Processes table reuse unscaled previews during a drag and refit text on release. Other Task Manager views reflow live. Green minimizes, yellow expands or restores, red hides. Reopen Files from the Start button context menu. Windows controls minimize and maximize transitions. Close requests a short fade when client animations are enabled. |

## Taskbar and appearance

Right-click empty taskbar space and choose **Appearance**. Click a row to cycle its value. Changes apply immediately and are stored in `%LOCALAPPDATA%\WinFerris\dock.txt` with your local pin overrides.

| Setting | Default | Other options |
| --- | --- | --- |
| Taskbar | Full width | Floating with rounded corners |
| Height | 40 px | 34, 48 or 56 px |
| Glass opacity | 54% | 5–100% in 1% steps using the arrows |
| Icons | Medium | Small or large, limited by bar height |
| Labels | Off | Window titles |
| Screens | All monitors | Primary only |

Visible application windows are grouped by executable. A short mark means running and a longer mark indicates focus. Right-click an application for launch, pin and window commands. Browser shortcuts cover Firefox, Edge, Chrome and Brave. Files lists common folders. These menus do not import arbitrary Jump Lists. **End task** can force a process to exit after confirmation. Unsaved work may be lost.

## Windows pins

WinFerris reads the current user's layout at launch. It checks for shortcut and Start layout changes about every three seconds. Use **Refresh Windows pins** if a change is missed. WinFerris pin overrides leave Windows pins untouched. No shortcut list is bundled.

- **Dock** reads local taskbar shortcuts and estimates their order from Explorer's Taskband data. Pins without a shortcut can be missing. Start, Search and Task View are fixed controls.
- **Start** runs the embedded [PowerShell script](src/start-layout.ps1) in the background without loading a profile. It reads a temporary Windows Start layout export, removes it and resolves app names through Get-StartApps. Folders are flattened. The first import can take several seconds. The resolved list of names, shortcuts and icon paths stays in `%LOCALAPPDATA%\WinFerris\start-layout.tsv`. Standalone mode and `--no-powershell` use this local cache. Smoke tests skip the import. After an import failure, automatic retries are disabled for the session until you select **Refresh Windows pins**.
- **All apps** includes user and shared Start menu shortcuts, packaged apps when available, and WinFerris Task Manager. Shortcut search still works if PowerShell or layout export is blocked.
- **Icons** come from Windows and installed applications. WinFerris prefers unplated package artwork when available. WIC scales icons with transparency. An app can supply its own opaque tile or low-resolution image. The standard File Explorer shortcut opens WinFerris Files. Folder navigation and file location commands stay in WinFerris.

## Task Manager

Right-click empty taskbar space or the clock and select Task Manager. Type a process name or PID to filter and use F5 to refresh. Grouping by windows and executable paths is approximate. **End task** or Delete terminates the selected process after confirmation, including windowless processes. Unsaved data can be lost. WinFerris checks the process creation time and refuses critical processes, Explorer and itself. Right-click a row for available actions, including Go to details, Efficiency mode, file location and properties.

- Performance shows the last 60 samples. Select a thumbnail to change the graph. CPU frequency is estimated from base frequency and a performance counter. Memory per process is the working set. GPU usage is the busiest engine. GPU numbering follows local counter discovery order. Disk shows activity, latency and read/write speeds for the busiest physical disk. Network charts combined throughput on an adaptive scale and shows busiest interface utilization. Virtual adapters may count the same traffic more than once.
- For per-process disk and network data, choose **Enable per-process disk and network monitoring** in Task Manager settings. If Windows requests administrator approval, it applies to a separate copy of the executable in monitoring mode. The UI remains unelevated. This real-time ETW helper counts disk bytes by issuing thread and TCP/UDP bytes by PID. No packet contents, file names or addresses are stored. Short-lived threads or buffered events can lead to missing or delayed samples. Dashes indicate missing data. Closing Task Manager stops the helper. No permanent service is installed.
- Efficiency mode asks for confirmation, then changes EcoQoS and priority on the selected process. Toggle it again to restore the previous policy in the same WinFerris session. Changes can outlast WinFerris. Protected processes, system processes, Explorer and WinFerris itself are excluded.
- App history is temporary and measures CPU and available network data for observed foreground apps. Delete usage history clears only WinFerris counters. App history notification counts are unavailable.
- Users lists interactive sessions. Click a session to expand. Details shows available process metadata.
- Startup apps scans Run keys, Startup folders and registered packaged tasks in the background. Enable and Disable update the user's StartupApproved flag or existing AppModel task State. The latter is an undocumented Windows setting. Policy-controlled entries stay read-only. Listing a task here does not add it to the standalone launcher.
- **Source** also includes accessible non-hidden boot and logon tasks outside the Microsoft task folder, plus automatic Win32 services with local executables outside the Windows directory. Task toggles use Task Scheduler permissions and affect the entire task, including any other triggers. Open Services to change a service's startup type. Windows remains responsible for launching tasks and services.
- Startup impact estimates Low, Medium or High from CPU time and disk bytes in the newest readable Windows StartupInfo report containing that executable. Reports can be old and commands sharing an executable can share a rating. Missing measurements show Not measured or None for disabled entries.
- Services supports Start, Stop and Restart from the toolbar or context menu. Windows may request elevation for the selected operation. Restart waits for the service to stop before starting it again. A failed start can leave it stopped. Open Services opens the Windows management console.
- Performance shows memory composition, disk transfers, network addresses and GPU engine and memory charts. Select an engine label to change the chart. Hardware data depends on firmware and driver support. GPU hardware data uses the first DXGI adapter, which may differ from the first performance counter adapter on multi-GPU systems.
- Settings can pause sampling and open the system Task Manager.

## Experimental desktop

Run `./target/release/winferris.exe --smoke --desktop-preview` to test the desktop for 6.5 seconds alongside Explorer. Smoke mode skips preference writes.

The experimental `--shell` entry point is for an isolated test session where Explorer is already absent. It refuses to displace an active Explorer. It starts a supervised WinFerris desktop with primary-screen icons, a desktop menu, an application switcher and a Run dialog for program names or paths. It attempts to register Win+E, Win+R, Win+D and Win+S. The supervisor tries to launch Explorer when the UI exits. If recovery fails, press Ctrl+Shift+Esc and use **Run new task** to start `explorer.exe`.

## Keyboard and notification area

- Tap the Windows key for Start or use Win+E for Files. WinFerris handles these two shortcuts while running through a Windows keyboard hook. No keystroke history is saved. Launch with `--no-shortcuts` to disable the hook. Smoke tests also disable it. Ctrl+L in Files accepts local and network paths.
- Standalone mode hosts notification icons sent through [Shell_NotifyIcon](https://learn.microsoft.com/windows/win32/api/shellapi/nf-shellapi-shell_notifyicona). Three icons fit on the bar. The arrow shows the full list. The [tray message format](https://geoffchappell.com/studies/windows/shell/shell32/api/shlnot/copydata.htm) is an implementation detail and compatibility can vary by build.
- Companion mode invokes the existing overflow button through UI Automation on supported Windows layouts and languages. If the button is unavailable, the arrow opens taskbar settings. No existing tray registrations are taken over.

## Standalone desktops, startup and notifications

- **Win+Tab** opens the desktop menu. **Win+Ctrl+D** creates a desktop, **Win+Ctrl+Left/Right** switches and **Win+Ctrl+F4** merges the current desktop into a neighbor. Right-click a running group to move it. Up to 16 desktops last for this session. WinFerris hides inactive windows, tags them for recovery and restores them on exit. Right-click a group to keep it on all desktops. The supervisor also attempts recovery if the UI crashes. Elevated windows may stay visible. This does not isolate processes or create native Windows virtual desktop IDs. Windows can reserve shortcuts, so the taskbar menu is also available.
- **Startup** runs once per logon ID when the installer policy matches the supervised shell and the token is unelevated. It reads enabled local EXE commands in user and machine Run/Run32 plus EXE, LNK, URL, CMD, BAT, COM and APPREF-MS entries in both Startup folders. Bare EXE names are resolved through App Paths or the system directory. Safe mode skips these launches. It checks StartupApproved and deduplicates matching paths and arguments. Companion and smoke modes skip startup. Packaged startup tasks, arbitrary script commands in Run and RunOnce processing are outside this subset.
- **Win+N** or the clock opens notification history. Tray balloons support click, dismiss and timeout callbacks. The last 50 messages stay in process memory until cleared or the shell exits. Clearing the list only affects WinFerris. Companion mode opens Windows notification center.
- The Task Manager heat map highlights higher loads on fixed scales. Full intensity corresponds to 100% CPU/GPU, 4 GiB memory, 50 MB/s disk or 100 Mbps network. Missing readings stay uncolored.

### Optional Windows toast access

The standard setup handles tray balloons. For modern toasts, build with `.\installer\build.ps1 -Identity` using the Windows SDK. The matching Setup and unsigned external-location MSIX are in `target\identity`. Follow [Microsoft’s identity package steps](https://learn.microsoft.com/en-us/windows/apps/desktop/modernize/grant-identity-to-nonpackaged-apps) to sign with a trusted matching publisher and register the package against the installed directory. Setup does not install certificates or register this package.

In the identity build, choose **Allow Windows notifications** in standalone notification history. The [notification listener](https://learn.microsoft.com/en-us/windows/uwp/design/shell/tiles-and-notifications/notification-listener) needs user consent. When authorized, it subscribes to notification changes and checks every three seconds as a fallback. It skips the initial backlog. Clicking tries to activate the source application. Short-lived toasts can be missed and custom toast buttons are not relayed.

For an isolated Windows 11 development account only, `.\installer\build.ps1 -TestIdentity` creates `target\identity-test\WinFerris-Setup.exe`. **Register optional notification package (test)** installs the test build and requests registration using [Windows unsigned testing support](https://learn.microsoft.com/en-us/windows/msix/package/unsigned-package). Registration can require administrator rights or be blocked by policy. It is separate from shell selection and notification consent. This package is for local development only. Registration, consent and real sign-in remain unverified.

### Integration checks

Run `cargo test --locked --test shell -- --ignored --nocapture` on an interactive Windows host. It starts the shell on a separate, never activated desktop without changing the sign-in policy. It tests tray callbacks, notifications, repeated corner drags, desktop switching and opening a native folder menu and hosting the Shell32 Properties dialog in WinFerris. Use a release build for timings. The reported samples time synthetic mouse messages and painting, excluding physical input and monitor latency. The test does not simulate a full account logon. For a real recovery test, use a disposable account, check startup and tray apps at sign-in, choose **Restore Windows Explorer at next sign-in**, and verify the native desktop and taskbar after signing back in.

## Preview limits

The taskbar overlays the bottom of each work area. In companion mode it sits above the original Windows taskbar. It does not reserve desktop space. Apps hosted by another executable may group differently from Windows. File operations are limited. The tray shows connectivity and audio mute state. AppBar support, native desktop isolation and the complete Windows logon sequence remain incomplete. Test sign-in and recovery on a disposable account before relying on this mode. Blur, rounded corners and accent borders depend on Windows composition and theme settings.

## License

Copyright © 2026 [ccjakje](https://github.com/ccjakje), original author of WinFerris.

[GNU GPL version 3 only](LICENSE). Keep copyright and license notices when redistributing. See the license for source distribution requirements. Windows and application icons are loaded locally and remain the property of their respective owners.

## Shell integration

Files registers its current filesystem folder with IShellWindows for Show in folder requests. In standalone mode WinFerris also registers Desktop, Downloads, Documents, Pictures, Music and Videos. A selection request activates Files and selects one item. Other folders, virtual locations, multi-selection and apps that launch explorer.exe directly may behave differently. Registration depends on the system ShellWindows COM service. Companion mode leaves Windows folder associations untouched.

The COM adapter in src/shellwin.rs is adapted from [HuhDept/WinRust](https://github.com/HuhDept/WinRust/blob/300ecd277d95cbd7da37a56964baec034501242f/plugins/rust-explorer/src/shellwin.rs). See [third-party notices](THIRD-PARTY-NOTICES.txt).
