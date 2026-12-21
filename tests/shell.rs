//! Exercise the real UI on a separate, never activated desktop. No policy changes.
use std::{
    ptr::{null, null_mut},
    time::Duration,
};
use windows_sys::Win32::{
    Foundation::*,
    System::Threading::*,
    UI::{Shell::*, WindowsAndMessaging::*},
};
#[link(name = "user32")]
unsafe extern "system" {
    fn CreateDesktopW(
        name: *const u16,
        device: *const u16,
        mode: *const std::ffi::c_void,
        flags: u32,
        access: u32,
        security: *const std::ffi::c_void,
    ) -> HANDLE;
    fn SetThreadDesktop(h: HANDLE) -> i32;
    fn GetThreadDesktop(id: u32) -> HANDLE;
    fn CloseDesktop(h: HANDLE) -> i32;
}
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
#[test]
#[ignore = "requires desktop creation rights"]
fn standalone() {
    unsafe {
        let old = GetThreadDesktop(GetCurrentThreadId());
        let mut name = wide(&format!("WinFerrisIsolated{}", std::process::id()));
        let desk = CreateDesktopW(name.as_ptr(), null(), null(), 0, 0x83, null());
        assert!(!desk.is_null(), "CreateDesktop {}", GetLastError());
        assert_ne!(SetThreadDesktop(desk), 0);
        assert!(GetShellWindow().is_null());
        let exe = env!("CARGO_BIN_EXE_winferris");
        let si = STARTUPINFOW {
            cb: size_of::<STARTUPINFOW>() as u32,
            lpDesktop: name.as_mut_ptr(),
            ..Default::default()
        };
        let mut info = PROCESS_INFORMATION::default();
        let mut command = wide(&format!("\"{exe}\" --shell-session --smoke"));
        assert_ne!(
            CreateProcessW(
                wide(exe).as_ptr(),
                command.as_mut_ptr(),
                null(),
                null(),
                0,
                0,
                null(),
                null(),
                &si,
                &mut info
            ),
            0,
            "CreateProcess {}",
            GetLastError()
        );
        CloseHandle(info.hThread);
        let win = |n: &str| FindWindowW(wide("WinFerris.Desktop.v1").as_ptr(), wide(n).as_ptr());
        let wait = |n: &str| {
            for _ in 0..60 {
                let h = win(n);
                if !h.is_null() && IsWindowVisible(h) != 0 {
                    return h;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            panic!("Missing {n}")
        };
        let bar = wait("WinFerris Dock");
        wait("WinFerris Desktop");
        for _ in 0..20 {
            if !FindWindowW(wide("Shell_TrayWnd").as_ptr(), null()).is_null() {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let owner = CreateWindowExW(
            0,
            wide("STATIC").as_ptr(),
            null(),
            WS_POPUP,
            0,
            0,
            0,
            0,
            null_mut(),
            null_mut(),
            null_mut(),
            null(),
        );
        assert!(!owner.is_null());
        let mut icon = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: owner,
            uID: 7,
            uFlags: NIF_ICON | NIF_TIP | NIF_MESSAGE,
            uCallbackMessage: WM_APP + 7,
            hIcon: LoadIconW(null_mut(), IDI_APPLICATION),
            ..Default::default()
        };
        icon.szTip[0] = 65;
        assert_ne!(Shell_NotifyIconW(NIM_ADD, &icon), 0, "external add");
        icon.Anonymous.uVersion = 4;
        assert_ne!(Shell_NotifyIconW(NIM_SETVERSION, &icon), 0);
        std::thread::sleep(Duration::from_millis(1500));
        let mut r = RECT::default();
        GetClientRect(bar, &mut r);
        let mut host = bar;
        let x = if r.right >= GetSystemMetrics(SM_CXSCREEN) - 10 {
            r.right - 214
        } else {
            host = wait("WinFerris Tray");
            18
        };
        PostMessageW(host, WM_RBUTTONUP, 0, (((r.bottom / 2) << 16) | x) as isize);
        let mut found = false;
        for _ in 0..40 {
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, owner, WM_APP + 7, WM_APP + 7, PM_REMOVE) != 0 {
                found |= msg.lParam as u32 == ((7 << 16) | WM_CONTEXTMENU);
            }
            if found {
                break;
            }
            std::thread::sleep(Duration::from_millis(30));
        }
        assert!(found, "tray right-click callback");
        icon.uFlags = NIF_INFO;
        icon.szInfo[0] = 66;
        icon.szInfoTitle[0] = 65;
        assert_ne!(Shell_NotifyIconW(NIM_MODIFY, &icon), 0);
        let toast = wait("WinFerris Notification");
        std::thread::sleep(Duration::from_millis(150));
        PostMessageW(toast, WM_LBUTTONDOWN, 0, (50 << 16) | 50);
        let mut events = vec![];
        for _ in 0..50 {
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, owner, WM_APP + 7, WM_APP + 7, PM_REMOVE) != 0 {
                events.push(msg.lParam as u32 & 0xffff);
            }
            if events.contains(&NIN_BALLOONUSERCLICK) {
                break;
            }
            std::thread::sleep(Duration::from_millis(30));
        }
        assert!(
            events.contains(&NIN_BALLOONSHOW) && events.contains(&NIN_BALLOONUSERCLICK),
            "{events:?}"
        );
        assert_ne!(Shell_NotifyIconW(NIM_DELETE, &icon), 0);
        DestroyWindow(owner);
        PostMessageW(bar, WM_APP + 10, 0, 0);
        wait("WinFerris Start");
        PostMessageW(bar, WM_APP + 10, 1, 0);
        let files = wait("This PC");
        assert_ne!(SendMessageW(files, WM_GETICON, ICON_SMALL as usize, 0), 0);
        PostMessageW(bar, WM_RBUTTONUP, 0, 0);
        let menu = wait("WinFerris Menu");
        std::thread::sleep(Duration::from_millis(150));
        PostMessageW(menu, WM_LBUTTONDOWN, 0, (164 << 16) | 60);
        let manager = wait("WinFerris Task Manager");
        for window in [files, manager] {
            let mut bounds = RECT::default();
            GetWindowRect(window, &mut bounds);
            for (iy, y) in [
                bounds.top + 1,
                (bounds.top + bounds.bottom) / 2,
                bounds.bottom - 2,
            ]
            .into_iter()
            .enumerate()
            {
                for (ix, x) in [
                    bounds.left + 1,
                    (bounds.left + bounds.right) / 2,
                    bounds.right - 2,
                ]
                .into_iter()
                .enumerate()
                {
                    let hit =
                        SendMessageW(window, WM_NCHITTEST, 0, ((y << 16) | (x & 65535)) as isize);
                    assert_eq!(
                        hit as u32,
                        [
                            [HTTOPLEFT, HTTOP, HTTOPRIGHT],
                            [HTLEFT, HTCLIENT, HTRIGHT],
                            [HTBOTTOMLEFT, HTBOTTOM, HTBOTTOMRIGHT]
                        ][iy][ix]
                    );
                }
            }
            // DWM needs the resizable style for system transitions. Neither active
            // nor inactive windows should reserve pixels for a second caption.
            for active in [0, 1] {
                SendMessageW(window, WM_NCACTIVATE, active, 0);
                let mut client = RECT::default();
                GetClientRect(window, &mut client);
                assert_eq!(client.right, bounds.right - bounds.left);
                assert_eq!(client.bottom, bounds.bottom - bounds.top);
            }
            let xy = |x: i32, y: i32| ((y << 16) | (x & 0xffff)) as isize;
            SendMessageW(
                window,
                WM_NCLBUTTONDOWN,
                HTBOTTOMRIGHT as usize,
                xy(bounds.right - 2, bounds.bottom - 2),
            );
            // Alternate between expansion and contraction, with large pointer jumps.
            let mut rapid = vec![];
            for step in (0..64).map(|i| [0, 48, 96, 144, 192, 144, 96, 48][i % 8]) {
                let start = std::time::Instant::now();
                SendMessageW(
                    window,
                    WM_MOUSEMOVE,
                    1,
                    xy(
                        bounds.right - bounds.left - 2 - step,
                        bounds.bottom - bounds.top - 2 - step / 2,
                    ),
                );
                SendMessageW(window, WM_PAINT, 0, 0);
                rapid.push(start.elapsed().as_micros());
            }
            rapid.sort_unstable();
            println!(
                "Rapid reversals (us): median {}, p95 {}, max {}",
                rapid[32], rapid[60], rapid[63]
            );
            // Drive the captured edge and wait for each client paint separately.
            let mut timings = vec![];
            let mut moves = vec![];
            for step in 1..=48 {
                let start = std::time::Instant::now();
                SendMessageW(
                    window,
                    WM_MOUSEMOVE,
                    1,
                    xy(
                        bounds.right - bounds.left - 2 - step * 2,
                        bounds.bottom - bounds.top - 2 - step,
                    ),
                );
                moves.push(start.elapsed().as_micros());
                SendMessageW(window, WM_PAINT, 0, 0);
                timings.push(start.elapsed().as_micros());
            }
            timings.sort_unstable();
            moves.sort_unstable();
            println!("Move only: median {}us p95 {}us", moves[24], moves[45]);
            println!(
                "{} 48 resize + paint samples (us): median {}, p95 {}, max {}",
                if window == files { "Files" } else { "Manager" },
                timings[24],
                timings[45],
                timings[47]
            );
            SendMessageW(window, WM_LBUTTONUP, 0, 0);
            let mut after = RECT::default();
            GetWindowRect(window, &mut after);
            assert_eq!(
                (after.right, after.bottom),
                (bounds.right - 96, bounds.bottom - 48)
            );
            SendMessageW(
                window,
                WM_NCLBUTTONDOWN,
                HTTOPLEFT as usize,
                xy(after.left + 1, after.top + 1),
            );
            for _ in 0..24 {
                // Moving left/up by two pixels changes the client origin each time.
                SendMessageW(window, WM_MOUSEMOVE, 1, xy(-1, -1));
            }
            SendMessageW(window, WM_LBUTTONUP, 0, 0);
            let mut moved = RECT::default();
            GetWindowRect(window, &mut moved);
            assert_eq!(
                (moved.left, moved.top, moved.right, moved.bottom),
                (after.left - 48, after.top - 48, after.right, after.bottom)
            );
            SendMessageW(window, WM_SYSCOMMAND, SC_MAXIMIZE as usize, 0);
            assert_ne!(IsZoomed(window), 0);
            SendMessageW(window, WM_SYSCOMMAND, SC_RESTORE as usize, 0);
            assert_eq!(IsZoomed(window), 0);
        }
        for (command, hidden) in [(7, true), (9, false), (10, true), (8, false)] {
            PostMessageW(bar, WM_HOTKEY, command, 0);
            for _ in 0..60 {
                if (IsWindowVisible(files) == 0) == hidden {
                    break;
                }
                std::thread::sleep(Duration::from_millis(40));
            }
            assert_eq!(
                IsWindowVisible(files) == 0,
                hidden,
                "desktop command {command}"
            );
        }
        // Open the Windows context menu on the Downloads sidebar shortcut.
        // Cancel without invoking a verb or changing any files.
        PostMessageW(files, WM_RBUTTONUP, 0, (227 << 16) | 60);
        let custom = wait("WinFerris Menu");
        let mut size = RECT::default();
        GetClientRect(custom, &mut size);
        assert_eq!(size.right, 316);
        assert!(FindWindowW(wide("#32768").as_ptr(), null()).is_null());
        std::thread::sleep(Duration::from_millis(130));
        PostMessageW(
            custom,
            WM_LBUTTONDOWN,
            0,
            (((size.bottom - 23) << 16) | 74) as isize,
        );
        let mut native = false;
        for _ in 0..65 {
            let popup = FindWindowW(wide("#32768").as_ptr(), null());
            if !popup.is_null() && IsWindowVisible(popup) != 0 {
                let hm = SendMessageW(popup, 0x01e1, 0, 0) as HMENU; // MN_GETHMENU
                let mut git = 0;
                for pos in 0..GetMenuItemCount(hm) {
                    let mut label = [0u16; 256];
                    let n = GetMenuStringW(hm, pos as u32, label.as_mut_ptr(), 256, MF_BYPOSITION);
                    if String::from_utf16_lossy(&label[..n as usize])
                        .to_lowercase()
                        .contains("git")
                    {
                        git += 1;
                    }
                }
                println!(
                    "Native folder menu: {} entries including {git} Git entries",
                    GetMenuItemCount(hm)
                );
                native = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(40));
        }
        PostMessageW(files, WM_CANCELMODE, 0, 0);
        // Invoke Properties on the same folder and verify that the dialog belongs
        // to WinFerris on this private desktop, without starting an Explorer shell.
        std::thread::sleep(Duration::from_millis(100));
        PostMessageW(files, WM_SYSKEYDOWN, 13, 0);
        let mut properties = false;
        for _ in 0..40 {
            let dialog = FindWindowW(wide("#32770").as_ptr(), null());
            let mut pid = 0;
            if !dialog.is_null() && IsWindowVisible(dialog) != 0 {
                GetWindowThreadProcessId(dialog, &mut pid);
                if pid == info.dwProcessId
                    && !GetPropW(dialog, wide("WinFerris.Sheet").as_ptr()).is_null()
                {
                    println!("Properties hosted in WinFerris PID {pid}");
                    let tab =
                        FindWindowExW(dialog, null_mut(), wide("SysTabControl32").as_ptr(), null());
                    assert!(!tab.is_null());
                    use windows_sys::Win32::UI::Controls::{
                        TCM_GETCURSEL, TCM_GETITEMCOUNT, TCM_SETCURFOCUS,
                    };
                    let count = SendMessageW(tab, TCM_GETITEMCOUNT, 0, 0);
                    assert!(count >= 2);
                    for i in 0..count {
                        SendMessageW(tab, TCM_SETCURFOCUS, i as usize, 0);
                        std::thread::sleep(Duration::from_millis(95));
                        assert_eq!(SendMessageW(tab, TCM_GETCURSEL, 0, 0), i);
                    }
                    println!("Switched {count} native tabs");
                    properties = true;
                    PostMessageW(dialog, WM_CLOSE, 0, 0);
                    break;
                }
            }
            std::thread::sleep(Duration::from_millis(35));
        }
        let mut title = [0u16; 260];
        for (msg, w, l, home) in [
            (WM_LBUTTONDOWN, 0, (227 << 16) | 60, false),
            (WM_XBUTTONDOWN, (XBUTTON1 as usize) << 16, 0, true),
            (WM_XBUTTONDOWN, (XBUTTON2 as usize) << 16, 0, false),
        ] {
            PostMessageW(files, msg, w, l);
            for _ in 0..20 {
                std::thread::sleep(Duration::from_millis(25));
                let n = GetWindowTextW(files, title.as_mut_ptr(), 260) as usize;
                if n > 0 && (String::from_utf16_lossy(&title[..n]) == "This PC") == home {
                    break;
                }
            }
            let n = GetWindowTextW(files, title.as_mut_ptr(), 260) as usize;
            assert!(n > 0);
            let name = String::from_utf16_lossy(&title[..n]);
            assert_eq!(name == "This PC", home, "Folder title {name}");
            assert_ne!(SendMessageW(files, WM_GETICON, ICON_SMALL as usize, 0), 0);
            assert_ne!(IsWindowVisible(files), 0);
            let mut bounds = RECT::default();
            let mut client = RECT::default();
            GetWindowRect(files, &mut bounds);
            GetClientRect(files, &mut client);
            assert_eq!(client.bottom, bounds.bottom - bounds.top);
            assert_eq!(client.right, bounds.right - bounds.left);
            println!("Folder {name}");
        }
        PostMessageW(bar, WM_CLOSE, 0, 0);
        assert_eq!(WaitForSingleObject(info.hProcess, 10000), WAIT_OBJECT_0);
        let mut code = 0;
        GetExitCodeProcess(info.hProcess, &mut code);
        assert_eq!(code, 0);
        CloseHandle(info.hProcess);
        assert_ne!(SetThreadDesktop(old), 0);
        CloseDesktop(desk);
        assert!(properties, "Missing in-process Properties dialog");
        assert!(native, "Windows folder context menu did not appear");
    }
}
