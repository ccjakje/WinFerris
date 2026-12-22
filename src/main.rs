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
mod dock;
mod draw;
mod filemenu;
mod inventory;
mod keys;
mod manager;
mod metrics;
mod notifications;
mod resize;
mod shellwin;
mod spaces;
const MANAGER: usize = 6;
const SURFACE: usize = 7;
const NOTICE: usize = 8;
const SUBMENU: usize = 9;
mod properties;
const COUNT: usize = 10;
mod system;
mod tray;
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
    Notices,
    PowerMenu,
    Power(usize),
    BarOptions,
    Arrange(u8),
    AdminTerminal,
    History,
    Space(spaces::Command),
    ReadNotice(u64),
    Dismiss,
    ClearNotices,
    Listen,
    DockItem(usize),
    Focus(dock::Window),
    PinApp(String, bool),
    CloseGroup(Vec<dock::Window>),
    End(dock::Window, String),
    Browser(String, &'static str),
    Settings,
    Preference(usize),
    Alpha(i32),
    Overflow,
    Notify(u64),
    HidePopup,
    More,
    ShellVerb(u32),
    OpenWith,
    With(usize),
    NewWindow(String),
    Zip(String),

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
    Setup,
    CloseApp,
    Startup(bool),
    TaskDetails(u32, u64),
    TaskPath(String),
    TaskProps(String),
    TaskCopy(String),
    TaskRefresh,
    Service(String, inventory::service::Operation),
    EngineMenu(usize),
    EngineChoice(usize, String),
    Desktop,
    DeskRefresh,
    DeskSort,
    DeskView,
    Tasks,
    Reveal,
    Props,
    Terminal,
    Copy,
}
#[derive(Default)]
struct State {
    files_only: bool,
    manager: manager::Manager,
    standalone: bool,
    tray_preview: bool,
    tray_open: bool,
    tray_icons: Vec<u64>,
    connected: bool,
    muted: bool,
    desktop: Vec<(String, String, bool)>,
    desk_offset: usize,
    desk_selection: String,
    desk_menu: bool,
    large_desktop: bool,
    reverse_desktop: bool,
    run_mode: bool,
    win: [HWND; COUNT],
    entering: Option<std::time::Instant>,
    motion: [Option<std::time::Instant>; COUNT],
    glass: [bool; COUNT],

