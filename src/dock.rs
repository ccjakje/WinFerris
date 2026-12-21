use super::*;
use std::collections::HashMap;
use windows_sys::Win32::System::Threading::*;

#[derive(Clone, Debug, PartialEq)]
pub struct Window {
    pub h: HWND,
    pub pid: u32,
    pub title: String,
}
impl Window {
    pub fn valid(&self) -> bool {
        unsafe {
            let mut id = 0;
            GetWindowThreadProcessId(self.h, &mut id) != 0 && id == self.pid
        }
    }
    pub fn activate(&self, toggle: bool) {
        unsafe {
            if !self.valid() {
                return;
            }
            if toggle && GetForegroundWindow() == self.h && IsIconic(self.h) == 0 {
                ShowWindowAsync(self.h, SW_MINIMIZE);
            } else {
                if IsIconic(self.h) != 0 {
                    ShowWindowAsync(self.h, SW_RESTORE);
                }
                SetForegroundWindow(self.h);
            }
        }
    }
    pub fn close(&self) {
        unsafe {
            if self.valid() {
                PostMessageW(self.h, WM_CLOSE, 0, 0);
            }
        }
    }
}
#[derive(Clone, PartialEq)]
pub struct Group {
    pub pin: Pin,
    pub exe: String,
    pub windows: Vec<Window>,
    pub pinned: bool,
}
pub fn target(path: &str) -> Option<String> {
    use windows::{
        Win32::{
            System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, IPersistFile, STGM_READ},
            UI::Shell::{IShellLinkW, ShellLink},
        },
        core::{Interface, PCWSTR},
    };
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        let file: IPersistFile = link.cast().ok()?;
        file.Load(PCWSTR(wide(path).as_ptr()), STGM_READ).ok()?;
        let mut buf = [0; 1024];
        link.GetPath(&mut buf, null_mut(), 0).ok()?;
        let n = buf.iter().position(|&x| x == 0)?;
        (n > 0).then(|| String::from_utf16_lossy(&buf[..n]))
    }
}
fn config() -> std::path::PathBuf {
    Path::new(&known(&FOLDERID_LocalAppData))
        .join("WinFerris")
        .join("dock.txt")
}
#[derive(Default)]
pub struct Dock {
    pub groups: Vec<Group>,
    widths: Vec<i32>,
    pub active: HWND,
    pub opacity: u8,
    pub size: usize,
    pub labels: bool,
    pub floating: bool,
    pub height: usize,
    pub tray_width: i32,
    minimized: Vec<Window>,
    pub hits: HashMap<HWND, Vec<(R, Action)>>,
    pub primary_only: bool,
    pub mirrors: Vec<(HWND, usize)>,
    pub menu: Vec<Item>,
    overrides: Vec<String>,
    pins: Vec<Group>,
    stamp: u64,
    tick: u32,
}
impl Dock {
    pub fn read(&mut self) {
        let mut file = config();
        if !file.exists() {
            file = Path::new(&known(&FOLDERID_LocalAppData))
                .join("WinRust")
                .join("dock.txt");
        }
        if let Ok(data) = std::fs::read_to_string(file) {
            for line in data.lines() {
                match line {
                    "labels" => self.labels = true,
                    "floating" => self.floating = true,
                    "compact" => self.height = 1,
                    "standard" => self.height = 2,
                    "roomy" => self.height = 3,
                    "primary" => self.primary_only = true,
                    "glass" => self.opacity = 35,
                    "solid" => self.opacity = 80,
                    _ if line.starts_with("opacity=") => {
                        self.opacity = line[8..].parse::<u8>().unwrap_or(54).clamp(5, 100)
                    }
                    "small" => self.size = 1,
                    "large" => self.size = 2,
                    _ if line.starts_with(['+', '-']) => self.overrides.push(line.into()),
                    _ => {}
                }
            }
        }
        self.reload();
    }
    fn save(&self, owner: HWND) {
        if std::env::args().any(|a| a == "--smoke") {
            return;
        }
        let file = config();
        let data = format!(
            "{}\n{}\n{}\n{}\n{}\n{}\n{}",
            ["default", "compact", "standard", "roomy"][self.height],
            if self.floating { "floating" } else { "" },
            format_args!("opacity={}", self.alpha()),
            ["medium", "small", "large"][self.size],
            if self.labels { "labels" } else { "" },
            if self.primary_only { "primary" } else { "" },
            self.overrides.join("\n")
        );
        if std::fs::create_dir_all(file.parent().unwrap())
            .and_then(|_| std::fs::write(file, data))
            .is_err()
        {
            unsafe {
                PostMessageW(owner, WM_APP + 9, 0, 0);
            }
        }
    }
    pub fn reload(&mut self) {
        self.pins.clear();
        let mut pins = taskbar();
        for entry in &self.overrides {
            if let Some(path) = entry.strip_prefix('+')
                && Path::new(path).is_file()
            {
                pins.push(Pin::new(name(path), path.into()));
            }
        }
        for pin in pins {
            let exe = if is_explorer(&pin.target) {
                pin.icon.clone()
            } else {
                target(&pin.target).unwrap_or_else(|| pin.target.clone())
            };
            if self.overrides.iter().any(|e| {
                e.strip_prefix('-')
                    .is_some_and(|p| p.eq_ignore_ascii_case(&exe))
            }) || self
                .pins
                .iter()
                .any(|p| p.exe.eq_ignore_ascii_case(&exe) && pin.target.eq_ignore_ascii_case(&exe))
            {
                continue;
            }
            self.pins.push(Group {
                pin,
                exe,
                windows: vec![],
                pinned: true,
            });
        }
    }
    pub fn alpha(&self) -> u8 {
        if self.opacity == 0 { 54 } else { self.opacity }
    }
    pub fn pixels(&self) -> i32 {
        [40, 34, 48, 56][self.height]
    }
    pub fn reserved(&self) -> i32 {
        self.pixels() + if self.floating { 20 } else { 0 }
    }
    fn budget(&self, w: i32) -> i32 {
        (w - 158
            - if self.floating {
                0
            } else {
                207 + self.tray_width
            })
        .max(0)
    }
    pub fn span(&self, w: i32) -> i32 {
        158 + self.widths.iter().sum::<i32>().min(self.budget(w))
    }
    pub fn last_offset(&self, w: i32) -> usize {
        let mut space = self.budget(w);
        let count = self
            .widths
            .iter()
            .rev()
            .take_while(|&&width| {
                space -= width;
                space >= 0
            })
            .count();
        self.widths.len().saturating_sub(count.max(1))
    }
    pub fn origin(&self, w: i32) -> i32 {
        if self.floating {
            return 0;
        }
        let length = self.span(w);
        ((w - length) / 2)
            .min(w - 207 - self.tray_width - length)
            .max(0)
    }
    fn tile_width(&self, group: &Group) -> i32 {
        if self.labels
            && let Some(win) = group.windows.first()
        {
            return (draw::label_width(&win.title) + 52).clamp(64, 164);
        }
        [46, 38, 54][self.size]
    }
    pub fn update(&mut self, files: HWND, manager: HWND) -> bool {
        let mut groups = self.pins.clone();
        let mut paths = HashMap::<u32, String>::new();
        let mut list = Vec::<Window>::new();
        unsafe {
            EnumWindows(Some(visit), (&raw mut list) as isize);
        }
        spaces::filter(&mut list);
        for win in list {
            let exe = if win.h == files {
                format!(r"{}\explorer.exe", known(&FOLDERID_Windows))
            } else if win.h == manager {
                manager::executable()
            } else {
                paths
                    .entry(win.pid)
                    .or_insert_with(|| image_path(win.pid))
                    .clone()
            };
            if exe.is_empty() {
                let pin = Pin {
                    name: win.title.clone(),
                    target: String::new(),
                    icon: "stock:2".into(),
                };
                groups.push(Group {
                    pin,
                    exe,
                    windows: vec![win],
                    pinned: false,
                });
                continue;
            }
            if let Some(group) = groups.iter_mut().find(|p| p.exe.eq_ignore_ascii_case(&exe)) {
                group.windows.push(win);
            } else {
                let mut pin = Pin::new(name(&exe), exe.clone());
                if win.h == manager {
                    pin.name = "WinFerris Task Manager".into();
                    pin.icon = manager::executable();
                }
                if win.h == files {
                    pin.name = "File Explorer".into();
                }
                groups.push(Group {
                    pin,
                    exe,
                    windows: vec![win],
                    pinned: false,
                });
            }
        }
        groups[self.pins.len()..].sort_by_cached_key(|g| {
            self.groups
                .iter()
                .position(|p| p.exe == g.exe)
                .unwrap_or(usize::MAX)
        });
        let active = unsafe { GetForegroundWindow() };
        let changed =
            self.groups != groups || active != self.active || self.widths.len() != groups.len();
        if changed {
            self.widths = groups.iter().map(|g| self.tile_width(g)).collect();
        }
        self.groups = groups;
        self.active = active;
        changed
    }
}
fn name(path: &str) -> String {
    Path::new(path)
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into()
}
fn image_path(pid: u32) -> String {
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return String::new();
        }
        let mut buf = [0; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut len);
        CloseHandle(h);
        if ok == 0 {
            String::new()
        } else {
            String::from_utf16_lossy(&buf[..len as usize])
        }
    }
}
unsafe extern "system" fn visit(h: HWND, l: LPARAM) -> i32 {
    unsafe {
        let ex = GetWindowLongW(h, GWL_EXSTYLE) as u32;
        if IsWindowVisible(h) == 0
            || h == GetShellWindow()
            || ex & WS_EX_TOOLWINDOW != 0
            || (ex & WS_EX_APPWINDOW == 0
                && (!GetWindow(h, GW_OWNER).is_null() || ex & WS_EX_NOACTIVATE != 0))
        {
            return 1;
        }
        let mut cloaked = 0u32;
        DwmGetWindowAttribute(h, DWMWA_CLOAKED as u32, (&raw mut cloaked).cast(), 4);
        if cloaked != 0 {
            return 1;
        }
        let mut buf = [0; 512];
        let n = GetWindowTextW(h, buf.as_mut_ptr(), 512);
        if n <= 0 {
            return 1;
        }
        let mut pid = 0;
        GetWindowThreadProcessId(h, &mut pid);
        (*(l as *mut Vec<Window>)).push(Window {
            h,
            pid,
            title: String::from_utf16_lossy(&buf[..n as usize]),
        });
        1
    }
}
pub fn tick() {
    let bounds = pointer_area();
    let (changed, refresh, h, views) = state(|s| {
        let d = &mut s.bar;
        d.tick = d.tick.wrapping_add(1);
        let mut refresh = false;
        if d.tick.is_multiple_of(6) {
            let next = pin_stamp();
            refresh = d.stamp != 0 && d.stamp != next && !s.loading;
            if !s.loading || d.stamp == 0 {
                d.stamp = next;
            }
        }
        let previous = d.widths.iter().sum::<i32>();
        let changed = d.update(s.win[FILES], s.win[MANAGER]);
        s.dock_offset = s.dock_offset.min(d.last_offset(bounds.right - bounds.left));
        (
            d.floating && previous != d.widths.iter().sum::<i32>(),
            refresh,
            s.win[DOCK],
            if changed {
                d.mirrors.clone()
            } else {
                return (false, refresh, null_mut(), vec![]);
            },
        )
    });
    if refresh {
        refresh_pins();
    }
    if !h.is_null() {
        if changed {
            unsafe {
                PostMessageW(h, WM_APP, 0, 0);
            }
        }
        redraw(h);
        for (h, _) in views {
            redraw(h);
        }
    }
}
fn pin_stamp() -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hash = std::collections::hash_map::DefaultHasher::new();
    system::task_order().hash(&mut hash);
    for p in [
        known(&FOLDERID_RoamingAppData)
            + r"\Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar",
        known(&FOLDERID_LocalAppData)
            + r"\Packages\Microsoft.Windows.StartMenuExperienceHost_cw5n1h2txyewy\LocalState",
        known(&FOLDERID_Programs),
        known(&FOLDERID_CommonPrograms),
    ] {
        for f in std::fs::read_dir(p).into_iter().flatten().flatten() {
            if f.path()
                .extension()
                .is_some_and(|s| s == "bin" || s == "lnk")
                || f.file_type().is_ok_and(|t| t.is_dir())
            {
                f.file_name().hash(&mut hash);
                f.metadata().and_then(|m| m.modified()).ok().hash(&mut hash);
            }
        }
    }
    hash.finish()
}

