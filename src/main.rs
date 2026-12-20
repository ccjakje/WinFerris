// Copyright (C) 2026 ccjakje
// SPDX-License-Identifier: GPL-3.0-only
#![windows_subsystem = "windows"]
use std::{
    cell::RefCell,
    path::Path,
    ptr::{null, null_mut},
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::{Dwm::*, Gdi::*},
    Storage::FileSystem::*,
    System::{Com::*, DataExchange::*, LibraryLoader::*, Memory::*, SystemInformation::*},
    UI::{
        Controls::MARGINS, HiDpi::*, Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*,
    },
};
mod draw;
mod inventory;
mod manager;
mod metrics;
const MANAGER: usize = 6;
mod system;
mod ui;
use draw::*;
use system::*;
const FILES: usize = 0;
const DOCK: usize = 1;
const TRAY: usize = 2;
const START: usize = 3;
const CONTROL: usize = 4;
const MENU: usize = 5;
#[derive(Clone)]
enum Action {
    Show(usize),
    Files,
    ReloadPins,
    Run(String),
    Open(String),
    Back,
    Forward,
    Up,
    Refresh,
    Max,
    Min,
    Hide,
    Search,
    Quit,
    All,
    Volume,
    Media(u8),
    Manager,
    Sort(usize),
    SelectProcess(u32, u64),
    Pause,
    Eco,
    DetailsIO,
    Section(usize),
    ToggleSidebar,
    Resource(usize),
    Expand(u32),
    ClearHistory,
    Pick(String),
    RunTask,
    CloseApp,
    Tasks,
    Reveal,
    Props,
    Terminal,
    Copy,
}
#[derive(Default)]
struct State {
    manager: manager::Manager,
    win: [HWND; 7],
    entering: Option<std::time::Instant>,
    motion: [Option<std::time::Instant>; 7],
    glass: [bool; 7],

