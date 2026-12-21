//! Windows tray compatibility. The shell's WM_COPYDATA protocol uses 32-bit
//! handle fields even on x64. Never cast the payload to native NOTIFYICONDATAW.
use super::*;
use std::cell::Cell;

#[derive(Default)]
struct Icon {
    owner: HWND,
    pid: u32,
    id: u32,
    guid: Option<[u8; 16]>,
    msg: u32,
    version: u32,
    tip: String,
    hidden: bool,
    image: HICON,
    serial: u64,
}
impl Drop for Icon {
    fn drop(&mut self) {
        if !self.image.is_null() {
            unsafe {
                DestroyIcon(self.image);
            }
        }
    }
}
impl Icon {
    fn valid(&self) -> bool {
        unsafe {
            let mut p = 0;
            GetWindowThreadProcessId(self.owner, &mut p) != 0 && p == self.pid
        }
    }
}
thread_local! {
    static ICONS:RefCell<Vec<Icon>>=const{RefCell::new(Vec::new())};
    static NEXT:Cell<u64>=const{Cell::new(0)};
    static DIRTY:Cell<bool>=const{Cell::new(false)};
    static PANEL:Cell<HWND>=const{Cell::new(null_mut())};
}
fn word(bytes: &[u8], i: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(i..i + 4)?.try_into().ok()?))
}
fn apply(packet: &[u8], icons: &mut Vec<Icon>) -> Option<()> {
    let op = word(packet, 4)?;
    let size = word(packet, 8)? as usize;
    let data = packet.get(8..8 + size)?;
    if size < 24 {
        return None;
    }
    let owner = word(data, 4)? as i32 as isize as HWND;
    let id = word(data, 8)?;
    let flags = word(data, 12)?;
    let guid = if flags & NIF_GUID != 0 {
        Some(data.get(936..952)?.try_into().ok()?)
    } else {
        None
    };
    let mut pid = 0;
    unsafe {
        if GetWindowThreadProcessId(owner, &mut pid) == 0 {
            return None;
        }
    }
    icons.retain(Icon::valid);
    let pos = icons.iter().position(|i| {
        i.pid == pid
            && if guid.is_some() {
                i.guid == guid
            } else {
                i.owner == owner && i.id == id
            }
    });
    let index = match op {
        NIM_DELETE => {
            icons.remove(pos?);
            return Some(());
        }
        NIM_SETVERSION => {
            icons[pos?].version = word(data, 800)?.min(4);
            return Some(());
        }
        NIM_SETFOCUS => return pos.map(|_| ()),
        NIM_MODIFY => pos?,
        NIM_ADD if pos.is_none() && icons.len() < 512 => {
            let serial = NEXT.get() + 1;
            NEXT.set(serial);
            icons.push(Icon {
                owner,
                pid,
                id,
                guid,
                serial,
                tip: String::new(),
                ..Default::default()
            });
            icons.len() - 1
        }
        _ => return None,
    };
    let icon = &mut icons[index];
    icon.owner = owner;
    icon.id = id;
    if flags & NIF_MESSAGE != 0 {
        icon.msg = word(data, 16)?;
    }
    if flags & NIF_ICON != 0 {
        let h = word(data, 20)? as i32 as isize as HICON;
        unsafe {
            let copy = if h.is_null() { null_mut() } else { CopyIcon(h) };
            if !icon.image.is_null() {
                DestroyIcon(icon.image);
            }
            icon.image = copy;
        }
    }
    if flags & NIF_TIP != 0 {
        let units = data[24..size.min(280)]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|p| u16::from_le_bytes(*p))
            .take_while(|&n| n != 0)
            .collect::<Vec<_>>();
        icon.tip = String::from_utf16_lossy(&units).replace(['\n', '\r'], " ");
    }
    if flags & NIF_STATE != 0 && word(data, 284).unwrap_or_default() & 1 != 0 {
        icon.hidden = word(data, 280)? & 1 != 0;
    }
    if flags & NIF_INFO != 0 && size >= 936 {
        let field = |raw: &[u8]| {
            let units = raw
                .as_chunks::<2>()
                .0
                .iter()
                .map(|b| u16::from_le_bytes(*b))
                .take_while(|u| *u != 0)
                .collect::<Vec<_>>();
            String::from_utf16_lossy(&units).replace(['\r', '\n'], " ")
        };
        let text = field(&data[288..800]);
        let mut title = field(&data[804..932]);
        if title.is_empty() {
            title = icon.tip.clone();
        }
        if title.is_empty() {
            title = "Notification".into();
        }
        queue(icon.serial, title, text);
    }
    Some(())
}
unsafe extern "system" fn receive(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        if msg == WM_COPYDATA && l != 0 {
            let copy = &*(l as *const COPYDATASTRUCT);
            if copy.dwData != 1 || copy.lpData.is_null() || !(32..=4096).contains(&copy.cbData) {
                return 0;
            }
            let bytes = std::slice::from_raw_parts(copy.lpData.cast::<u8>(), copy.cbData as usize);
            let accepted = ICONS
                .with(|list| {
                    list.try_borrow_mut()
                        .ok()
                        .and_then(|mut items| apply(bytes, &mut items))
                })
                .is_some();
            if accepted && !PANEL.get().is_null() && !DIRTY.get() {
                DIRTY.set(SetTimer(PANEL.get(), 27, 80, None) != 0);
            }
            return accepted as isize;
        }
        DefWindowProcW(h, msg, w, l)
    }
}
pub fn host(panel: HWND, preview: bool) -> HWND {
    unsafe {
        let name = wide(if preview {
            "WinFerris.Tray.Test"
        } else {
            "Shell_TrayWnd"
        });
        if !FindWindowW(name.as_ptr(), null()).is_null() {
            return null_mut();
        }
        let module = GetModuleHandleW(null());
        let class = WNDCLASSW {
            lpfnWndProc: Some(receive),
            hInstance: module,
            lpszClassName: name.as_ptr(),
            ..Default::default()
        };
        if RegisterClassW(&class) == 0 {
            return null_mut();
        }
        PANEL.set(panel);
        let h = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            name.as_ptr(),
            null(),
            WS_POPUP,
            0,
            0,
            1,
            1,
            null_mut(),
            null_mut(),
            module,
            null(),
        );
        if !preview && !h.is_null() {
            let created = RegisterWindowMessageW(wide("TaskbarCreated").as_ptr());
            if created != 0 {
                PostMessageW(HWND_BROADCAST, created, 0, 0);
            }
        }
        h
    }
}
pub fn copy(serial: u64) -> HICON {
    ICONS.with(|list| {
        list.borrow()
            .iter()
            .find(|i| i.serial == serial && !i.image.is_null())
            .map_or(null_mut(), |i| unsafe { CopyIcon(i.image) })
    })
}
pub fn clean() {
    DIRTY.set(false);
}
pub fn visible() -> Vec<u64> {
    ICONS.with(|list| {
        list.borrow()
            .iter()
            .filter(|i| !i.hidden && !i.image.is_null() && i.valid())
            .take(3)
            .map(|i| i.serial)
            .collect()
    })
}
pub fn paint(c: &mut Canvas, icons: &[u64], end: i32) {
    let mut x = end - icons.len() as i32 * 28;
    for id in icons {
        c.hit(R(x, 2, 28, c.h - 4), Action::Notify(*id));
        c.icon(x + 6, c.h / 2 - 8, 16, &format!("tray:{id}"));
        x += 28;
    }
}
pub fn rows() -> Vec<dock::Item> {
    ICONS.with(|list| {
        let mut icons = list.borrow_mut();
        icons.retain(Icon::valid);
        let mut rows: Vec<_> = icons
            .iter()
            .filter(|i| !i.hidden)
            .map(|i| {
                let label = if i.tip.trim().is_empty() {
                    format!("Application {}", i.pid)
                } else {
                    i.tip.clone()
                };
                dock::row(
                    &format!("tray:{}", i.serial),
                    &label,
                    Action::Notify(i.serial),
                )
            })
            .collect();
        if rows.is_empty() {
            rows.push(dock::row(
                "\u{e946}",
                "No notification icons",
                Action::HidePopup,
            ));
        }
        rows
    })
}
pub fn send(serial: u64, right: bool, double: bool) {
    ICONS.with(|list| unsafe {
        let icons = list.borrow();
        let Some(i) = icons
            .iter()
            .find(|i| i.serial == serial && i.valid() && i.msg >= WM_USER)
        else {
            return;
        };
        let mut p = POINT::default();
        GetCursorPos(&mut p);
        AllowSetForegroundWindow(i.pid);
        let send = |event: u32| {
            let (w, l) = if i.version >= 4 {
                (
                    (p.x as u16 as usize) | ((p.y as u16 as usize) << 16),
                    (event | (i.id << 16)) as isize,
                )
            } else {
                (i.id as usize, event as isize)
            };
            PostMessageW(i.owner, i.msg, w, l)
        };
        if right {
            send(WM_RBUTTONDOWN);
            send(WM_RBUTTONUP);
            if i.version >= 4 {
                send(WM_CONTEXTMENU);
            }
        } else {
            send(if double {
                WM_LBUTTONDBLCLK
            } else {
                WM_LBUTTONDOWN
            });
            send(WM_LBUTTONUP);
            if i.version >= 4 {
                send(NIN_SELECT);
            }
        }
    });
}
pub fn overflow() {
    if state(|s| s.standalone || s.tray_preview) {
        draw::clear_tray();
        dock::show(rows());
        state(|s| s.tray_open = true);
    } else {
        std::thread::spawn(|| unsafe {
            CoInitializeEx(null(), COINIT_MULTITHREADED as u32);
            if invoke_overflow().is_err() {
                launch("ms-settings:taskbar", None);
            }
            CoUninitialize();
        });
    }
}
unsafe fn invoke_overflow() -> windows::core::Result<()> {
    use windows::Win32::{
        Foundation::HWND as H,
        System::{
            Com::{CLSCTX_INPROC_SERVER, CoCreateInstance},
            Variant::VARIANT,
        },
        UI::Accessibility::*,
    };
    unsafe {
        let api: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)?;
        let task = api.ElementFromHandle(H(FindWindowW(wide("Shell_TrayWnd").as_ptr(), null())))?;
        let cond = api.CreatePropertyCondition(
            UIA_ClassNamePropertyId,
            &VARIANT::from("SystemTray.NormalButton"),
        )?;
        let buttons = task.FindAll(TreeScope_Descendants, &cond)?;
        for j in 0..buttons.Length()? {
            let b = buttons.GetElement(j)?;
            let label = b.CurrentName()?.to_string().to_lowercase();
            if [
                "hidden icons",
                "skryté ikony",
                "skrytých ikon",
                "ausgeblendete symbole",
                "icônes masquées",
                "iconos ocultos",
            ]
            .iter()
            .any(|needle| label.contains(needle))
            {
                return b
                    .GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId)?
                    .Invoke();
            }
        }
        Err(windows::core::Error::from(
            windows::Win32::Foundation::E_FAIL,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn truncated() {
        let mut icons = vec![];
        for n in 0..96 {
            assert!(apply(&vec![0; n], &mut icons).is_none());
        }
    }
    #[test]
    fn tray_lifecycle() {
        unsafe {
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
                GetModuleHandleW(null()),
                null(),
            );
            assert!(!owner.is_null());
            let h = host(null_mut(), true);
            assert!(!h.is_null());
            let mut data = [0u32; 241];
            data[0] = 0x34753423;
            data[2] = 956;
            data[3] = owner as usize as u32;
            data[4] = 42;
            data[5] = NIF_ICON | NIF_TIP | NIF_MESSAGE;
            data[6] = WM_APP + 4;
            data[7] = LoadIconW(null_mut(), IDI_APPLICATION) as usize as u32;
            data[8] = 65;
            let post = |data: &mut [u32; 241], op: u32| {
                data[1] = op;
                let copy = COPYDATASTRUCT {
                    dwData: 1,
                    cbData: size_of_val(data) as u32,
                    lpData: data.as_mut_ptr().cast(),
                };
                SendMessageW(h, WM_COPYDATA, owner as usize, (&raw const copy) as isize)
            };
            assert_eq!(post(&mut data, NIM_ADD), 1);
            let serial = ICONS.with(|list| list.borrow()[0].serial);
            let image = copy(serial);
            assert!(!image.is_null());
            DestroyIcon(image);
            data[8] = 66;
            assert_eq!(post(&mut data, NIM_MODIFY), 1);
            ICONS.with(|list| assert_eq!(list.borrow()[0].tip, "B"));
            data[202] = 4;
            assert_eq!(post(&mut data, NIM_SETVERSION), 1);
            send(serial, true, false);
            let mut msg = MSG::default();
            let mut found = false;
            while PeekMessageW(&mut msg, owner, WM_APP + 4, WM_APP + 4, PM_REMOVE) != 0 {
                if msg.lParam as u32 == ((42 << 16) | WM_CONTEXTMENU) {
                    found = true;
                }
            }
            assert!(found);
            assert_eq!(post(&mut data, NIM_DELETE), 1);
            assert!(copy(serial).is_null());
            DestroyWindow(h);
            DestroyWindow(owner);
        }
    }
}