pub struct Item(String, String, Option<Action>);
pub fn row(icon: &str, label: &str, a: Action) -> Item {
    Item(icon.into(), label.into(), Some(a))
}
fn line() -> Item {
    Item(String::new(), String::new(), None)
}
fn item_height(item: &Item) -> i32 {
    match item.2 {
        Some(Action::ReadNotice(_)) => 94,
        Some(_) => 33,
        None => 9,
    }
}
pub fn is_history(items: &[Item]) -> bool {
    items
        .iter()
        .any(|i| matches!(i.2, Some(Action::ClearNotices)))
}
pub fn last_offset(items: &[Item], available: i32) -> usize {
    let mut total = 14;
    for (index, item) in items.iter().enumerate().rev() {
        total += item_height(item);
        if total > available {
            return (index + 1).min(items.len().saturating_sub(1));
        }
    }
    0
}
pub fn height(items: &[Item]) -> i32 {
    14 + items.iter().map(item_height).sum::<i32>()
}
pub fn menu(c: &mut Canvas, items: &[Item], offset: usize) {
    let mut y = 7;
    for Item(icon, label, a) in items.iter().skip(offset) {
        if let Some(a) = a {
            if let Action::ReadNotice(id) = a {
                tray::card(c, *id, y);
                y += 94;
                continue;
            }
            if matches!(a, Action::Preference(0)) {
                for (x, delta, glyph) in [(c.w - 81, -1, "\u{e76b}"), (c.w - 43, 1, "\u{e76c}")] {
                    c.hit(R(x, y, 34, 32), Action::Alpha(delta));
                    c.glyph(R(x, y, 34, 32), glyph);
                }
            } else {
                c.hit(R(5, y, c.w - 10, 32), a.clone());
            }
            if icon.chars().count() == 1 {
                c.text(R(9, y, 33, 32), icon, 16, DIM, true)
            } else if !icon.is_empty() {
                c.icon(17, y + 8, 16, icon)
            }
            let left = if icon.is_empty() {
                if matches!(items.first(), Some(Item(_, _, Some(Action::Arrange(_))))) {
                    38
                } else {
                    16
                }
            } else {
                46
            };
            c.text(R(left, y, c.w - left - 9, 32), label, 13, WHITE, false);
            if matches!(a, Action::PowerMenu) {
                c.glyph(R(c.w - 32, y, 24, 32), "\u{e76c}");
            }
            y += 33;
        } else {
            c.fill(R(10, y + 4, c.w - 20, 1), LINE, 0);
            y += 9;
        }
    }
}
pub fn render(c: &mut Canvas, s: &State) {
    let d = &s.bar;
    let mut x = d.origin(c.w) + 148;
    let mut remaining = d.budget(c.w);
    let offset = s.dock_offset.min(d.last_offset(c.w));
    for (j, (g, &width)) in d.groups.iter().zip(&d.widths).enumerate().skip(offset) {
        if remaining < width && j != offset {
            break;
        }
        let width = width.min(remaining);
        if width < 36 {
            break;
        }
        remaining -= width;
        let label = g.windows.first().filter(|_| d.labels);
        let cy = c.h / 2;
        let r = R(x, 2, width - 4, c.h - 5);
        let active = g.windows.iter().any(|w| w.h == d.active);
        if active {
            c.fill(r, 0x354151, 8);
        }
        if !g.windows.is_empty() {
            let n = if active { 20 } else { 7 };
            c.fill(
                R(x + (r.2 - n) / 2, c.h - 5, n, 3),
                if active { accent() } else { 0xababaf },
                2,
            );
        }
        c.hit(r, Action::DockItem(j));
        let dy = if r.contains(c.mouse.0, c.mouse.1) {
            (c.progress * 2.).round() as i32
        } else {
            0
        };
        let n = ([24, 20, 30][d.size] + 2 * dy).min(c.h - 10);
        c.icon(
            x + (if label.is_some() { 40 } else { r.2 } - n) / 2,
            cy - n / 2 - dy,
            n,
            if g.windows.first().is_some_and(|win| win.h == s.win[FILES]) {
                &s.folder_icon
            } else {
                &g.pin.icon
            },
        );
        if let Some(win) = label {
            c.text(R(x + 39, 0, width - 49, c.h), &win.title, 12, WHITE, false);
        }
        x += width;
    }
}
pub fn launcher(g: &Group) -> Action {
    if g.exe == manager::executable() {
        Action::Manager
    } else if name(&g.exe).eq_ignore_ascii_case("explorer") {
        Action::Files
    } else {
        g.pin.action()
    }
}
pub fn click(i: usize, right: bool) {
    use Action::*;
    let Some(g) = state(|s| s.bar.groups.get(i).cloned()) else {
        return;
    };
    if !right && g.windows.len() < 2 {
        if let Some(w) = g.windows.first() {
            w.activate(true)
        } else {
            action(DOCK, launcher(&g), 0)
        }
        return;
    }
    let mut items = Vec::new();
    if g.windows.len() > 1 {
        for w in g.windows.iter() {
            items.push(row(&g.pin.icon, &w.title, Focus(w.clone())));
        }
        items.push(line());
    }
    let app = name(&g.exe).to_lowercase();
    if right {
        if app == "explorer" {
            for (i, label) in [
                (0, "Desktop"),
                (2, "Downloads"),
                (1, "Documents"),
                (3, "Pictures"),
                (4, "Music"),
                (5, "Videos"),
            ] {
                let p = state(|s| s.folders[i].clone());
                items.push(row(&p, label, Open(p.clone())));
            }
            items.push(line());
        }
        if matches!(app.as_str(), "firefox" | "chrome" | "msedge" | "brave") {
            let firefox = app == "firefox";
            let private = match app.as_str() {
                "firefox" => "-private-window",
                "msedge" => "-inprivate",
                _ => "--incognito",
            };
            for (icon, label, args) in [
                (
                    "\u{e710}",
                    "Open new tab",
                    if firefox {
                        "-new-tab about:newtab"
                    } else {
                        "chrome://newtab/"
                    },
                ),
                (
                    "\u{e78b}",
                    "Open new window",
                    if firefox {
                        "-new-window about:blank"
                    } else {
                        "--new-window"
                    },
                ),
                ("\u{e72e}", "New private window", private),
            ] {
                items.push(row(icon, label, Browser(g.exe.clone(), args)));
            }
            items.push(line());
        }
    }
    if !g.exe.is_empty() {
        items.push(row(&g.pin.icon, &g.pin.name, launcher(&g)));
    } else if let Some(w) = g.windows.first() {
        items.push(row(&g.pin.icon, &w.title, Focus(w.clone())));
    }
    if right && !g.windows.is_empty() && state(|s| s.standalone) {
        spaces::move_items(&mut items, &g.windows);
    }
    if right && !g.exe.is_empty() && g.exe != manager::executable() {
        items.push(row(
            if g.pinned { "\u{e77a}" } else { "\u{e718}" },
            if g.pinned {
                "Unpin from WinFerris"
            } else {
                "Pin to WinFerris"
            },
            PinApp(g.exe.clone(), !g.pinned),
        ));
    }
    if right && !g.windows.is_empty() {
        items.push(line());
        if !g.exe.is_empty()
            && !g
                .exe
                .to_lowercase()
                .starts_with(&known(&FOLDERID_Windows).to_lowercase())
            && app != "explorer"
            && g.exe != manager::executable()
            && g.windows.iter().all(|w| w.pid == g.windows[0].pid)
        {
            items.push(row(
                "\u{e711}",
                "End task",
                End(g.windows[0].clone(), g.exe.clone()),
            ));
        }
        items.push(row(
            "\u{e8bb}",
            if g.windows.len() > 1 {
                "Close all windows"
            } else {
                "Close window"
            },
            CloseGroup(g.windows),
        ));
    }
    show(items);
}
pub fn show(items: Vec<Item>) {
    state(|s| {
        s.tray_open = items.iter().any(|r| matches!(r.2, Some(Action::Notify(_))));
        s.desk_menu = false;
        s.menu_offset = 0;
        s.bar.menu = items;
        s.selected.clear()
    });
    popup(MENU);
}
pub fn settings() {
    use Action::*;
    show(state(|s| {
        let d = &s.bar;
        vec![
            row(
                "\u{e7f4}",
                if d.floating {
                    "Taskbar     Floating & rounded"
                } else {
                    "Taskbar     Windows"
                },
                Preference(4),
            ),
            row(
                "\u{e740}",
                &format!("Taskbar height     {} px", d.pixels()),
                Preference(5),
            ),
            line(),
            row(
                "\u{e790}",
                &format!("Opacity       {}%", d.alpha()),
                Preference(0),
            ),
            row(
                "\u{e8a9}",
                &format!("Icons     {}", ["Medium", "Small", "Large"][d.size]),
                Preference(1),
            ),
            row(
                "\u{e8ec}",
                if d.labels {
                    "Labels     On"
                } else {
                    "Labels     Off"
                },
                Preference(2),
            ),
            row(
                "\u{e7f4}",
                if d.primary_only {
                    "Primary monitor only"
                } else {
                    "All monitors"
                },
                Preference(3),
            ),
            line(),
            row("\u{e72c}", "Refresh Windows pins", ReloadPins),
            row("\u{e713}", "Installation & recovery", Setup),
            row("\u{e946}", "Third-party notices", Notices),
            line(),
            row("\u{e73e}", "Done", HidePopup),
        ]
    }));
}
pub fn change(option: usize, pin: Option<(String, bool)>) {
    let h = state(|s| {
        let d = &mut s.bar;
        if let Some((exe, on)) = pin {
            d.overrides.retain(|p| !p[1..].eq_ignore_ascii_case(&exe));
            if !on || !d.pins.iter().any(|p| p.exe == exe) {
                d.overrides
                    .push(format!("{}{exe}", if on { '+' } else { '-' }));
            }
            d.reload();
        } else {
            match option {
                0 => d.opacity = 54,
                1 => d.size = (d.size + 1) % 3,
                2 => d.labels = !d.labels,
                3 => d.primary_only = !d.primary_only,
                4 => d.floating = !d.floating,
                _ => d.height = (d.height + 1) % 4,
            }
        }
        d.widths.clear();
        d.save(s.win[DOCK]);
        for h in s.win {
            redraw(h);
        }
        s.win[DOCK]
    });
    tick();
    unsafe {
        PostMessageW(h, WM_APP, 0, 0);
    }
    if option < 6 {
        let origin = state(|s| s.win[MENU]);
        let mut old = RECT::default();
        unsafe {
            GetWindowRect(origin, &mut old);
        }
        settings();
        unsafe {
            SetWindowPos(
                origin,
                null_mut(),
                old.left,
                old.top,
                0,
                0,
                SWP_NOZORDER | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
    }
}
pub fn end(w: Window, path: String) {
    unsafe {
        if !w.valid()
            || w.pid == std::process::id()
            || path
                .to_lowercase()
                .starts_with(&known(&FOLDERID_Windows).to_lowercase())
        {
            return;
        }
        let h = OpenProcess(
            PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_TERMINATE,
            0,
            w.pid,
        );
        if h.is_null() {
            MessageBoxW(
                null_mut(),
                wide("Access denied.").as_ptr(),
                wide("WinFerris").as_ptr(),
                MB_OK,
            );
            return;
        }
        let mut critical = 1;
        if IsProcessCritical(h, &mut critical) != 0
            && critical == 0
            && image_path(w.pid) == path
            && MessageBoxW(
                null_mut(),
                wide(&format!(
                    "End {} (PID {})? Unsaved changes will be lost.",
                    name(&path),
                    w.pid
                ))
                .as_ptr(),
                wide("WinFerris").as_ptr(),
                MB_YESNO | MB_DEFBUTTON2 | MB_ICONWARNING,
            ) == IDYES
            && w.valid()
        {
            TerminateProcess(h, 1);
        }
        CloseHandle(h);
    }
}

pub fn forget_minimized() {
    state(|s| s.bar.minimized.clear());
}
pub fn desktop() {
    let (restore, windows) = state(|s| {
        let d = &mut s.bar;
        if !d.minimized.is_empty() {
            return (true, std::mem::take(&mut d.minimized));
        }
        d.minimized = d
            .groups
            .iter()
            .flat_map(|g| g.windows.iter())
            .filter(|w| unsafe { IsIconic(w.h) == 0 })
            .cloned()
            .collect();
        (false, d.minimized.clone())
    });
    for win in windows.into_iter().rev().filter(Window::valid) {
        unsafe {
            ShowWindowAsync(win.h, if restore { SW_RESTORE } else { SW_MINIMIZE });
        }
    }
}
pub fn switcher() {
    if !state(|s| s.standalone || s.tray_preview) {
        spaces::native_shortcut(VK_TAB);
        return;
    }
    let mut items = state(|s| {
        s.bar
            .groups
            .iter()
            .flat_map(|g| {
                g.windows
                    .iter()
                    .map(|w| row(&g.pin.icon, &w.title, Action::Focus(w.clone())))
            })
            .collect::<Vec<_>>()
    });
    spaces::menu(&mut items);
    show(items);
}

pub fn change_alpha(delta: i32) {
    state(|s| {
        s.bar.opacity = (i32::from(s.bar.alpha()) + delta).clamp(5, 100) as u8;
        let label = format!("Opacity       {}%", s.bar.alpha());
        for item in &mut s.bar.menu {
            if matches!(item.2, Some(Action::Preference(0))) {
                item.1 = label.clone();
            }
        }
        s.bar.save(s.win[DOCK]);
        for h in s.win {
            redraw(h);
        }
        for &(h, _) in &s.bar.mirrors {
            redraw(h);
        }
    });
}

pub fn menu_width(items: &[Item]) -> i32 {
    if is_history(items) {
        374
    } else if matches!(items.first(), Some(Item(_, _, Some(Action::Arrange(_))))) {
        256
    } else if items
        .iter()
        .any(|i| matches!(i.2, Some(Action::PowerMenu | Action::Power(_))))
    {
        206
    } else {
        294
    }
}
pub fn quick(start: bool) {
    use Action::*;
    let run = |label: &str, target: &str| {
        let path = if target.ends_with(".msc") {
            Path::new(&known(&FOLDERID_System))
                .join(target)
                .display()
                .to_string()
        } else if target == "wt.exe" {
            Path::new(&known(&FOLDERID_LocalAppData))
                .join(r"Microsoft\WindowsApps\wt.exe")
                .display()
                .to_string()
        } else {
            target.into()
        };
        row("", label, Run(path))
    };
    let items = if start {
        vec![
            run("Installed apps", "ms-settings:appsfeatures"),
            run("Power Options", "ms-settings:powersleep"),
            run("Event Viewer", "eventvwr.msc"),
            run("System", "ms-settings:about"),
            run("Device Manager", "devmgmt.msc"),
            run("Network Connections", "ms-settings:network"),
            run("Disk Management", "diskmgmt.msc"),
            run("Computer Management", "compmgmt.msc"),
            run("Terminal", "wt.exe"),
            row("", "Terminal (Admin)", AdminTerminal),
            line(),
            row("", "Task Manager", Manager),
            run("Settings", "ms-settings:"),
            row("", "File Explorer", Files),
            row("", "Search", Show(START)),
            row("", "Run", RunTask),
            line(),
            row("", "Shut down or sign out", PowerMenu),
            row("", "Desktop", Desktop),
        ]
    } else {
        vec![
            row("", "Cascade windows", Arrange(0)),
            row("", "Show windows stacked", Arrange(1)),
            row("", "Show windows side by side", Arrange(2)),
            row("", "Show the desktop", Desktop),
            line(),
            row("", "Task Manager", Manager),
            line(),
            row("", "Properties", BarOptions),
            row("", "WinFerris Settings", Settings),
        ]
    };
    show(items)
}
pub fn options() {
    use Action::*;
    let mut items = vec![
        row("", "File Explorer", Files),
        row("", "Refresh Windows pins", ReloadPins),
        row("", "WinFerris Settings", Settings),
        row("", "Third-party notices", Notices),
        line(),
    ];
    if state(|s| s.standalone) {
        items.push(row("", "Manage sign-in shell", Setup));
        items.push(row("", "Explorer for this session", Quit));
    } else {
        items.push(row("", "Exit WinFerris", Quit));
    }
    show(items)
}
pub fn power_menu() {
    show(
        ["Sign out", "Shut down", "Restart"]
            .iter()
            .enumerate()
            .map(|(i, name)| row("", name, Action::Power(i)))
            .collect(),
    )
}
pub fn power(i: usize) {
    let Some(&(name, arg)) = [("Sign out", "/l"), ("Shut down", "/s"), ("Restart", "/r")].get(i)
    else {
        return;
    };
    unsafe {
        if MessageBoxW(
            state(|s| s.win[DOCK]),
            wide(&format!("{name} now? Save your work first.")).as_ptr(),
            wide("WinFerris").as_ptr(),
            MB_YESNO | MB_DEFBUTTON2 | MB_ICONQUESTION,
        ) != IDYES
        {
            return;
        }
    }
    use std::os::windows::process::CommandExt;
    let mut cmd =
        std::process::Command::new(Path::new(&known(&FOLDERID_System)).join("shutdown.exe"));
    cmd.creation_flags(0x08000000).arg(arg);
    if i != 0 {
        cmd.args(["/t", "0"]);
    }
    if let Err(e) = cmd.spawn() {
        filemenu::error(state(|s| s.win[DOCK]), &e.to_string());
    }
}
pub fn arrange(mode: u8) {
    unsafe {
        let r = pointer_area();
        if mode == 0 {
            CascadeWindows(null_mut(), MDITILE_SKIPDISABLED, &r, 0, null());
        } else {
            TileWindows(
                null_mut(),
                if mode == 1 {
                    MDITILE_HORIZONTAL
                } else {
                    MDITILE_VERTICAL
                },
                &r,
                0,
                null(),
            );
        }
    }
}

#[test]
fn label_sizes() {
    unsafe {
        CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32);
    }
    let mut bar = Dock {
        labels: true,
        ..Default::default()
    };
    let mut g = Group {
        pin: Pin::new("Files".into(), "explorer.exe".into()),
        exe: String::new(),
        windows: vec![],
        pinned: true,
    };
    assert_eq!(bar.tile_width(&g), 46);
    g.windows.push(Window {
        h: null_mut(),
        pid: 0,
        title: "This PC".into(),
    });
    let short = bar.tile_width(&g);
    assert!((78..100).contains(&short));
    g.windows[0].title = "Downloads".into();
    let medium = bar.tile_width(&g);
    assert!(medium > short);
    g.windows[0].title = "very long title ".repeat(20);
    assert_eq!(bar.tile_width(&g), 164);
    bar.widths = vec![short, medium, 164];
    assert_eq!(bar.last_offset(365 + medium + 164), 1);
    assert_eq!(bar.last_offset(365 + short + medium + 164), 0);
    bar.floating = true;
    assert_eq!(bar.span(1920), 158 + short + medium + 164);
    println!("This PC: {} px, Downloads: {} px", short - 4, medium - 4);
    draw::shutdown();
    unsafe {
        CoUninitialize();
    }
}
