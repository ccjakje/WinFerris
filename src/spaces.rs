// Only the supervised standalone shell parks windows. The supervisor restores
// tagged windows if the UI exits before it can restore them itself.
use super::*;
use dock::{Item, Window, row};
#[derive(Clone)]
pub enum Command {
    New,
    Close,
    Previous,
    Next,
    Select(usize),
    Move(Vec<Window>, usize),
    Pin(Vec<Window>, bool),
}
struct Parked {
    win: Window,
    desktop: usize,

    at: std::time::Instant,
}
struct Spaces {
    count: usize,
    current: usize,
    parked: Vec<Parked>,
    pinned: Vec<Window>,
}
thread_local! {
    static SPACES:RefCell<Spaces>=const{RefCell::new(Spaces{count:1,current:0,parked:vec![],pinned:vec![]})};
}
pub fn native_shortcut(key: u16) {
    unsafe {
        for (vk, flags) in [
            (VK_LWIN, 0),
            (key, 0),
            (key, KEYEVENTF_KEYUP),
            (VK_LWIN, KEYEVENTF_KEYUP),
        ] {
            keybd_event(vk as u8, 0, flags, 0);
        }
    }
}

fn tag(pid: u32) -> Vec<u16> {
    wide(&format!("WinFerris.Parked.{pid}"))
}
pub fn parked(h: HWND) -> bool {
    unsafe { !GetPropW(h, tag(std::process::id()).as_ptr()).is_null() }
}
fn unpark(h: HWND, key: *const u16) {
    unsafe {
        let mode = RemovePropW(h, key) as usize;
        if mode == 1 || mode == 2 {
            ShowWindowAsync(
                h,
                if mode == 2 {
                    SW_SHOWMINNOACTIVE
                } else {
                    SW_SHOWNA
                },
            );
        }
    }
}
pub fn recover(pid: u32) {
    unsafe extern "system" fn visit(h: HWND, l: LPARAM) -> i32 {
        unpark(h, l as *const u16);
        1
    }
    let key = tag(pid);
    unsafe {
        EnumWindows(Some(visit), key.as_ptr() as isize);
    }
}
fn same(a: &Window, b: &Window) -> bool {
    a.pid == b.pid && a.h == b.h
}
pub fn filter(list: &mut Vec<Window>) {
    SPACES.with_borrow_mut(|s| {
        s.pinned.retain(Window::valid);
        s.parked.retain(|p| unsafe {
            if !p.win.valid() || !parked(p.win.h) {
                return false;
            }
            if IsWindowVisible(p.win.h) != 0 && p.at.elapsed().as_millis() > 500 {
                RemovePropW(p.win.h, tag(std::process::id()).as_ptr());
                return false;
            }
            true
        });
        list.retain(|w| !s.parked.iter().any(|p| same(w, &p.win)));
    });
}
fn restore(list: Vec<Parked>) {
    let key = tag(std::process::id());
    for p in list.into_iter().rev().filter(|p| p.win.valid()) {
        unpark(p.win.h, key.as_ptr());
    }
}
pub fn restore_all() {
    restore(SPACES.with_borrow_mut(|s| std::mem::take(&mut s.parked)));
}
impl Spaces {
    fn park(&mut self, windows: Vec<Window>, desktop: usize) {
        for win in windows.into_iter().filter(Window::valid) {
            if self.pinned.iter().any(|p| same(p, &win)) {
                continue;
            }
            let key = tag(std::process::id());
            unsafe {
                let mode = if IsIconic(win.h) != 0 { 2usize } else { 1 };
                if SetPropW(win.h, key.as_ptr(), mode as HANDLE) == 0 {
                    continue;
                }
                if ShowWindowAsync(win.h, SW_HIDE) == 0 {
                    RemovePropW(win.h, key.as_ptr());
                    continue;
                }
            }
            self.parked.push(Parked {
                win,
                desktop,
                at: std::time::Instant::now(),
            });
        }
    }
    fn change(&mut self, cmd: Command, current: Vec<Window>) -> Vec<Parked> {
        let next = match cmd {
            Command::New if self.count < 16 => {
                self.count += 1;
                self.count - 1
            }
            Command::Close if self.count > 1 => {
                self.count -= 1;
                for p in &mut self.parked {
                    if p.desktop > self.current {
                        p.desktop -= 1;
                    }
                }
                self.current.saturating_sub(1)
            }
            Command::Select(n) if n < self.count => n,
            Command::Previous => self.current.saturating_sub(1),
            Command::Next => (self.current + 1).min(self.count - 1),
            Command::Pin(windows, on) => {
                self.pinned.retain(|p| !windows.iter().any(|w| same(p, w)));
                if on {
                    self.pinned.extend(windows);
                }
                return vec![];
            }
            Command::Move(windows, n) if n < self.count && n != self.current => {
                self.park(windows, n);
                return vec![];
            }
            _ => return vec![],
        };
        if !matches!(cmd, Command::Close) {
            if next == self.current {
                return vec![];
            }
            self.park(current, self.current);
        }
        self.current = next;
        self.parked.extract_if(.., |p| p.desktop == next).collect()
    }
}
pub fn apply(cmd: Command) {
    if !state(|s| s.standalone) {
        return;
    }
    dock::tick();
    let current = state(|s| {
        s.bar
            .groups
            .iter()
            .flat_map(|g| g.windows.clone())
            .collect()
    });
    dock::forget_minimized();
    restore(SPACES.with_borrow_mut(|s| s.change(cmd, current)));
    dock::tick();
}
pub fn menu(items: &mut Vec<Item>) {
    let mut choices = SPACES.with_borrow(|s| {
        (0..s.count)
            .map(|id| {
                row(
                    if id == s.current {
                        "\u{e73e}"
                    } else {
                        "\u{e7f4}"
                    },
                    &format!("Desktop {}", id + 1),
                    Action::Space(Command::Select(id)),
                )
            })
            .collect::<Vec<_>>()
    });
    let count = choices.len();
    if count < 16 {
        choices.push(row("\u{e710}", "New desktop", Action::Space(Command::New)));
    }
    if count > 1 {
        choices.push(row(
            "\u{e711}",
            "Close current desktop",
            Action::Space(Command::Close),
        ));
    }
    choices.append(items);
    *items = choices;
}
pub fn move_items(items: &mut Vec<Item>, windows: &[Window]) {
    SPACES.with_borrow(|s| {
        let pinned = windows.iter().any(|w| s.pinned.iter().any(|p| same(p, w)));
        items.push(row(
            "\u{e718}",
            if pinned {
                "Only on this desktop"
            } else {
                "Show on all desktops"
            },
            Action::Space(Command::Pin(windows.to_vec(), !pinned)),
        ));
        if pinned {
            return;
        }
        for id in (0..s.count).filter(|&id| id != s.current) {
            items.push(row(
                "\u{e7f4}",
                &format!("Move to desktop {}", id + 1),
                Action::Space(Command::Move(windows.to_vec(), id)),
            ));
        }
    })
}
#[test]
fn desktop_bounds() {
    let mut s = Spaces {
        count: 1,
        current: 0,
        parked: vec![],
        pinned: vec![],
    };
    for _ in 0..20 {
        s.change(Command::New, vec![]);
    }
    assert_eq!((s.current, s.count), (15, 16));
    s.change(Command::Select(0), vec![]);
    s.change(Command::Close, vec![]);
    assert_eq!((s.current, s.count), (0, 15));
    for _ in 0..20 {
        s.change(Command::Close, vec![]);
    }
    assert_eq!((s.current, s.count), (0, 1));
}

#[test]
fn recovery_marks_only_own_windows() {
    unsafe {
        let h = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            wide("STATIC").as_ptr(),
            null(),
            WS_POPUP,
            -200,
            -200,
            1,
            1,
            null_mut(),
            null_mut(),
            null_mut(),
            null(),
        );
        assert!(!h.is_null());
        let pid = std::process::id();
        assert_ne!(
            SetPropW(
                h,
                tag(pid).as_ptr(),
                std::ptr::dangling_mut::<std::ffi::c_void>()
            ),
            0
        );
        recover(pid.wrapping_add(1));
        assert!(parked(h));
        recover(pid);
        assert!(!parked(h));
        DestroyWindow(h);
    }
}