// Dedicated integration test. The test desktop is never made visible.
#[cfg(test)]
#[test]
#[ignore = "requires an interactive Windows station with desktop creation rights"]
fn shell_notify_icon_round_trip() {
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
    unsafe {
        let old = GetThreadDesktop(windows_sys::Win32::System::Threading::GetCurrentThreadId());
        let desk = CreateDesktopW(
            wide(&format!("WinFerrisTrayTest{}", std::process::id())).as_ptr(),
            null(),
            null(),
            0,
            0x83,
            null(),
        );
        assert!(
            !desk.is_null(),
            "desktop creation failed {}",
            GetLastError()
        );
        assert_ne!(SetThreadDesktop(desk), 0);
        let h = host(null_mut(), false);
        assert!(!h.is_null());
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
            GetModuleHandleW(null()),
            null(),
        );
        assert!(!owner.is_null());
        let mut data = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: owner,
            uID: 7,
            uFlags: NIF_ICON | NIF_TIP | NIF_MESSAGE,
            uCallbackMessage: WM_APP + 7,
            hIcon: LoadIconW(null_mut(), IDI_APPLICATION),
            ..Default::default()
        };
        data.szTip[0] = 65;
        assert_ne!(
            Shell_NotifyIconW(NIM_ADD, &data),
            0,
            "native add failed {}",
            GetLastError()
        );
        ICONS.with(|list| {
            let v = list.borrow();
            assert_eq!(v[0].tip, "A");
            assert!(!v[0].image.is_null());
        });
        data.Anonymous.uVersion = 4;
        assert_ne!(Shell_NotifyIconW(NIM_SETVERSION, &data), 0);
        data.szTip[0] = 66;
        assert_ne!(Shell_NotifyIconW(NIM_MODIFY, &data), 0);
        ICONS.with(|list| {
            let v = list.borrow();
            assert_eq!(v[0].tip, "B");
            assert_eq!(v[0].version, 4);
        });
        assert_ne!(Shell_NotifyIconW(NIM_DELETE, &data), 0);
        ICONS.with(|list| assert!(list.borrow().is_empty()));
        DestroyWindow(owner);
        DestroyWindow(h);
        assert_ne!(SetThreadDesktop(old), 0);
        CloseDesktop(desk);
    }
}