    mouse: [(i32, i32); 7],
    hits: [Vec<(R, Action)>; 7],
    folders: Vec<String>,
    drives: Vec<(String, String, u64, u64)>,
    pins: Vec<Pin>,
    dock: Vec<Pin>,
    dock_offset: usize,
    loading: bool,
    pin_error: bool,
    pending: Option<std::sync::mpsc::Receiver<Option<StartLayout>>>,
    apps: Vec<(String, String)>,
    recent: Vec<String>,
    dir: String,
    entries: Vec<(String, String, bool)>,
    error: Option<String>,
    back: Vec<String>,
    forward: Vec<String>,
    scroll: usize,
    filter: String,
    selected: String,
    all: bool,
    search: String,
    scroll_start: usize,
    vol: Option<i32>,
    restore: Option<RECT>,
}
impl State {
    fn matches(&self) -> impl Iterator<Item = &(String, String)> {
        let q = self.search.to_lowercase();
        self.apps
            .iter()
            .filter(move |e| e.0.to_lowercase().contains(&q))
    }
    fn filtered(&self) -> impl Iterator<Item = &(String, String, bool)> {
        let q = self.filter.to_lowercase();
        self.entries
            .iter()
            .filter(move |e| e.0.to_lowercase().contains(&q))
    }
    fn load(&mut self, path: String) {
        self.selected.clear();
        self.filter.clear();
        self.scroll = 0;
        self.error = None;
        self.dir = path;
        self.entries = if self.dir.is_empty() {
            self.drives = drives();
            vec![]
        } else {
            list(&self.dir).unwrap_or_else(|e| {
                self.error = Some(e.to_string());
                vec![]
            })
        }
    }
    fn navigate(&mut self, path: String) {
        if self.dir != path {
            self.back.push(self.dir.clone());
            self.forward.clear();
        }
        self.load(path);
    }
    fn history(&mut self, back: bool) {
        let (src, dst) = if back {
            (&mut self.back, &mut self.forward)
        } else {
            (&mut self.forward, &mut self.back)
        };
        if let Some(p) = src.pop() {
            dst.push(self.dir.clone());
            self.load(p)
        }
    }
}
thread_local! {static STATE:RefCell<State>=RefCell::new(State::default());}
fn state<T>(f: impl FnOnce(&mut State) -> T) -> T {
    STATE.with(|s| f(&mut s.borrow_mut()))
}
fn redraw(h: HWND) {
    unsafe {
        InvalidateRect(h, null(), 0);
    }
}
fn animate(h: HWND, k: usize) {
    unsafe {
        let mut enabled = 0i32;
        if SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, (&raw mut enabled).cast(), 0) != 0
            && enabled != 0
        {
            STATE.with(|s| {
                if let Ok(mut s) = s.try_borrow_mut() {
                    s.motion[k] = Some(std::time::Instant::now());
                    SetTimer(h, 19, 16, None);
                }
            });
        }
        redraw(h)
    }
}
fn accent() -> u32 {
    unsafe {
        let (mut argb, mut opaque) = (0, 0);
        if DwmGetColorizationColor(&mut argb, &mut opaque) >= 0 {
            argb & 0xffffff
        } else {
            0x168afa
        }
    }
}
fn border(h: HWND, k: usize) {
    unsafe {
        let v = if k == FILES || k == MANAGER {
            accent().swap_bytes() >> 8
        } else {
            0xfffffffe
        };
        DwmSetWindowAttribute(h, DWMWA_BORDER_COLOR as u32, (&raw const v).cast(), 4);
    }
}
fn work() -> RECT {
    unsafe {
        let mut r = RECT::default();
        SystemParametersInfoW(SPI_GETWORKAREA, 0, (&raw mut r).cast(), 0);
        r
    }
}
fn dock_slots() -> usize {
    let r = work();
    ((r.right - r.left - 690) / 46).max(1) as usize
}
fn refresh_pins() {
    unsafe {
        if state(|s| s.loading) {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let h = state(|s| {
            s.loading = true;
            s.dock = taskbar();
            s.dock_offset = 0;
            s.pending = Some(rx);
            s.win[DOCK]
        });
        PostMessageW(h, WM_APP, 0, 0);
        SetTimer(h, 23, 100, None);
        std::thread::spawn(move || {
            let _ = tx.send(start_pins());
        });
    }
}
fn pin_rows(height: i32) -> usize {
    ((height - 290) / 85).clamp(1, 4) as usize
}
fn layout() -> [R; 7] {
    let r = work();
    let w = r.right - r.left;
    let h = r.bottom - r.top;
    let center = (r.left + r.right) / 2;
    let fw = (w * 72 / 100).clamp(780, 1260).min(w - 16);
    let fh = (h * 70 / 100).clamp(520, 790).min(h - 98);
    let mw = (w - 24).min(1280);
    let mh = (h - 96).min(1000);
    let sh = (h - 108).min(666);
    let dw = 20 + 46 * (3 + state(|s| s.dock.len().min(dock_slots())) as i32);
    let tx = r.right - 240;
    let ty = r.bottom - if center + dw / 2 + 8 > tx { 146 } else { 74 };
    [
        R(center - fw / 2, r.top + (h - 74 - fh) / 2, fw, fh),
        R(center - dw / 2, r.bottom - 74, dw, 60),
        R(tx, ty, 224, 60),
        R(center - 316, r.bottom - 90 - sh, 632, sh),
        R(r.right - 438, ty - 14 - 474, 422, 474),
        R(0, 0, 284, 248),
        R(center - mw / 2, r.top + (h - 74 - mh) / 2, mw, mh),
    ]
}
fn resize_start(h: HWND) {
    unsafe {
        if IsWindowVisible(h) == 0 {
            return;
        }
        let mut r = layout()[START];
        let height = state(|s| {
            if s.all || !s.search.is_empty() {
                r.3
            } else {
                r.3.min(312 + s.pins.len().div_ceil(5).max(1) as i32 * 85)
            }
        });
        r.0 += (r.2 - 550) / 2;
        r.1 += r.3 - height;
        SetWindowPos(
            h,
            null_mut(),
            r.0,
            r.1,
            550,
            height,
            SWP_NOACTIVATE | SWP_NOZORDER,
        );
        redraw(h);
    }
}
fn popup(k: usize) {
    unsafe {
        let windows = state(|s| s.win);
        let h = windows[k];
        for p in &windows[START..=MENU] {
            if *p != h {
                ShowWindow(*p, SW_HIDE);
            }
        }
        if k == CONTROL {
            let v = volume(None);
            state(|s| s.vol = v)
        }
        if k == START {
            state(|s| {
                s.search.clear();
                s.scroll_start = 0;
                s.all = false;
            })
        }
        let mut r = layout()[k];
        if k == START {
            let rows = state(|s| s.pins.len().div_ceil(5).max(1)) as i32;
            let nh = r.3.min(312 + rows * 85);
            r.1 += r.3 - nh;
            r.3 = nh;
            r.0 += (r.2 - 550) / 2;
            r.2 = 550;
        }
        if k == MENU {
            if state(|s| s.selected.is_empty()) {
                r.3 = 166;
                r.2 = 242;
            }
            let mut p = POINT::default();
            GetCursorPos(&mut p);
            let a = work();
            r.0 = p.x.clamp(a.left, a.right - r.2);
            r.1 = p.y.clamp(a.top, a.bottom - r.3);
        }
        SetWindowPos(h, HWND_TOPMOST, r.0, r.1, r.2, r.3, SWP_SHOWWINDOW);
        SetForegroundWindow(h);
        SetFocus(h);
        animate(h, k);
    }
}
fn action(k: usize, a: Action, x: i32) {
    unsafe {
        use Action::*;
        let wins = state(|s| s.win);
        let h = wins[if k == MANAGER { MANAGER } else { FILES }];
        if (START..=MENU).contains(&k) && !matches!(a, All | Volume | Media(_)) {
            ShowWindow(wins[k], SW_HIDE);
        }
        let navigation = k == FILES && matches!(a, Back | Forward | Up | Refresh | Open(_));
        match a {
            Manager => {
                let h = wins[MANAGER];
                state(|s| {
                    s.manager.update();
                    s.manager.paused = false;
                });
                ShowWindow(h, SW_RESTORE);
                SetForegroundWindow(h);
                redraw(h);
            }
            Sort(col) => state(|s| s.manager.sort(col)),
            SelectProcess(id, t) => state(|s| s.manager.selected = Some((id, t))),
            Section(i) => state(|s| {
                s.manager.section(i);
                s.manager.offset = 0;
                s.manager.selected = None;
            }),
            Resource(i) => state(|s| s.manager.resource = i),
            Expand(id) => state(|s| {
                s.manager.expanded = if s.manager.expanded == Some(id) {
                    None
                } else {
                    Some(id)
                };
                s.manager.offset = 0;
            }),
            Pick(key) => state(|s| s.manager.pick = key),
            ClearHistory => state(|s| s.manager.clear_history()),
            ToggleSidebar => state(|s| s.manager.collapsed = !s.manager.collapsed),
            RunTask => {
                keybd_event(VK_LWIN as u8, 0, 0, 0);
                keybd_event(b'R', 0, 0, 0);
                keybd_event(b'R', 0, KEYEVENTF_KEYUP, 0);
                keybd_event(VK_LWIN as u8, 0, KEYEVENTF_KEYUP, 0);
            }
            Eco => manager::efficiency(h),
            DetailsIO => {
                if state(|s| s.manager.remote.is_some()) {
                    state(|s| s.manager.remote = None)
                } else {
                    let remote = metrics::Channel::launch(h);
                    state(|s| s.manager.remote = remote);
                }
            }
            Pause => state(|s| s.manager.paused = !s.manager.paused),
            CloseApp => manager::close_window(h),
            Quit => PostQuitMessage(0),
            Hide => {
                ShowWindow(h, SW_HIDE);
            }
            Min => {
                ShowWindow(h, SW_MINIMIZE);
            }
            Max => {
                let mut rect = RECT::default();
                GetWindowRect(h, &mut rect);
                let r = state(|s| {
                    let restore = if k == MANAGER {
                        &mut s.manager.restore
                    } else {
                        &mut s.restore
                    };
                    restore.take().unwrap_or_else(|| {
                        *restore = Some(rect);
                        let mut r = work();
                        r.bottom -= 84;
                        r
                    })
                });
                MoveWindow(h, r.left, r.top, r.right - r.left, r.bottom - r.top, 1);
            }
            Back | Forward => state(|s| s.history(matches!(a, Back))),
            Up => state(|s| {
                s.navigate(
                    Path::new(&s.dir)
                        .parent()
                        .map(|p| p.display().to_string())
                        .unwrap_or_default(),
                )
            }),
            Refresh => state(|s| s.load(s.dir.clone())),
            Search => state(|s| {
                s.filter.clear();
                s.scroll = 0;
            }),
            All => {
                state(|s| {
                    s.all = !s.all && s.search.is_empty();
                    s.search.clear();
                    s.scroll_start = 0;
                });
                resize_start(wins[START]);
            }
            Show(i) => popup(i),
            Files => {
                ShowWindow(h, SW_RESTORE);
                SetForegroundWindow(h);
            }
            ReloadPins => refresh_pins(),
            Run(p) if k == START && p == manager::executable() => action(k, Manager, x),
            Run(p) => launch(&p, None),
            Open(p) => {
                if !p.is_empty() {
                    state(|s| {
                        s.recent.retain(|v| v != &p);
                        s.recent.insert(0, p.clone());
                        s.recent.truncate(2);
                    })
                }
                if p.is_empty() || Path::new(&p).is_dir() {
                    state(|s| s.navigate(p));
                    animate(h, FILES);
                    ShowWindow(h, SW_SHOW);
                    SetForegroundWindow(h);
                } else {
                    launch(&p, None)
                }
            }
            Volume => {
                let v = volume(Some((x - 65) as f32 / 288.));
                state(|s| s.vol = v);
            }
            Media(v) => {
                keybd_event(v, 0, 0, 0);
                keybd_event(v, 0, KEYEVENTF_KEYUP, 0);
            }
            Tasks => {
                keybd_event(VK_LWIN as u8, 0, 0, 0);
                keybd_event(VK_TAB as u8, 0, 0, 0);
                keybd_event(VK_TAB as u8, 0, KEYEVENTF_KEYUP, 0);
                keybd_event(VK_LWIN as u8, 0, KEYEVENTF_KEYUP, 0);
            }
            Copy => copy_path(h, &state(|s| s.selected.clone())),
            Terminal => {
                let p = state(|s| s.selected.clone());
                let path = Path::new(&p);
                let dir = if path.is_dir() {
                    path
                } else {
                    path.parent().unwrap_or(path)
                };
                launch(&system::terminal(), dir.to_str());
            }
            Reveal => {
                let p = state(|s| s.selected.clone());
                let path = Path::new(&p);
                if path.is_dir() {
                    launch(&p, None)
                } else if let Some(dir) = path.parent().and_then(Path::to_str) {
                    launch(dir, None)
                }
            }
            Props => {
                SHObjectProperties(
                    h,
                    SHOP_FILEPATH as u32,
                    wide(&state(|s| s.selected.clone())).as_ptr(),
                    null(),
                );
            }
        }
        redraw(h);
        if navigation {
            animate(h, FILES);
            state(|s| s.entering = s.motion[FILES]);
        }
        redraw(wins[k]);
        redraw(wins[DOCK]);
    }
}
fn input(k: usize, msg: &MSG) {
    unsafe {
        let h = msg.hwnd;
        let x = msg.lParam as i16 as i32;
        let y = (msg.lParam >> 16) as i16 as i32;
        let hit = || {
            state(|s| {
                s.hits[k]
                    .iter()
                    .rev()
                    .find(|e| e.0.contains(x, y))
                    .map(|e| e.1.clone())
            })
        };
        match msg.message {
            WM_LBUTTONDBLCLK if (k == FILES || k == MANAGER) && y < 30 && hit().is_none() => {
                action(k, Action::Max, x)
            }
            WM_LBUTTONDBLCLK if k == FILES => {
                if let Some(Action::Open(p)) = hit()
                    && !p.is_empty()
                    && state(|s| s.selected == p)
                    && !Path::new(&p).is_dir()
                {
                    action(k, Action::Open(p), x)
                }
            }
            WM_LBUTTONDOWN => {
                if k == FILES
                    && let Some(Action::Open(p)) = hit()
                    && !p.is_empty()
                    && !Path::new(&p).is_dir()
                {
                    state(|s| s.selected = p);
                    redraw(h);
                    return;
                }
                if let Some(a) = hit() {
                    action(k, a, x)
                } else if (k == FILES || k == MANAGER) && y < 42 {
                    ReleaseCapture();
                    SendMessageW(h, WM_NCLBUTTONDOWN, HTCAPTION as usize, 0);
                }
            }
            WM_RBUTTONUP if k == DOCK || k == TRAY => {
                state(|s| s.selected.clear());
                popup(MENU)
            }
            WM_RBUTTONUP if k == FILES => {
                let path = match hit() {
                    Some(Action::Open(p)) => p,
                    None if x >= 164 && y >= 78 => state(|s| s.dir.clone()),
                    _ => return,
                };
                if !path.is_empty() {
                    state(|s| s.selected = path);
                    redraw(h);
                    popup(MENU)
                }
            }
            WM_MOUSEMOVE => {
                let hover_changed = state(|s| {
                    let old = s.mouse[k];
                    s.mouse[k] = (x, y);
                    s.hits[k]
                        .iter()
                        .any(|(r, _)| r.contains(old.0, old.1) != r.contains(x, y))
                });
                let mut t = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: h,
                    dwHoverTime: 0,
                };
                TrackMouseEvent(&mut t);
                if k == CONTROL && msg.wParam & 1 != 0 && matches!(hit(), Some(Action::Volume)) {
                    action(k, Action::Volume, x)
                }
                if hover_changed {
                    animate(h, k);
                }
            }
            0x02A3 => {
                state(|s| s.mouse[k] = (-1, -1));
                redraw(h);
            }
            WM_MOUSEWHEEL => {
                let d: isize = if (msg.wParam >> 16) as i16 > 0 { -3 } else { 3 };
                state(|s| {
                    if k == DOCK {
                        s.dock_offset = s
                            .dock_offset
                            .saturating_add_signed(d.signum())
                            .min(s.dock.len().saturating_sub(dock_slots()));
                    } else if k == START {
                        let mut r = RECT::default();
                        GetClientRect(h, &mut r);
                        if s.all || !s.search.is_empty() {
                            s.scroll_start = s.scroll_start.saturating_add_signed(d).min(
                                s.matches()
                                    .count()
                                    .saturating_sub(((r.bottom - 202) / 40).max(1) as usize),
                            )
                        } else {
                            s.scroll_start = s
                                .scroll_start
                                .saturating_add_signed(d.signum())
                                .min(s.pins.len().div_ceil(5).saturating_sub(pin_rows(r.bottom)))
                        }
                    } else if k == MANAGER {
                        let mut r = RECT::default();
                        GetClientRect(h, &mut r);
                        s.manager.scroll(d, r.bottom);
                    } else if k == FILES {
                        let mut r = RECT::default();
                        GetClientRect(h, &mut r);
                        s.scroll = s.scroll.saturating_add_signed(d).min(
                            s.filtered()
                                .count()
                                .saturating_sub(((r.bottom - 115) / 29) as usize),
                        );
                    }
                });
                redraw(h);
            }
            WM_SYSKEYDOWN
                if k == MENU
                    && msg.wParam as u16 == VK_RETURN
                    && state(|s| !s.selected.is_empty()) =>
            {
                action(k, Action::Props, x)
            }
            WM_KEYDOWN => match msg.wParam as u16 {
                VK_RETURN if k == MENU && state(|s| !s.selected.is_empty()) => {
                    action(k, Action::Open(state(|s| s.selected.clone())), x)
                }
                VK_C if k == MENU
                    && GetKeyState(VK_CONTROL.into()) < 0
                    && state(|s| !s.selected.is_empty()) =>
                {
                    action(k, Action::Copy, x)
                }
                VK_ESCAPE => {
                    if k == MANAGER && state(|s| !s.manager.query.is_empty()) {
                        state(|s| {
                            s.manager.query.clear();
                            s.manager.offset = 0;
                        });
                        redraw(h);
                    } else if k == FILES && state(|s| !s.filter.is_empty()) {
                        action(k, Action::Search, x)
                    } else {
                        ShowWindow(h, SW_HIDE);
                    }
                }
                VK_F5 if k == MANAGER => {
                    state(|s| s.manager.update());
                    redraw(h);
                }
                VK_F5 if k == MENU && state(|s| !s.dir.is_empty() && s.selected == s.dir) => {
                    action(k, Action::Refresh, x)
                }
                VK_F5 if k == FILES => action(k, Action::Refresh, x),
                VK_RETURN if k == START => {
                    let p = state(|s| {
                        if s.search.is_empty() && !s.all {
                            None
                        } else {
                            s.matches().next().map(|a| a.1.clone())
                        }
                    });
                    if let Some(p) = p {
                        action(k, Pin::new(String::new(), p).action(), x)
                    }
                }
                VK_RETURN if k == FILES => {
                    if let Some(p) = state(|s| {
                        s.filtered()
                            .find(|e| {
                                e.1 == s.selected || (!s.filter.is_empty() && s.selected.is_empty())
                            })
                            .map(|e| e.1.clone())
                    }) {
                        action(k, Action::Open(p), x)
                    }
                }
                VK_BACK if k == FILES && state(|s| s.filter.is_empty()) => {
                    action(k, Action::Back, x)
                }
                _ => {}
            },
            WM_CHAR if k == MANAGER || k == FILES || k == START => {
                state(|s| {
                    let q = if k == MANAGER {
                        s.manager.offset = 0;
                        s.manager.selected = None;
                        &mut s.manager.query
                    } else if k == START {
                        s.scroll_start = 0;
                        &mut s.search
                    } else {
                        s.scroll = 0;
                        s.selected.clear();
                        &mut s.filter
                    };
                    if msg.wParam == 8 {
                        q.pop();
                    } else if let Some(ch) = char::from_u32(msg.wParam as u32)
                        && !ch.is_control()
                        && q.len() < 256
                    {
                        q.push(ch)
                    }
                });
                if k == START {
                    resize_start(h);
                }
                redraw(h);
            }
            _ => {}
        }
    }
}

unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        let k = GetWindowLongPtrW(h, GWLP_USERDATA) as usize;
        match m {
            WM_DWMCOLORIZATIONCOLORCHANGED | WM_THEMECHANGED => {
                border(h, k);
                redraw(h);
                DefWindowProcW(h, m, w, l)
            }
            WM_TIMER if w == 19 => {
                STATE.with(|s| {
                    if let Ok(mut s) = s.try_borrow_mut() {
                        if s.motion[k].is_none_or(|t| t.elapsed().as_millis() >= 145) {
                            s.motion[k] = None;
                            KillTimer(h, 19);
                        }
                        redraw(h);
                    }
                });
                0
            }
            WM_PAINT => {
                STATE.with(|s| {
                    if let Ok(mut s) = s.try_borrow_mut() {
                        paint(h, k, &mut s)
                    } else {
                        ValidateRect(h, null());
                    }
                });
                0
            }
            WM_SHOWWINDOW if k == MANAGER && w == 0 => {
                STATE.with(|s| {
                    if let Ok(mut s) = s.try_borrow_mut() {
                        s.manager.stop()
                    }
                });
                0
            }
            WM_ERASEBKGND => 1,
            WM_CLOSE => {
                if k == DOCK || k == TRAY {
                    PostQuitMessage(0)
                } else {
                    ShowWindow(h, SW_HIDE);
                }
                0
            }
            WM_ACTIVATE if w & 65535 == 0 && (START..=MENU).contains(&k) => {
                ShowWindow(h, SW_HIDE);
                0
            }
            WM_TIMER if k == MANAGER => {
                if IsWindowVisible(h) != 0 && IsIconic(h) == 0 {
                    STATE.with(|s| {
                        if let Ok(mut s) = s.try_borrow_mut()
                            && !s.manager.paused
                        {
                            s.manager.update();
                            redraw(h)
                        }
                    })
                }
                0
            }
            WM_TIMER if k == TRAY => {
                let windows = state(|s| s.win);
                for i in [FILES, MANAGER] {
                    border(windows[i], i);
                }
                redraw(h);
                0
            }
            WM_TIMER if k == DOCK && w == 23 => {
                STATE.with(|slot| {
                    if let Ok(mut s) = slot.try_borrow_mut()
                        && let Some(rx) = &s.pending
                    {
                        let result = match rx.try_recv() {
                            Ok(p) => p,
                            Err(std::sync::mpsc::TryRecvError::Empty) => return,
                            Err(_) => None,
                        };
                        s.loading = false;
                        s.pending = None;
                        s.pin_error = result.is_none();
                        if let Some(pins) = result {
                            s.pins = pins.pins;
                            s.apps = pins.apps;
                            s.scroll_start = 0;
                        }
                        KillTimer(h, 23);
                        PostMessageW(s.win[START], WM_APP + 1, 0, 0);
                    }
                });
                0
            }
            WM_TIMER if k == DOCK && w == 2 => {
                PostQuitMessage(0);
                0
            }
            WM_DISPLAYCHANGE | WM_SETTINGCHANGE if k == DOCK => {
                PostMessageW(h, WM_APP, 0, 0);
                0
            }
            n if n == WM_APP + 1 => {
                resize_start(h);
                0
            }
            WM_APP => {
                let wins = state(|s| s.win);
                for i in [FILES, MANAGER] {
                    border(wins[i], i);
                    redraw(wins[i]);
                }
                for i in [DOCK, TRAY] {
                    let r = layout()[i];
                    SetWindowPos(wins[i], HWND_TOPMOST, r.0, r.1, r.2, r.3, SWP_NOACTIVATE);
                    redraw(wins[i]);
                }
                0
            }
            _ => DefWindowProcW(h, m, w, l),
        }
    }
}
// This optional composition API is available on some Windows builds only.
// Resolve dynamically so the documented system backdrop remains a fallback.
unsafe fn enable_blur(h: HWND) -> bool {
    unsafe {
        #[repr(C)]
        struct Accent {
            state: i32,
            flags: u32,
            color: u32,
            animation: i32,
        }
        #[repr(C)]
        struct Data {
            attr: i32,
            policy: *mut Accent,
            len: usize,
        }
        let user = GetModuleHandleW(wide("user32.dll").as_ptr());
        let Some(proc) = GetProcAddress(user, c"SetWindowCompositionAttribute".as_ptr().cast())
        else {
            return false;
        };
        let apply: unsafe extern "system" fn(HWND, *mut Data) -> i32 = std::mem::transmute(proc);
        let mut policy = Accent {
            state: 3,
            flags: 0,
            color: 0,
            animation: 0,
        };
        apply(
            h,
            &mut Data {
                attr: 19,
                policy: &mut policy,
                len: size_of::<Accent>(),
            },
        ) != 0
    }
}
fn main() {
    if let Some(token) = std::env::args()
        .nth(1)
        .and_then(|a| a.strip_prefix("--io-monitor=").map(str::to_owned))
    {
        metrics::monitor(&token);
        return;
    }
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_SYSTEM_AWARE);
        CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32);
        let class = wide("WinRust.Desktop.v1");
        let existing = FindWindowW(class.as_ptr(), wide("WinRust").as_ptr());
        if !existing.is_null() {
            ShowWindow(existing, SW_RESTORE);
            SetForegroundWindow(existing);
            return;
        }
        let instance = GetModuleHandleW(null());
        let wc = WNDCLASSW {
            style: CS_DBLCLKS,
            lpfnWndProc: Some(proc),
            hInstance: instance,
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            lpszClassName: class.as_ptr(),
            ..Default::default()
        };
        if RegisterClassW(&wc) == 0 {
            return;
        }
        let mut apps = apps();
        apps.insert(0, ("WinRust Task Manager".into(), manager::executable()));
        let dock = taskbar();
        let folders = [
            FOLDERID_Desktop,
            FOLDERID_Documents,
            FOLDERID_Downloads,
            FOLDERID_Music,
            FOLDERID_Pictures,
            FOLDERID_Videos,
        ]
        .iter()
        .map(known)
        .collect();
        state(|s| {
            s.apps = apps;
            s.dock = dock;
            s.folders = folders;
            s.drives = drives();
            s.mouse = [(-1, -1); 7]
        });
        let smoke = std::env::args().any(|a| a == "--smoke");
        for (k, r) in layout().into_iter().enumerate() {
            let name = [
                "WinRust",
                "WinRust Dock",
                "WinRust Tray",
                "WinRust Start",
                "WinRust Control",
                "WinRust Menu",
                "WinRust Task Manager",
            ][k];
            let ex = if k == FILES || k == MANAGER {
                WS_EX_APPWINDOW
            } else {
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW
            };
            let h = CreateWindowExW(
                ex,
                class.as_ptr(),
                wide(name).as_ptr(),
                WS_POPUP
                    | if k == FILES || k == MANAGER {
                        WS_MINIMIZEBOX | WS_SYSMENU
                    } else {
                        0
                    },
                r.0,
                r.1,
                r.2,
                r.3,
                null_mut(),
                null_mut(),
                instance,
                null(),
            );
            if h.is_null() {
                panic!("CreateWindow {}", GetLastError())
            }
            SetWindowLongPtrW(h, GWLP_USERDATA, k as isize);
            let attr =
                |id: i32, v: u32| DwmSetWindowAttribute(h, id as u32, (&raw const v).cast(), 4);
            attr(DWMWA_USE_IMMERSIVE_DARK_MODE, 1);
            attr(DWMWA_WINDOW_CORNER_PREFERENCE, 2);
            border(h, k);
            let glass = DwmExtendFrameIntoClientArea(
                h,
                &MARGINS {
                    cxLeftWidth: -1,
                    cxRightWidth: -1,
                    cyTopHeight: -1,
                    cyBottomHeight: -1,
                },
            ) >= 0
                && (enable_blur(h) || attr(DWMWA_SYSTEMBACKDROP_TYPE, 3) >= 0);

            state(|s| {
                s.win[k] = h;
                s.glass[k] = glass
            });
            if k < START {
                ShowWindow(
                    h,
                    if k == FILES {
                        SW_SHOW
                    } else {
                        SW_SHOWNOACTIVATE
                    },
                );
                UpdateWindow(h);
            }
            if k == MANAGER {
                SetTimer(h, 3, 1000, None);
            }
            if k == TRAY {
                SetTimer(h, 1, 10000, None);
            }
            if k == DOCK && smoke {
                SetTimer(h, 2, 6500, None);
            }
        }
        refresh_pins();
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            if let Some(k) = state(|s| s.win.iter().position(|&h| h == msg.hwnd)) {
                input(k, &msg);
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        state(|s| s.manager.stop());
        for h in state(|s| s.win) {
            DestroyWindow(h);
        }
        draw::shutdown();
        CoUninitialize();
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn usage() {
        assert_eq!(ui::used(153, 830), 677. / 830.);
        assert_eq!(ui::used(0, 0), 0.);
        assert_eq!(ui::used(900, 830), 0.);
    }
    #[test]
    fn filters() {
        let mut s = State {
            entries: vec![
                ("Dokumenty".into(), "a".into(), true),
                ("Rust.txt".into(), "b".into(), false),
            ],
            filter: "RUST".into(),
            apps: vec![("Visual Studio Code".into(), "code.lnk".into())],
            search: "code".into(),
            ..Default::default()
        };
        assert_eq!(s.filtered().count(), 1);
        assert_eq!(s.matches().count(), 1);
        s.search = "missing".into();
        assert_eq!(s.matches().count(), 0);
    }
    #[test]
    fn history() {
        let mut s = State::default();
        let p = std::env::current_dir().unwrap();
        let a = p.display().to_string();
        let b = p.join("src").display().to_string();
        s.navigate(a.clone());
        s.navigate(b.clone());
        s.history(true);
        assert_eq!(s.dir, a);
        s.history(false);
        assert_eq!(s.dir, b);
        s.history(true);
        s.navigate(p.join("target").display().to_string());
        assert!(s.forward.is_empty());
    }
    #[test]
    fn edges() {
        let r = R(5, 6, 40, 30);
        assert!(r.contains(5, 6));
        assert!(!r.contains(45, 6));
        assert!(!r.contains(5, 36));
    }
}
