// The system shell owns Task View in companion mode. In standalone mode,
// minimize inactive windows so even a crash leaves them accessible via Alt+Tab.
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
}
struct Parked {
    win: Window,
    desktop: usize,
    restore: bool,
    at: std::time::Instant,
}
struct Spaces {
    count: usize,
    current: usize,
    parked: Vec<Parked>,
}
thread_local! {
    static SPACES:RefCell<Spaces>=const{RefCell::new(Spaces{count:1,current:0,parked:vec![]})};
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
pub fn filter(list: &mut Vec<Window>) {
    SPACES.with_borrow_mut(|s| {
        // A window restored externally joins the current desktop.
        s.parked.retain(|p| {
            p.win.valid() && (unsafe { IsIconic(p.win.h) != 0 } || p.at.elapsed().as_millis() < 650)
        });
        list.retain(|w| {
            !s.parked
                .iter()
                .any(|p| w.h == p.win.h && w.pid == p.win.pid)
        });
    });
}
fn restore(list: Vec<Parked>) {
    for p in list
        .into_iter()
        .rev()
        .filter(|p| p.restore && p.win.valid())
    {
        unsafe {
            ShowWindowAsync(p.win.h, SW_RESTORE);
        }
    }
}
pub fn restore_all() {
    restore(SPACES.with_borrow_mut(|s| std::mem::take(&mut s.parked)));
}
impl Spaces {
    fn park(&mut self, windows: Vec<Window>, desktop: usize) {
        for win in windows.into_iter().filter(Window::valid) {
            let restore = unsafe { IsIconic(win.h) == 0 };
            if restore {
                unsafe {
                    ShowWindowAsync(win.h, SW_SHOWMINNOACTIVE);
                }
            }
            self.parked.push(Parked {
                win,
                desktop,
                restore,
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
    if !state(|s| s.standalone || s.tray_preview) {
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