#[derive(Clone)]
struct Notice {
    app: Option<String>,
    id: u64,
    serial: u64,
    title: String,
    body: String,
    time: String,
}
thread_local! {
    static HISTORY:RefCell<Vec<Notice>>=const{RefCell::new(Vec::new())};
    static ACTIVE:Cell<Option<u64>>=const{Cell::new(None)};
    static PENDING:RefCell<std::collections::VecDeque<(u64,bool)>>=const{RefCell::new(std::collections::VecDeque::new())};
}
fn enqueue(id: u64, show: bool) {
    PENDING.with_borrow_mut(|q| {
        if q.len() >= 50 {
            q.pop_front();
        }
        q.push_back((id, show));
    });
}
pub fn queue(serial: u64, title: String, body: String) {
    push(serial, title, body, None)
}
pub fn modern(title: String, body: String, app: String) {
    push(0, title, body, Some(app))
}
fn push(serial: u64, title: String, body: String, app: Option<String>) {
    if PANEL.get().is_null() {
        return;
    }
    let id = NEXT.get() + 1;
    NEXT.set(id);
    if body.is_empty() {
        enqueue(serial, false);
    } else {
        HISTORY.with_borrow_mut(|list| {
            list.insert(
                0,
                Notice {
                    app,
                    id,
                    serial,
                    title,
                    body,
                    time: clock().0,
                },
            );
            list.truncate(50);
        });
        enqueue(id, true);
    }
    unsafe {
        PostMessageW(PANEL.get(), WM_APP + 11, 0, 0);
    }
}
fn notice(id: u64) -> Option<Notice> {
    HISTORY.with_borrow(|list| list.iter().find(|n| n.id == id).cloned())
}
fn callback(n: &Notice, event: u32) {
    ICONS.with_borrow(|list| unsafe {
        if let Some(i) = list
            .iter()
            .find(|i| i.serial == n.serial && i.valid() && i.msg >= WM_USER)
        {
            if event == NIN_BALLOONUSERCLICK {
                AllowSetForegroundWindow(i.pid);
            }
            let (w, l) = if i.version >= 4 {
                let mut p = POINT::default();
                GetCursorPos(&mut p);
                (
                    p.x as u16 as usize | ((p.y as u16 as usize) << 16),
                    event | (i.id << 16),
                )
            } else {
                (i.id as usize, event)
            };
            PostMessageW(i.owner, i.msg, w, l as isize);
        }
    })
}
pub fn display() {
    let Some((id, show)) = PENDING.with_borrow_mut(|q| q.pop_front()) else {
        return;
    };
    if !show {
        if ACTIVE
            .get()
            .and_then(notice)
            .is_some_and(|n| n.serial == id)
        {
            finish(NIN_BALLOONHIDE);
        }
        return;
    }
    let Some(n) = notice(id) else { return };
    finish(NIN_BALLOONHIDE);
    ACTIVE.set(Some(id));
    let h = state(|s| s.win[NOTICE]);
    let R(x, y, w, b) = layout()[NOTICE];
    unsafe {
        SetWindowPos(h, HWND_TOPMOST, x, y, w, b, SWP_NOACTIVATE | SWP_SHOWWINDOW);
        SetTimer(h, 28, 6000, None);
    }
    redraw(h);
    callback(&n, NIN_BALLOONSHOW);
}
pub fn finish(event: u32) {
    let Some(id) = ACTIVE.take() else { return };
    let h = state(|s| s.win[NOTICE]);
    unsafe {
        KillTimer(h, 28);
        ShowWindow(h, SW_HIDE);
    }
    if let Some(n) = notice(id) {
        callback(&n, event);
    }
}
pub fn clear() {
    finish(NIN_BALLOONHIDE);
    HISTORY.with_borrow_mut(Vec::clear);
    PENDING.with_borrow_mut(|q| q.clear());
}
pub fn read_notice(id: u64) {
    if let Some(app) = notice(id).and_then(|n| n.app)
        && notifications::activate(&app).is_ok()
    {
        if ACTIVE.get() == Some(id) {
            finish(NIN_BALLOONHIDE);
        }
        return;
    }
    if ACTIVE.get() == Some(id) {
        finish(NIN_BALLOONUSERCLICK);
    } else if notice(id).is_some() {
        enqueue(id, true);
        display();
    }
}
pub fn history() {
    if !state(|s| s.standalone || s.tray_preview) {
        spaces::native_shortcut(VK_N);
        return;
    }
    let mut items = HISTORY.with_borrow(|list| {
        list.iter()
            .map(|n| {
                dock::row(
                    "\u{ea8f}",
                    &format!("{}   {} · {}", n.time, n.title, n.body),
                    Action::ReadNotice(n.id),
                )
            })
            .collect::<Vec<_>>()
    });
    if items.is_empty() {
        items.push(dock::row(
            "\u{ea8f}",
            "No notifications",
            Action::ClearNotices,
        ));
    } else {
        items.insert(
            0,
            dock::row("\u{e74d}", "Clear all notifications", Action::ClearNotices),
        );
    }
    if notifications::available() {
        items.push(dock::row(
            "\u{e7ed}",
            "Allow Windows notifications",
            Action::Listen,
        ));
    }
    dock::show(items);
}
pub fn render_notice(c: &mut Canvas) {
    if let Some(n) = ACTIVE.get().and_then(notice) {
        c.fill(R(0, 0, c.w, c.h), 0x202123, 8);
        c.hit(R(0, 0, c.w, c.h), Action::ReadNotice(n.id));
        c.glyph(R(10, 6, 28, 30), "\u{ea8f}");
        c.text(R(42, 6, c.w - 136, 30), &n.title, 14, WHITE, false);
        c.right(R(c.w - 96, 6, 50, 30), &n.time, 12, DIM);
        let close = R(c.w - 38, 6, 30, 30);
        c.hit(close, Action::Dismiss);
        c.glyph(close, "\u{e711}");
        c.wrapped(R(18, 39, c.w - 36, c.h - 49), &n.body);
    }
}
pub fn card(c: &mut Canvas, id: u64, y: i32) {
    let Some(n) = notice(id) else {
        return;
    };
    let width = c.w - 18;
    c.fill(R(9, y, width, 88), 0x2d2e31, 7);
    c.hit(R(9, y, width, 88), Action::ReadNotice(id));
    c.text(R(22, y + 4, width - 85, 24), &n.title, 14, WHITE, false);
    c.right(R(c.w - 84, y + 4, 60, 24), &n.time, 12, DIM);
    c.wrapped(R(22, y + 30, width - 26, 51), &n.body);
}