    mouse: [(i32, i32); COUNT],
    hits: [Vec<(R, Action)>; COUNT],
    folders: Vec<String>,
    drives: Vec<(String, String, u64, u64)>,
    pins: Vec<Pin>,
    bar: dock::Dock,
    icons: std::collections::HashMap<String, String>,
    dock_offset: usize,
    menu_offset: usize,
    file_menu: Option<filemenu::Menu>,
    loading: bool,
    pin_error: bool,
    import_disabled: bool,
    pending: Option<std::sync::mpsc::Receiver<Option<StartLayout>>>,
    apps: Vec<(String, String)>,
    recent: Vec<String>,
    dir: String,
    folder_title: String,
    folder_icon: String,
    entries: Vec<(String, String, bool)>,
    error: Option<String>,
    back: Vec<String>,
    forward: Vec<String>,
    scroll: usize,
    filter: String,
    selected: String,
    editor: HWND,
    editing: String,
    all: bool,
    search: String,
    scroll_start: usize,
    vol: Option<i32>,
}
impl State {
    fn load_desktop(&mut self) {
        self.desktop = list(&self.folders[0]).unwrap_or_default();
        self.desktop
            .extend(list(&known(&FOLDERID_PublicDesktop)).unwrap_or_default());
        self.desktop
            .retain(|(n, _, _)| !n.eq_ignore_ascii_case("desktop.ini"));
        self.desktop
            .sort_by_cached_key(|e| (!e.2, e.0.to_lowercase()));
        if self.reverse_desktop {
            self.desktop.reverse();
        }
        self.desk_offset = 0;
        self.desk_selection.clear();
    }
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
        if !self.win[FILES].is_null() {
            unsafe {
                PostMessageW(self.win[FILES], WM_APP + 17, 0, 0);
            }
        }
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
    if h.is_null() {
        return;
    }
    unsafe {
        InvalidateRect(h, null(), 0);
    }
}
fn animate(h: HWND, k: usize) {
    if h.is_null() {
        return;
    }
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
fn refresh_pins() {
    unsafe {
        if std::env::args().any(|a| a == "--smoke") {
            let h = state(|s| {
                s.bar.reload();
                s.win[DOCK]
            });
            PostMessageW(h, WM_APP, 0, 0);
            return;
        }
        if state(|s| s.loading) {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let h = state(|s| {
            s.loading = true;
            s.bar.reload();
            s.dock_offset = 0;
            s.pending = Some(rx);
            s.win[DOCK]
        });
        PostMessageW(h, WM_APP, 0, 0);
        let offline = state(|s| {
            s.standalone || s.import_disabled || std::env::args().any(|a| a == "--no-powershell")
        });
        SetTimer(h, 23, 100, None);
        std::thread::spawn(move || {
            let _ = tx.send(start_pins(offline));
        });
    }
}
fn pin_rows(height: i32) -> usize {
    ((height - 290) / 85).clamp(1, 4) as usize
}
fn layout() -> [R; COUNT] {
    layout_on(work())
}
fn layout_on(r: RECT) -> [R; COUNT] {
    let w = r.right - r.left;
    let h = r.bottom - r.top;
    let center = (r.left + r.right) / 2;
    let fw = (w * 72 / 100).clamp(780, 1260).min(w - 16);
    let fh = (h * 70 / 100).clamp(520, 790).min(h - 98);
    let mw = (w - 24).min(1280);
    let mh = (h - 96).min(1000);
    let sh = (h - 108).min(666);
    let dw = state(|s| s.bar.span(w));
    let (floating, bh) = state(|s| (s.bar.floating, s.bar.pixels()));
    let taskbar = if floating {
        R(center - dw / 2, r.bottom - bh - 12, dw, bh)
    } else {
        R(r.left, r.bottom - bh, w, bh)
    };
    let tray_width = state(|s| s.bar.tray_width);
    let tx = r.right - 240 - tray_width;
    let ty = r.bottom
        - if !floating {
            bh
        } else if center + dw / 2 + 8 > tx {
            2 * bh + 20
        } else {
            bh + 12
        };
    [
        R(center - fw / 2, r.top + (h - 74 - fh) / 2, fw, fh),
        taskbar,
        R(tx, ty, 224 + tray_width, bh),
        R(center - 316, taskbar.1 - 12 - sh, 632, sh),
        R(r.right - 438, ty - 14 - 474, 422, 474),
        R(0, 0, 284, 290),
        R(center - mw / 2, r.top + (h - 74 - mh) / 2, mw, mh),
        R(r.left, r.top, w, h),
        R(r.right - 378, taskbar.1 - 128, 364, 116),
        R(0, 0, 254, 100),
    ]
}
fn resize_start(h: HWND) {
    unsafe {
        if IsWindowVisible(h) == 0 {
            return;
        }
        let mut r = layout_on(area(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST)))[START];
        let height = state(|s| {
            if s.run_mode {
                220
            } else if s.all || !s.search.is_empty() {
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
            if !p.is_null() && *p != h {
                ShowWindow(*p, SW_HIDE);
            }
        }
        if k == CONTROL {
            let v = volume(None);
            state(|s| s.vol = v)
        }
        if k == START {
            state(|s| {
                s.run_mode = false;
                s.search.clear();
                s.scroll_start = 0;
                s.all = false;
            })
        }
        let screen = pointer_area();
        let mut r = layout_on(screen)[k];
        if k == START {
            let rows = state(|s| s.pins.len().div_ceil(5).max(1)) as i32;
            let nh = r.3.min(312 + rows * 85);
            r.1 += r.3 - nh;
            r.3 = nh;
            r.0 += (r.2 - 550) / 2;
            r.2 = 550;
        }
        if k == MENU {
            if let Some(height) = state(|s| s.manager.context_height()) {
                r.2 = 265;
                r.3 = height;
            } else if state(|s| s.desk_menu) {
                r.3 = 235;
                r.2 = 310;
            } else if let Some(height) =
                state(|s| (!s.bar.menu.is_empty()).then(|| dock::height(&s.bar.menu)))
            {
                r.3 = height;
                r.2 = state(|s| dock::menu_width(&s.bar.menu));
            } else if let Some(height) = state(|s| s.file_menu.as_ref().map(filemenu::Menu::height))
            {
                r.2 = state(|s| s.file_menu.as_ref().map_or(316, filemenu::Menu::width));
                r.3 = height;
            } else if state(|s| s.selected.is_empty()) {
                r.3 = if state(|s| s.standalone) { 238 } else { 202 };
                r.2 = 242;
            }
            let mut p = POINT::default();
            GetCursorPos(&mut p);
            let a = screen;
            r.3 = r.3.min(a.bottom - a.top);
            r.2 = r.2.min(a.right - a.left);
            let dock_menu =
                state(|s| s.selected.is_empty() && !s.desk_menu && s.manager.commands.is_empty());
            if dock_menu {
                if state(|s| dock::is_history(&s.bar.menu)) {
                    r.3 = r.3.min((layout_on(a)[DOCK].1 - a.top - 24).clamp(120, 620));
                    p.x = a.right - r.2 - 14;
                } else {
                    p.x -= r.2 / 2;
                }
                p.y = layout_on(a)[DOCK].1 - 8 - r.3;
            }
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
        if k == MENU && state(|s| !s.manager.commands.is_empty()) {
            ShowWindow(wins[MENU], SW_HIDE);
            action(MANAGER, a, x);
            return;
        }
        let h = wins[if k == MANAGER { MANAGER } else { FILES }];
        if matches!(a, OpenWith) {
            filemenu::submenu(true);
            return;
        }
        let k = if k == SUBMENU { MENU } else { k };
        let file_menu = if k == MENU {
            state(|s| s.file_menu.take())
        } else {
            None
        };
        if (START..=MENU).contains(&k)
            && !matches!(
                a,
                All | Volume | Media(_) | Alpha(_) | Preference(_) | Notify(_)
            )
        {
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
            Setup => {
                if let Ok(mut path) = std::env::current_exe() {
                    path.set_file_name("WinFerris-Setup.exe");
                    launch(&path.display().to_string(), None);
                }
            }
            RunTask => {
                popup(START);
                state(|s| s.run_mode = true);
                resize_start(wins[START]);
            }
            Eco => manager::efficiency(h),
            DetailsIO => {
                if state(|s| s.manager.remote.is_some()) {
                    state(|s| s.manager.remote = None)
                } else {
                    let remote = metrics::Channel::launch(h);
                    if remote.is_none() {
                        MessageBoxW(h,wide("Monitoring was not started. Windows requires administrator approval for per-process disk and network events.").as_ptr(),wide("WinFerris Task Manager").as_ptr(),MB_OK);
                    }
                    state(|s| s.manager.remote = remote);
                }
            }
            Pause => state(|s| s.manager.paused = !s.manager.paused),
            Startup(enabled) => manager::context::set_startup(h, enabled),
            TaskDetails(pid, t) => state(|s| s.manager.details(pid, t)),
            EngineMenu(i) => manager::context::show(Some(EngineMenu(i))),
            EngineChoice(i, name) => state(|s| s.manager.engine_slots[i] = Some(name)),
            Service(name, op) => inventory::service::request(h, name, op),
            TaskRefresh => state(|s| s.manager.refresh()),
            TaskPath(p) => {
                state(|s| s.selected = p);
                action(FILES, Reveal, 0);
            }
            TaskCopy(p) => copy_path(h, &p),
            TaskProps(p) => {
                properties::open(h, p);
            }
            CloseApp => manager::end_task(h),
            Quit => PostQuitMessage(0),
            Hide => {
                PostMessageW(h, WM_CLOSE, 0, 0);
            }
            Min => {
                ShowWindow(h, SW_MINIMIZE);
            }
            Max => {
                ShowWindow(
                    h,
                    if IsZoomed(h) != 0 {
                        SW_RESTORE
                    } else {
                        SW_MAXIMIZE
                    },
                );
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
            Show(i) => {
                if IsWindowVisible(wins[i]) != 0 {
                    ShowWindow(wins[i], SW_HIDE);
                } else {
                    popup(i)
                }
            }
            Files => {
                ShowWindow(h, SW_RESTORE);
                SetForegroundWindow(h);
            }
            Space(cmd) => spaces::apply(cmd),
            History => tray::history(),
            ReadNotice(id) => tray::read_notice(id),
            Dismiss => tray::finish(NIN_BALLOONHIDE),
            Listen => notifications::request(),
            ClearNotices => tray::clear(),
            Notices => {
                MessageBoxW(
                    h,
                    wide(include_str!("../THIRD-PARTY-NOTICES.txt")).as_ptr(),
                    wide("WinFerris - Third-party notices").as_ptr(),
                    MB_OK,
                );
            }
            PowerMenu => dock::power_menu(),
            Power(i) => dock::power(i),
            BarOptions => dock::options(),
            Arrange(i) => dock::arrange(i),
            AdminTerminal => {
                let wt =
                    Path::new(&known(&FOLDERID_LocalAppData)).join(r"Microsoft\WindowsApps\wt.exe");
                if ShellExecuteW(
                    h,
                    wide("runas").as_ptr(),
                    wide(&wt.to_string_lossy()).as_ptr(),
                    null(),
                    null(),
                    SW_SHOWNORMAL,
                ) as usize
                    <= 32
                {
                    filemenu::error(h, "Could not start Windows Terminal as administrator.");
                }
            }
            ReloadPins => {
                state(|s| s.import_disabled = false);
                refresh_pins()
            }
            DockItem(i) => dock::click(i, false),
            Focus(w) => w.activate(false),
            PinApp(path, on) => dock::change(6, Some((path, on))),
            CloseGroup(group) => {
                for win in group {
                    win.close();
                }
            }
            End(w, path) => dock::end(w, path),
            Settings => dock::settings(),
            Overflow => tray::overflow(),
            Notify(serial) => tray::send(serial, false, false),
            Alpha(delta) => dock::change_alpha(delta),
            Preference(option) => dock::change(option, None),
            HidePopup => {}
            OpenWith => {}
            With(i) => {
                if let Some(menu) = file_menu
                    && menu.choose(h, i).is_err()
                    && i != usize::MAX
                {
                    filemenu::error(h, "Could not open this file with the selected application.");
                }
            }
            NewWindow(path) => {
                if std::env::current_exe()
                    .and_then(|exe| {
                        std::process::Command::new(exe)
                            .arg("--files-window")
                            .arg(path)
                            .spawn()
                    })
                    .is_err()
                {
                    filemenu::error(h, "Could not open a new window.");
                }
            }
            Zip(path) => filemenu::archive(h, path),
            ShellVerb(id) => {
                if let Some(menu) = file_menu {
                    menu.invoke(h, id);
                }
            }
            More if file_menu.is_some() => {
                if let Some(menu) = file_menu {
                    menu.more(h);
                }
            }
            More => {
                let (path, bg) = state(|s| {
                    if s.desk_menu {
                        (s.folders[0].clone(), true)
                    } else {
                        (s.selected.clone(), s.dir == s.selected)
                    }
                });
                filemenu::native_menu(h, &path, bg);
                state(|s| {
                    if s.standalone || s.tray_preview {
                        s.load_desktop();
                        redraw(s.win[SURFACE]);
                    }
                });
            }
            Browser(path, args) => {
                ShellExecuteW(
                    h,
                    null(),
                    wide(&path).as_ptr(),
                    wide(args).as_ptr(),
                    null(),
                    SW_SHOWNORMAL,
                );
            }
            Run(p) if k == START && p == manager::executable() => action(k, Manager, x),
            Run(p) => {
                if let Some(folder) = system::folder_target(&p) {
                    action(k, Open(folder), x)
                } else {
                    launch(&p, None)
                }
            }
            Open(p) => {
                let p = system::folder_target(&p).unwrap_or(p);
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
            Desktop => dock::desktop(),
            DeskRefresh | DeskSort | DeskView => {
                state(|s| {
                    if matches!(a, DeskSort) {
                        s.reverse_desktop = !s.reverse_desktop;
                    }
                    if matches!(a, DeskView) {
                        s.large_desktop = !s.large_desktop;
                    }
                    s.load_desktop();
                });
                redraw(wins[SURFACE]);
            }
            Tasks => dock::switcher(),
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
                let parent = Path::new(&p)
                    .parent()
                    .map(|d| d.display().to_string())
                    .unwrap_or_default();
                action(k, Open(parent), x);
                let mut r = RECT::default();
                GetClientRect(h, &mut r);
                state(|s| {
                    if let Some(i) = s.entries.iter().position(|v| v.1 == p) {
                        s.scroll = i.saturating_sub(((r.bottom - 115) / 29).max(1) as usize / 2);
                    }
                    s.selected = p;
                });
            }
            Props => properties::open(h, state(|s| s.selected.clone())),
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
                s.bar
                    .hits
                    .get(&h)
                    .unwrap_or(&s.hits[k])
                    .iter()
                    .rev()
                    .find(|e| e.0.contains(x, y))
                    .map(|e| e.1.clone())
            })
        };
        match msg.message {
            WM_MBUTTONUP if k == DOCK => {
                if let Some(Action::DockItem(i)) = hit()
                    && let Some(a) = state(|s| s.bar.groups.get(i).map(dock::launcher))
                {
                    action(k, a, x)
                }
            }
            WM_LBUTTONDBLCLK if k == SURFACE => {
                if let Some(Action::Open(p)) = hit()
                    && state(|s| s.desk_selection == p)
                {
                    action(k, Action::Open(p), x)
                }
            }
            WM_LBUTTONDOWN if k == SURFACE => {
                let path = match hit() {
                    Some(Action::Open(p)) => p,
                    _ => String::new(),
                };
                state(|s| s.desk_selection = path);
                redraw(h);
            }
            WM_RBUTTONUP if k == SURFACE => {
                let item = hit();
                state(|s| {
                    s.tray_open = false;
                    s.bar.menu.clear();
                    s.desk_menu = item.is_none();
                    s.selected = match item {
                        Some(Action::Open(p)) => p,
                        _ => String::new(),
                    };
                    s.desk_selection = s.selected.clone();
                });
                redraw(h);
                let path = state(|s| s.desk_selection.clone());
                if path.is_empty() {
                    popup(MENU);
                } else {
                    filemenu::show(path, false);
                }
            }
            WM_LBUTTONDBLCLK if k == DOCK && !matches!(hit(), Some(Action::Notify(_))) => {}
            WM_LBUTTONDBLCLK if (k == FILES || k == MANAGER) && y < 30 && hit().is_none() => {
                action(k, Action::Max, x)
            }
            WM_LBUTTONDBLCLK if k == FILES => {
                if let Some(Action::Open(p)) = hit()
                    && !p.is_empty()
                    && state(|s| s.selected == p)
                    && x >= 164
                {
                    action(k, Action::Open(p), x)
                }
            }
            WM_LBUTTONDOWN => {
                if k == FILES
                    && let Some(Action::Open(p)) = hit()
                    && !p.is_empty()
                    && x >= 164
                {
                    state(|s| s.selected = p);
                    redraw(h);
                    return;
                }
                if let Some(a) = hit() {
                    action(k, a, x)
                } else if k == FILES && x >= 164 && y >= 78 {
                    state(|s| s.selected.clear());
                    redraw(h);
                } else if matches!(k, FILES | MANAGER) && y < 42 {
                    ReleaseCapture();
                    SendMessageW(h, WM_NCLBUTTONDOWN, HTCAPTION as usize, 0);
                }
            }
            WM_RBUTTONUP | WM_LBUTTONDBLCLK
                if k == MENU || matches!(hit(), Some(Action::Notify(_))) =>
            {
                if let Some(Action::Notify(serial)) = hit() {
                    if k == MENU {
                        ShowWindow(h, SW_HIDE);
                    }
                    tray::send(
                        serial,
                        msg.message == WM_RBUTTONUP,
                        msg.message == WM_LBUTTONDBLCLK,
                    );
                }
            }
            WM_RBUTTONUP if k == DOCK || k == TRAY => {
                if let Some(Action::DockItem(i)) = hit() {
                    dock::click(i, true);
                    return;
                }
                let mut rect = RECT::default();
                GetClientRect(h, &mut rect);
                let start = state(|s| s.bar.origin(rect.right) + 10);
                dock::quick(k == DOCK && (start..start + 42).contains(&x))
            }
            WM_RBUTTONUP if k == MANAGER => manager::context::show(hit()),
            WM_RBUTTONUP if k == FILES => {
                let path = match hit() {
                    Some(Action::Open(p)) => p,
                    None if x >= 164 && y >= 78 => state(|s| s.dir.clone()),
                    _ => return,
                };
                if !path.is_empty() {
                    state(|s| {
                        s.desk_menu = false;
                        s.tray_open = false;
                        s.bar.menu.clear();
                        s.selected = path
                    });
                    redraw(h);
                    let (p, bg) = state(|s| (s.selected.clone(), s.dir == s.selected && x >= 164));
                    filemenu::show(p, bg);
                }
            }
            WM_MOUSEMOVE => {
                if k == MENU
                    && let Some(a) = hit()
                {
                    filemenu::submenu(matches!(a, Action::OpenWith));
                }
                let hover_changed = state(|s| {
                    let old = s.mouse[k];
                    s.mouse[k] = (x, y);
                    s.bar
                        .hits
                        .get(&h)
                        .unwrap_or(&s.hits[k])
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
                        redraw(s.win[DOCK]);
                        for &(other, _) in &s.bar.mirrors {
                            redraw(other);
                        }
                        let mut rect = RECT::default();
                        GetClientRect(h, &mut rect);
                        s.dock_offset = s
                            .dock_offset
                            .saturating_add_signed(d.signum())
                            .min(s.bar.last_offset(rect.right));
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
                    } else if k == SURFACE {
                        let mut r = RECT::default();
                        GetClientRect(h, &mut r);
                        let (_, _, capacity) = ui::desktop_grid(s, r.right, r.bottom);
                        s.desk_offset = s
                            .desk_offset
                            .saturating_add_signed(d)
                            .min(s.desktop.len().saturating_sub(capacity));
                    } else if k == MENU {
                        let mut r = RECT::default();
                        GetClientRect(h, &mut r);
                        let max = s.file_menu.as_ref().map_or_else(
                            || dock::last_offset(&s.bar.menu, r.bottom),
                            |m| m.limit(r.bottom),
                        );
                        s.menu_offset = s
                            .menu_offset
                            .saturating_add_signed(
                                if s.file_menu.is_some() || dock::is_history(&s.bar.menu) {
                                    d.signum()
                                } else {
                                    d
                                },
                            )
                            .min(max);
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
                if matches!(k, MENU | FILES)
                    && msg.wParam as u16 == VK_RETURN
                    && state(|s| !s.selected.is_empty()) =>
            {
                action(k, Action::Props, x)
            }
            WM_KEYDOWN => match msg.wParam as u16 {
                VK_DELETE if k == MANAGER && state(|s| matches!(s.manager.page, 0 | 5)) => {
                    action(k, Action::CloseApp, x)
                }
                VK_F2 if k == MENU && state(|s| s.file_menu.is_some()) => {
                    ShowWindow(h, SW_HIDE);
                    begin_rename(state(|s| s.win[FILES]));
                }
                VK_F2 if k == FILES => begin_rename(h),
                VK_F10 if k == FILES && GetKeyState(VK_SHIFT.into()) < 0 => {
                    let p = state(|s| s.selected.clone());
                    if !p.is_empty() {
                        filemenu::native_menu(h, &p, false);
                    }
                }
                VK_L if k == FILES && GetKeyState(VK_CONTROL.into()) < 0 => {
                    action(k, Action::RunTask, x)
                }
                VK_LEFT | VK_RIGHT
                    if k == MENU
                        && state(|s| {
                            s.hits[k].iter().any(|(_, a)| matches!(a, Action::Alpha(_)))
                        }) =>
                {
                    dock::change_alpha(if msg.wParam as u16 == VK_LEFT { -1 } else { 1 })
                }
                VK_UP | VK_DOWN | VK_RETURN
                    if k == MENU
                        && state(|s| s.file_menu.is_some() || !s.manager.commands.is_empty()) =>
                {
                    filemenu::navigate(msg.wParam as u16)
                }
                VK_RETURN if k == MENU && state(|s| !s.selected.is_empty()) => {
                    action(k, Action::Open(state(|s| s.selected.clone())), x)
                }
                VK_RIGHT if k == MENU && state(|s| s.file_menu.is_some()) => {
                    filemenu::submenu(true)
                }
                VK_LEFT | VK_ESCAPE
                    if k == MENU && IsWindowVisible(state(|s| s.win[SUBMENU])) != 0 =>
                {
                    filemenu::submenu(false)
                }
                VK_C if matches!(k, MENU | FILES)
                    && GetKeyState(VK_CONTROL.into()) < 0
                    && state(|s| !s.selected.is_empty()) =>
                {
                    if GetKeyState(VK_SHIFT.into()) < 0 {
                        action(k, Action::Copy, x)
                    } else {
                        filemenu::copy_selected(k);
                    }
                }
                VK_ESCAPE if k == SURFACE => {
                    state(|s| s.desk_selection.clear());
                    redraw(h);
                }
                VK_F5 if k == SURFACE => action(k, Action::DeskRefresh, x),
                VK_RETURN if k == SURFACE => {
                    let p = state(|s| s.desk_selection.clone());
                    if !p.is_empty() {
                        action(k, Action::Open(p), x);
                    }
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
                    } else if k == FILES && state(|s| s.files_only) {
                        PostQuitMessage(0);
                    } else {
                        ShowWindow(h, SW_HIDE);
                    }
                }
                VK_F5 if k == MANAGER => {
                    state(|s| s.manager.refresh());
                    redraw(h);
                }
                VK_F5 if k == MENU && state(|s| !s.dir.is_empty() && s.selected == s.dir) => {
                    action(k, Action::Refresh, x)
                }
                VK_F5 if k == FILES => action(k, Action::Refresh, x),
                VK_RETURN if k == START && state(|s| s.run_mode) => {
                    let value = state(|s| s.search.trim().trim_matches('"').to_owned());
                    if !value.is_empty() {
                        if Path::new(&value).is_dir() {
                            action(k, Action::Open(value), x)
                        } else {
                            action(k, Action::Run(value), x)
                        }
                    }
                }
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
                        if s.dir.is_empty() && !s.selected.is_empty() {
                            return Some(s.selected.clone());
                        }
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
                if msg.wParam < 32 && msg.wParam != 8 {
                    return;
                }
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
        if k == FILES
            && matches!(
                m,
                WM_INITMENUPOPUP | WM_DRAWITEM | WM_MEASUREITEM | WM_MENUCHAR
            )
            && let Some(result) = system::menu_event(m, w, l)
        {
            return result;
        }

        if matches!(k, FILES | MANAGER) && GetWindowLongW(h, GWL_STYLE) as u32 & WS_MAXIMIZEBOX != 0
        {
            match m {
                // DWM needs activation for acrylic. Some themes still paint a frame with -1.
                WM_NCACTIVATE => return without_frame_paint(h, || DefWindowProcW(h, m, w, -1)),
                WM_NCPAINT | 0x00AE | 0x00AF => return 0,
                // The renderer supplies the complete frame on resize.
                WM_NCCALCSIZE => {
                    return if w != 0 && resize::active() == Some(h) {
                        WVR_REDRAW as isize
                    } else {
                        0
                    };
                }
                WM_ENTERSIZEMOVE => resize::entered(h),
                // Prime the resize surface only if the pointer settles on an edge.
                WM_NCMOUSEMOVE
                    if (HTLEFT..=HTBOTTOMRIGHT).contains(&(w as u32))
                        && resize::active().is_none() =>
                {
                    SetTimer(h, 31, 45, None);
                    let mut track = TRACKMOUSEEVENT {
                        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE | TME_NONCLIENT,
                        hwndTrack: h,
                        dwHoverTime: 0,
                    };
                    TrackMouseEvent(&mut track);
                }
                0x02a2 => {
                    // WM_NCMOUSELEAVE
                    KillTimer(h, 31);
                    if resize::active().is_none() {
                        draw::drop_drag_surface();
                    }
                }
                WM_TIMER if w == 31 => {
                    KillTimer(h, 31);
                    if resize::active().is_none() {
                        let mut r = RECT::default();
                        GetClientRect(h, &mut r);
                        STATE.with(|slot| {
                            if let Ok(mut s) = slot.try_borrow_mut() {
                                draw::prepare_drag(k, r.right, r.bottom, &mut s);
                            }
                        });
                    }
                    return 0;
                }
                WM_XBUTTONDOWN | WM_XBUTTONDBLCLK if k == FILES => {
                    match (w >> 16) as u16 {
                        XBUTTON1 => action(k, Action::Back, 0),
                        XBUTTON2 => action(k, Action::Forward, 0),
                        _ => return DefWindowProcW(h, m, w, l),
                    }
                    return 1;
                }
                WM_NCLBUTTONDOWN if resize::begin(h, w as u32, l) => return 0,
                WM_MOUSEMOVE if resize::drag(h, l) => return 0,
                WM_LBUTTONUP | WM_CANCELMODE | WM_CAPTURECHANGED => resize::end(h),
                WM_SETCURSOR if resize::cursor(l as u16 as u32) => return 1,
                WM_NCHITTEST => {
                    let mut r = RECT::default();
                    GetWindowRect(h, &mut r);
                    let x = l as i16 as i32 - r.left;
                    let y = (l >> 16) as i16 as i32 - r.top;
                    if IsZoomed(h) != 0 {
                        return HTCLIENT as isize;
                    }
                    let edge = (6 * GetDpiForWindow(h) as i32 / 96).max(5);
                    let col = if x < edge {
                        0
                    } else if x >= r.right - r.left - edge {
                        2
                    } else {
                        1
                    };
                    let row = if y < edge {
                        0
                    } else if y >= r.bottom - r.top - edge {
                        2
                    } else {
                        1
                    };
                    return [
                        [HTTOPLEFT, HTTOP, HTTOPRIGHT],
                        [HTLEFT, HTCLIENT, HTRIGHT],
                        [HTBOTTOMLEFT, HTBOTTOM, HTBOTTOMRIGHT],
                    ][row][col] as isize;
                }
                WM_GETMINMAXINFO if l != 0 => {
                    let mm = &mut *(l as *mut MINMAXINFO);
                    let mut monitor = MONITORINFO {
                        cbSize: size_of::<MONITORINFO>() as u32,
                        ..Default::default()
                    };
                    if GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut monitor)
                        != 0
                    {
                        let r = monitor.rcWork;
                        let reserve =
                            STATE.with(|s| s.try_borrow().map_or(0, |s| s.bar.reserved()));
                        mm.ptMaxPosition = POINT {
                            x: r.left - monitor.rcMonitor.left,
                            y: r.top - monitor.rcMonitor.top,
                        };
                        mm.ptMaxSize = POINT {
                            x: r.right - r.left,
                            y: r.bottom - r.top - reserve,
                        };
                        mm.ptMinTrackSize = POINT {
                            x: mm.ptMaxSize.x.min(if k == FILES { 520 } else { 800 }),
                            y: mm.ptMaxSize.y.min(380),
                        };
                    }
                    return 0;
                }
                WM_SIZE => {
                    InvalidateRect(h, null(), 0);
                }
                _ => {}
            }
        }
        match m {
            WM_SHOWWINDOW if w != 0 && matches!(k, FILES | MANAGER) => {
                PostMessageW(h, WM_APP + 18, 0, 0);
                DefWindowProcW(h, m, w, l)
            }
            n if n == WM_APP + 18 && matches!(k, FILES | MANAGER) => {
                if IsWindowVisible(h) != 0 {
                    DwmSetWindowAttribute(
                        h,
                        DWMWA_SYSTEMBACKDROP_TYPE as u32,
                        (&1u32 as *const u32).cast(),
                        4,
                    );
                    let glass = setup_window(h, k);
                    state(|s| s.glass[k] = glass);
                    redraw(h);
                }
                0
            }
            WM_DWMCOMPOSITIONCHANGED | WM_THEMECHANGED if matches!(k, FILES | MANAGER) => {
                let result = DefWindowProcW(h, m, w, l);
                let glass = setup_window(h, k);
                STATE.with(|slot| {
                    if let Ok(mut s) = slot.try_borrow_mut() {
                        s.glass[k] = glass;
                    }
                });
                redraw(h);
                result
            }
            WM_DWMCOLORIZATIONCOLORCHANGED | WM_THEMECHANGED => {
                border(h, k);
                redraw(h);
                DefWindowProcW(h, m, w, l)
            }
            n if n == WM_APP + 17 && k == FILES => {
                let (dir, downloads) = state(|s| {
                    (
                        s.dir.clone(),
                        s.folders
                            .get(2)
                            .is_some_and(|p| p.eq_ignore_ascii_case(&s.dir)),
                    )
                });
                let title = folder_name(&dir);
                let icon = if dir.is_empty() {
                    "shell:MyComputerFolder"
                } else if downloads {
                    "shell:Downloads"
                } else {
                    &dir
                };
                folder_caption(h, Some((&title, icon)));
                let bar = state(|s| s.win[DOCK]);
                if !bar.is_null() {
                    PostMessageW(bar, WM_TIMER, 24, 0);
                }
                state(|s| {
                    s.folder_title = title;
                    s.folder_icon = icon.to_string()
                });
                redraw(h);
                shellwin::sync(h as isize, Path::new(&dir));
                0
            }
            shellwin::WM_SHELL_SELECT if k == FILES => {
                if let Some(path) = shellwin::take()
                    && let Some(parent) = path.parent()
                {
                    state(|s| {
                        s.navigate(parent.display().to_string());
                        if let Some(i) = s
                            .entries
                            .iter()
                            .position(|e| e.1.eq_ignore_ascii_case(&path.to_string_lossy()))
                        {
                            s.selected = s.entries[i].1.clone();
                            s.scroll = i.saturating_sub(3);
                        }
                    });
                    ShowWindow(
                        h,
                        if IsIconic(h) != 0 {
                            SW_RESTORE
                        } else {
                            SW_SHOW
                        },
                    );
                    SetForegroundWindow(h);
                    redraw(h);
                }
                0
            }
            n if n == WM_APP + 12 && k == DOCK => {
                tray::queue(
                    0,
                    "Startup apps".into(),
                    format!(
                        "Failed to launch {w} startup entries. Check their paths and permissions."
                    ),
                );
                0
            }
            n if n == WM_APP + 11 && k == DOCK => {
                tray::display();
                0
            }
            WM_TIMER if k == NOTICE && w == 28 => {
                tray::finish(NIN_BALLOONTIMEOUT);
                0
            }
            WM_TIMER
                if resize::active().is_some()
                    && ((k == MANAGER && w == 3)
                        || (k == DOCK && matches!(w, 24 | 26))
                        || k == TRAY && w == 1) =>
            {
                0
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
            WM_MOUSEACTIVATE if k == SUBMENU => MA_NOACTIVATE as isize,
            n if n == WM_APP + 13 && k == FILES => {
                if w == 0 {
                    filemenu::error(h, "Could not create ZIP archive.");
                } else {
                    action(FILES, Action::Refresh, 0);
                }
                0
            }
            WM_SHOWWINDOW if k == MENU && w == 0 => {
                filemenu::submenu(false);
                let old = STATE.with(|slot| {
                    slot.try_borrow_mut().ok().and_then(|mut s| {
                        s.manager.commands.clear();
                        s.file_menu.take()
                    })
                });
                drop(old);
                DefWindowProcW(h, m, w, l)
            }
            WM_SHOWWINDOW if k == MANAGER && w == 0 && !spaces::parked(h) => {
                STATE.with(|s| {
                    if let Ok(mut s) = s.try_borrow_mut() {
                        s.manager.stop()
                    }
                });
                0
            }
            WM_ERASEBKGND => 1,
            WM_CLOSE if k == SURFACE => 0,
            WM_WINDOWPOSCHANGING if k == SURFACE && l != 0 => {
                let pos = &mut *(l as *mut WINDOWPOS);
                pos.hwndInsertAfter = HWND_BOTTOM;
                0
            }
            WM_CLOSE => {
                if matches!(k, FILES | MANAGER) && IsIconic(h) == 0 && IsWindowVisible(h) != 0 {
                    let mut enabled = 0i32;
                    if SystemParametersInfoW(
                        SPI_GETCLIENTAREAANIMATION,
                        0,
                        (&raw mut enabled).cast(),
                        0,
                    ) != 0
                        && enabled != 0
                    {
                        AnimateWindow(h, 115, AW_HIDE | AW_BLEND);
                    }
                }
                if k == DOCK || k == TRAY || (k == FILES && state(|s| s.files_only)) {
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
            n if n == WM_APP + 15 && k == MANAGER => {
                STATE.with(|slot| {
                    if let Ok(mut s) = slot.try_borrow_mut() {
                        s.manager.poll_startup();
                        redraw(h);
                    }
                });
                0
            }
            n if n == WM_APP + 14 && k == MANAGER => {
                state(|s| {
                    if s.manager.page == 6 {
                        s.manager.update()
                    }
                });
                redraw(h);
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
                let Some(windows) = STATE.with(|s| s.try_borrow().ok().map(|s| s.win)) else {
                    return 0;
                };
                redraw(windows[DOCK]);
                for i in [FILES, MANAGER] {
                    border(windows[i], i);
                }
                redraw(h);
                0
            }
            n if n == WM_APP + 10 && k == DOCK => {
                action(
                    DOCK,
                    if w == 1 {
                        Action::Files
                    } else {
                        Action::Show(START)
                    },
                    0,
                );
                0
            }
            WM_HOTKEY if k == DOCK => {
                let cmd = match w {
                    1 => Action::Files,
                    2 => Action::RunTask,
                    3 => Action::Desktop,
                    5 => Action::History,
                    6 => Action::Tasks,
                    7 => Action::Space(spaces::Command::New),
                    8 => Action::Space(spaces::Command::Close),
                    9 => Action::Space(spaces::Command::Previous),
                    10 => Action::Space(spaces::Command::Next),
                    _ => Action::Show(START),
                };
                action(DOCK, cmd, 0);
                0
            }
            WM_MOUSEACTIVATE if k == DOCK || k == TRAY => MA_NOACTIVATE as isize,
            WM_TIMER if k == DOCK && w == 27 => {
                if STATE.with(|slot| slot.try_borrow_mut().is_err()) {
                    return 0;
                }
                KillTimer(h, 27);
                tray::clean();
                draw::clear_tray();
                let ids = tray::visible();
                let menu = state(|s| {
                    if ids != s.tray_icons {
                        s.bar.tray_width = ids.len() as i32 * 28;
                        s.tray_icons = ids;
                        PostMessageW(h, WM_APP, 0, 0);
                    }
                    redraw(h);
                    redraw(s.win[TRAY]);
                    for &(other, _) in &s.bar.mirrors {
                        redraw(other);
                    }
                    s.tray_open.then_some(s.win[MENU])
                });
                if let Some(menu) = menu
                    && IsWindowVisible(menu) != 0
                {
                    let height = state(|s| {
                        s.bar.menu = tray::rows();
                        s.menu_offset = s.menu_offset.min(s.bar.menu.len().saturating_sub(1));
                        dock::height(&s.bar.menu)
                    });
                    let mut r = RECT::default();
                    GetWindowRect(menu, &mut r);
                    let bounds = area(MonitorFromWindow(menu, MONITOR_DEFAULTTONEAREST));
                    let height = height.min(r.bottom - bounds.top);
                    SetWindowPos(
                        menu,
                        null_mut(),
                        r.left,
                        r.bottom - height,
                        r.right - r.left,
                        height,
                        SWP_NOACTIVATE | SWP_NOZORDER,
                    );
                    redraw(menu);
                }
                0
            }
            WM_TIMER if k == DOCK && w == 29 => {
                notifications::drain();
                0
            }
            WM_TIMER if k == DOCK && w == 26 => {
                let mut flags = 0;
                let connected = windows_sys::Win32::System::EventNotificationService::IsNetworkAlive(
                    &mut flags,
                ) != 0;
                let muted = system::muted();
                if STATE.with(|slot| {
                    slot.try_borrow()
                        .is_ok_and(|s| s.tray_icons != tray::visible())
                }) {
                    SetTimer(h, 27, 80, None);
                }
                STATE.with(|slot| {
                    if let Ok(mut s) = slot.try_borrow_mut()
                        && (s.connected != connected || s.muted != muted)
                    {
                        s.connected = connected;
                        s.muted = muted;
                        redraw(h);
                        redraw(s.win[TRAY]);
                        for &(v, _) in &s.bar.mirrors {
                            redraw(v);
                        }
                    }
                });
                0
            }
            WM_TIMER if k == DOCK && w == 25 => {
                redraw(h);
                0
            }
            WM_TIMER if k == DOCK && w == 24 => {
                if STATE.with(|s| s.try_borrow_mut().is_ok()) {
                    dock::tick();
                }
                0
            }
            n if n == WM_APP + 9 => {
                MessageBoxW(
                    h,
                    wide("Could not save preferences").as_ptr(),
                    wide("WinFerris").as_ptr(),
                    MB_OK,
                );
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
                        s.import_disabled |= s.pin_error;
                        if let Some(pins) = result {
                            s.pins = pins.pins;
                            s.apps = pins.apps;
                            s.icons = pins.icons;
                            draw::shutdown();
                            redraw(h);
                            for &(other, _) in &s.bar.mirrors {
                                redraw(other);
                            }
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
                sync_monitors();
                let wins = state(|s| s.win);
                for i in [FILES, MANAGER] {
                    border(wins[i], i);
                    redraw(wins[i]);
                }
                if !wins[SURFACE].is_null() {
                    let R(x, y, w, b) = layout()[SURFACE];
                    SetWindowPos(wins[SURFACE], HWND_BOTTOM, x, y, w, b, SWP_NOACTIVATE);
                    redraw(wins[SURFACE]);
                }
                for i in [DOCK, TRAY] {
                    let r = layout()[i];
                    position_panel(wins[i], i, r);
                    redraw(wins[i]);
                }
                0
            }
            _ => DefWindowProcW(h, m, w, l),
        }
    }
}
// Use the system backdrop on resizable windows. Legacy blur is reserved for
// popups and systems without transient backdrops.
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
fn setup_window(h: HWND, k: usize) -> bool {
    unsafe {
        SetWindowLongPtrW(h, GWLP_USERDATA, k as isize);
        let attr = |id: i32, v: u32| DwmSetWindowAttribute(h, id as u32, (&raw const v).cast(), 4);
        attr(DWMWA_USE_IMMERSIVE_DARK_MODE, 1);
        attr(DWMWA_WINDOW_CORNER_PREFERENCE, 2);
        border(h, k);
        if DwmExtendFrameIntoClientArea(
            h,
            &MARGINS {
                cxLeftWidth: -1,
                cxRightWidth: -1,
                cyTopHeight: -1,
                cyBottomHeight: -1,
            },
        ) < 0
        {
            return false;
        }
        // Prefer live acrylic on resizable windows and lighter blur on popups.
        if matches!(k, FILES | MANAGER) {
            return attr(DWMWA_SYSTEMBACKDROP_TYPE, 3) >= 0 || enable_blur(h);
        }
        enable_blur(h) || attr(DWMWA_SYSTEMBACKDROP_TYPE, 3) >= 0
    }
}
fn area(m: HMONITOR) -> RECT {
    unsafe {
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(m, &mut info) != 0 {
            info.rcWork
        } else {
            work()
        }
    }
}
fn pointer_area() -> RECT {
    unsafe {
        let mut p = POINT::default();
        GetCursorPos(&mut p);
        area(MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST))
    }
}
fn position_panel(h: HWND, k: usize, R(x, y, w, b): R) {
    unsafe {
        let floating = state(|s| s.bar.floating);
        if k == TRAY && !floating {
            ShowWindow(h, SW_HIDE);
            return;
        }
        let corners: u32 = if floating { 2 } else { 1 };
        DwmSetWindowAttribute(
            h,
            DWMWA_WINDOW_CORNER_PREFERENCE as u32,
            (&raw const corners).cast(),
            4,
        );
        SetWindowPos(h, HWND_TOPMOST, x, y, w, b, SWP_NOACTIVATE | SWP_SHOWWINDOW);
    }
}
fn sync_monitors() {
    unsafe extern "system" fn collect(m: HMONITOR, _: HDC, _: *mut RECT, l: LPARAM) -> i32 {
        unsafe {
            let r = area(m);
            let primary = work();
            if (r.left, r.top) != (primary.left, primary.top) {
                (*(l as *mut Vec<RECT>)).push(r);
            }
            1
        }
    }
    unsafe {
        let mut areas = Vec::<RECT>::new();
        if !state(|s| s.bar.primary_only) {
            EnumDisplayMonitors(null_mut(), null(), Some(collect), (&raw mut areas) as isize);
        }
        let mut mirrors = state(|s| std::mem::take(&mut s.bar.mirrors));
        while mirrors.len() > areas.len() * 2 {
            let h = mirrors.pop().unwrap().0;
            state(|s| s.bar.hits.remove(&h));
            DestroyWindow(h);
        }
        for (i, r) in areas.into_iter().enumerate() {
            let rects = layout_on(r);
            for k in [DOCK, TRAY] {
                let ix = i * 2 + k - DOCK;
                let R(x, y, w, b) = rects[k];
                if mirrors.len() == ix {
                    let h = CreateWindowExW(
                        WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                        wide("WinFerris.Desktop.v1").as_ptr(),
                        wide("WinFerris secondary").as_ptr(),
                        WS_POPUP,
                        x,
                        y,
                        w,
                        b,
                        null_mut(),
                        null_mut(),
                        GetModuleHandleW(null()),
                        null(),
                    );
                    if h.is_null() {
                        break;
                    }
                    setup_window(h, k);
                    if k == DOCK {
                        SetTimer(h, 25, 10000, None);
                    } else if k == TRAY {
                        SetTimer(h, 1, 10000, None);
                    }
                    mirrors.push((h, k));
                }
                if let Some(&(h, _)) = mirrors.get(ix) {
                    position_panel(h, k, rects[k]);
                    redraw(h);
                }
            }
        }
        state(|s| s.bar.mirrors = mirrors);
    }
}
fn main() {
    if std::env::args().nth(1).as_deref() == Some("--service-action") {
        inventory::service::helper();
        return;
    }
    if std::env::args().nth(1).as_deref() == Some("--register-test-identity") {
        unsafe {
            if CoInitializeEx(null(), COINIT_MULTITHREADED as u32) < 0 {
                std::process::exit(1);
            }
            if MessageBoxW(null_mut(),wide("Register the local WinFerris test MSIX for Windows notification access? This development package is unsigned. Notification consent is requested separately.").as_ptr(),wide("WinFerris").as_ptr(),MB_YESNO|MB_DEFBUTTON2)!=IDYES{std::process::exit(2);}
            if let Err(e) = notifications::register() {
                MessageBoxW(
                    null_mut(),
                    wide(&format!("Registration failed. {e}")).as_ptr(),
                    wide("WinFerris").as_ptr(),
                    MB_ICONERROR,
                );
                std::process::exit(1);
            }
            return;
        }
    }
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
        let preview = std::env::args().any(|a| a == "--smoke")
            && std::env::args().any(|a| a == "--desktop-preview");
        let supervised = std::env::args().nth(1).as_deref() == Some("--shell");
        let standalone = std::env::args().nth(1).as_deref() == Some("--shell-session")
            && GetShellWindow().is_null();
        let class = wide("WinFerris.Desktop.v1");
        let folder = if std::env::args().nth(1).as_deref() == Some("--files-window") {
            let Some(path) = std::env::args()
                .nth(2)
                .filter(|p| Path::new(p).is_absolute() && Path::new(p).is_dir())
            else {
                return;
            };
            Some(path)
        } else {
            None
        };
        let files_only = folder.is_some();
        let existing = FindWindowW(class.as_ptr(), wide("WinFerris Dock").as_ptr());
        if !files_only && !existing.is_null() {
            PostMessageW(existing, WM_APP + 10, 1, 0);
            return;
        }
        if supervised {
            if !GetShellWindow().is_null()
                || !FindWindowW(wide("Shell_TrayWnd").as_ptr(), null()).is_null()
            {
                MessageBoxW(null_mut(),wide("Explorer is already running. Launch WinFerris without --shell to run alongside it.").as_ptr(),wide("WinFerris").as_ptr(),MB_OK);
                return;
            }
            // Keep a separate recovery process alive even if the UI crashes.
            if let Ok(exe) = std::env::current_exe()
                && let Ok(mut child) = std::process::Command::new(exe)
                    .args(["--shell-session", "--logon"])
                    .spawn()
            {
                let id = child.id();
                if child.wait().is_ok() {
                    spaces::recover(id);
                }
            }
            if GetShellWindow().is_null() {
                let explorer = Path::new(&known(&FOLDERID_Windows)).join("explorer.exe");
                if std::process::Command::new(explorer).spawn().is_err() {
                    MessageBoxW(null_mut(),wide("Explorer could not start. Press Ctrl+Shift+Esc and use Run new task to start explorer.exe.").as_ptr(),wide("WinFerris").as_ptr(),MB_OK|MB_ICONERROR);
                }
            }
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
        let mut apps = if files_only { vec![] } else { apps() };
        apps.insert(0, ("WinFerris Task Manager".into(), manager::executable()));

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
            s.standalone = standalone;
            s.tray_preview = preview;
            s.apps = apps;
            s.bar.read();
            s.folders = folders;
            if standalone || preview {
                s.load_desktop();
            }
            s.drives = drives();
            s.files_only = files_only;
            if let Some(dir) = folder {
                s.load(dir);
            }
            s.mouse = [(-1, -1); COUNT]
        });
        let smoke = std::env::args().any(|a| a == "--smoke");
        for (k, r) in layout().into_iter().enumerate() {
            if files_only && !matches!(k, FILES | START | MENU | SUBMENU) {
                continue;
            }
            if k == SURFACE && !standalone && !preview {
                continue;
            }
            let name = [
                if files_only {
                    "WinFerris Files"
                } else {
                    "WinFerris"
                },
                "WinFerris Dock",
                "WinFerris Tray",
                "WinFerris Start",
                "WinFerris Control",
                "WinFerris Menu",
                "WinFerris Task Manager",
                "WinFerris Desktop",
                "WinFerris Notification",
                "WinFerris Submenu",
            ][k];
            let ex = if k == SURFACE {
                WS_EX_TOOLWINDOW
            } else if matches!(k, FILES | MANAGER) {
                WS_EX_APPWINDOW
            } else {
                WS_EX_TOPMOST
                    | WS_EX_TOOLWINDOW
                    | if k == DOCK || k == TRAY || k == NOTICE || k == SUBMENU {
                        WS_EX_NOACTIVATE
                    } else {
                        0
                    }
            };
            let h = CreateWindowExW(
                ex,
                class.as_ptr(),
                wide(name).as_ptr(),
                if matches!(k, FILES | MANAGER) {
                    WS_OVERLAPPEDWINDOW
                } else {
                    WS_POPUP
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
            let glass = if k == SURFACE {
                SetWindowLongPtrW(h, GWLP_USERDATA, k as isize);
                false
            } else {
                setup_window(h, k)
            };
            state(|s| {
                s.win[k] = h;
                if k == MANAGER {
                    s.manager.owner = h as usize;
                }
                s.glass[k] = glass
            });
            if matches!(k, FILES | MANAGER) {
                SetWindowPos(
                    h,
                    null_mut(),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
                );
            }
            if k == DOCK || k == TRAY {
                position_panel(h, k, r);
            } else if k == SURFACE {
                SetWindowPos(
                    h,
                    HWND_BOTTOM,
                    r.0,
                    r.1,
                    r.2,
                    r.3,
                    SWP_SHOWWINDOW | SWP_NOACTIVATE,
                );
            } else if k < START && !standalone && !preview {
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
        let owner = state(|s| s.win[DOCK]);
        let files = state(|s| s.win[FILES]);
        if standalone && !smoke && !files_only {
            shellwin::register_resident(
                files as isize,
                &[
                    FOLDERID_Desktop,
                    FOLDERID_Downloads,
                    FOLDERID_Documents,
                    FOLDERID_Pictures,
                    FOLDERID_Music,
                    FOLDERID_Videos,
                ]
                .map(|id| std::path::PathBuf::from(known(&id))),
            );
        }
        SendMessageW(files, WM_APP + 17, 0, 0);
        let tray_host = if standalone || preview {
            tray::host(owner, preview)
        } else {
            null_mut()
        };
        if !files_only {
            SetTimer(owner, 26, 3000, None);
            PostMessageW(owner, WM_TIMER, 26, 0);
        }
        let hook = if files_only || smoke || std::env::args().any(|a| a == "--no-shortcuts") {
            None
        } else {
            keys::start(owner)
        };
        if standalone && tray_host.is_null() {
            MessageBoxW(
                null_mut(),
                wide("The notification area could not start. Returning to the system shell.")
                    .as_ptr(),
                wide("WinFerris").as_ptr(),
                MB_OK | MB_ICONERROR,
            );
            return;
        }
        if standalone && !smoke && !std::env::args().any(|a| a == "--no-shortcuts") {
            let h = owner;
            {
                RegisterHotKey(h, 6, MOD_WIN | MOD_NOREPEAT, VK_TAB as u32);
                for (id, key) in [(7, VK_D), (8, VK_F4), (9, VK_LEFT), (10, VK_RIGHT)] {
                    RegisterHotKey(h, id, MOD_WIN | MOD_CONTROL | MOD_NOREPEAT, key as u32);
                }
            }
            for (id, key) in [(1, b'E'), (2, b'R'), (3, b'D'), (4, b'S'), (5, b'N')] {
                if id != 1 || hook.is_none() {
                    RegisterHotKey(h, id, MOD_WIN | MOD_NOREPEAT, key as u32);
                }
            }
        }
        if standalone && !smoke {
            notifications::init(owner);
        }
        if !files_only {
            refresh_pins();
            dock::tick();
            if standalone && !smoke && std::env::args().nth(2).as_deref() == Some("--logon") {
                inventory::logon();
            }
            SetTimer(state(|s| s.win[DOCK]), 24, 450, None);
        }
        let _sheets = properties::watch();
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            if msg.message == WM_NCLBUTTONDOWN
                && state(|s| msg.hwnd == s.win[FILES] || msg.hwnd == s.win[MANAGER])
                && resize::native(msg.hwnd, msg.wParam as u32, msg.lParam)
            {
                continue;
            }
            if resize::handle_input(&msg) {
                continue;
            }
            let edit = state(|s| s.editor);
            if !edit.is_null() {
                if edit == msg.hwnd
                    && msg.message == WM_KEYDOWN
                    && matches!(msg.wParam as u16, VK_RETURN | VK_ESCAPE)
                {
                    end_rename(msg.wParam as u16 == VK_RETURN);
                    continue;
                }
                if edit != msg.hwnd
                    && matches!(
                        msg.message,
                        WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_NCLBUTTONDOWN
                    )
                {
                    end_rename(false);
                }
            }
            if let Some(k) = state(|s| {
                s.win
                    .iter()
                    .position(|&h| !h.is_null() && h == msg.hwnd)
                    .or_else(|| {
                        s.bar
                            .mirrors
                            .iter()
                            .find(|(h, _)| *h == msg.hwnd)
                            .map(|p| p.1)
                    })
            }) {
                input(k, &msg);
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        if !tray_host.is_null() {
            DestroyWindow(tray_host);
        }
        folder_caption(files, None);
        shellwin::revoke();
        spaces::restore_all();
        drop(hook);
        state(|s| s.manager.stop());
        for (h, _) in state(|s| std::mem::take(&mut s.bar.mirrors)) {
            DestroyWindow(h);
        }
        for h in state(|s| s.win) {
            if !h.is_null() {
                DestroyWindow(h);
            }
        }
        drop(state(|s| s.file_menu.take()));
        draw::shutdown();
        CoUninitialize();
    }
}
fn begin_rename(h: HWND) {
    end_rename(false);
    let Some((path, r)) = state(|s| {
        let p = &s.selected;
        s.hits[FILES].iter().find_map(|(r, a)| match a {
            Action::Open(path)
                if path == p && r.0 >= 164 && s.entries.iter().any(|e| &e.1 == path) =>
            {
                Some((p.clone(), *r))
            }
            _ => None,
        })
    }) else {
        return;
    };
    let Some(name) = Path::new(&path).file_name().and_then(|n| n.to_str()) else {
        return;
    };
    unsafe {
        let edit = CreateWindowExW(
            0,
            wide("EDIT").as_ptr(),
            wide(name).as_ptr(),
            WS_CHILD | WS_VISIBLE | WS_BORDER | ES_AUTOHSCROLL as u32,
            r.0 + 34,
            r.1 + 1,
            (r.2 - 40).min(440),
            25,
            h,
            null_mut(),
            GetModuleHandleW(null()),
            null(),
        );
        if edit.is_null() {
            return;
        }
        state(|s| {
            s.editor = edit;
            s.editing = path;
        });
        SendMessageW(
            edit,
            WM_SETFONT,
            GetStockObject(DEFAULT_GUI_FONT) as usize,
            1,
        );
        SetFocus(edit);
        SendMessageW(edit, windows_sys::Win32::UI::Controls::EM_SETSEL, 0, -1);
    }
}
fn end_rename(commit: bool) {
    let (edit, old, h) = state(|s| {
        (
            std::mem::take(&mut s.editor),
            std::mem::take(&mut s.editing),
            s.win[FILES],
        )
    });
    if edit.is_null() {
        return;
    }
    unsafe {
        let mut buf = [0u16; 512];
        let len = GetWindowTextW(edit, buf.as_mut_ptr(), 512);
        DestroyWindow(edit);
        SetFocus(h);
        if !commit {
            return;
        }
        let name = String::from_utf16_lossy(&buf[..len as usize]);
        let dest = Path::new(&old).with_file_name(&name);
        if name.is_empty()
            || name.ends_with(['.', ' '])
            || name.contains(['\\', '/', ':', '*', '?', '"', '<', '>', '|'])
            || MoveFileW(wide(&old).as_ptr(), wide(&dest.to_string_lossy()).as_ptr()) == 0
        {
            MessageBoxW(
                h,
                wide("Choose a valid, unused name and check folder permissions.").as_ptr(),
                wide("Rename").as_ptr(),
                MB_ICONWARNING,
            );
        } else {
            state(|s| {
                s.load(s.dir.clone());
                s.selected = dest.display().to_string();
            });
            redraw(h);
        }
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
    fn single_click_selects_and_double_click_opens_folder() {
        let path = std::env::current_dir()
            .unwrap()
            .join("src")
            .display()
            .to_string();
        state(|s| s.hits[FILES].push((R(180, 120, 350, 28), Action::Open(path.clone()))));
        let mut msg = MSG {
            message: WM_LBUTTONDOWN,
            lParam: (125 << 16) + 220,
            ..Default::default()
        };
        // Exercise selection without opening a native window.
        input(FILES, &msg);
        state(|s| {
            assert_eq!(s.selected, path);
            assert!(s.dir.is_empty());
        });
        msg.message = WM_LBUTTONDBLCLK;
        input(FILES, &msg);
        state(|s| {
            assert_eq!(s.dir, path);
            assert!(s.selected.is_empty());
            *s = State::default();
        });
    }
    #[test]
    fn taskbar_modes() {
        for left in [0, -1920] {
            let bounds = RECT {
                left,
                top: 0,
                right: left + 1920,
                bottom: 1080,
            };
            let R(x, y, w, h) = layout_on(bounds)[DOCK];
            assert_eq!((x, y, w, h), (left, 1040, 1920, 40));
            for (i, size) in [40, 34, 48, 56].into_iter().enumerate() {
                state(|s| {
                    s.bar.height = i;
                    s.bar.floating = true;
                });
                let R(x, y, w, h) = layout_on(bounds)[DOCK];
                assert_eq!((x + w / 2, y + h, h), (left + 960, 1068, size));
            }
            state(|s| *s = State::default());
        }
    }
    #[test]
    fn edges() {
        let r = R(5, 6, 40, 30);
        assert!(r.contains(5, 6));
        assert!(!r.contains(45, 6));
        assert!(!r.contains(5, 36));
    }
}
