use super::*;
mod views;
use std::collections::{HashMap, VecDeque};
use windows_sys::Win32::System::{Diagnostics::ToolHelp::*, ProcessStatus::*, Threading::*};
#[derive(Default)]
pub struct Manager {
    pub page: usize,
    pub resource: usize,
    pub expanded: Option<u32>,
    pub pick: String,
    items: Vec<inventory::Item>,
    started: String,
    ram_bytes: (u64, u64),
    pub collapsed: bool,
    rows: Vec<Row>,
    seen: HashMap<(u32, u64), Row>,
    last: HashMap<(u32, u64), u64>,
    times: Option<(u64, u64)>,
    cpu: Option<f64>,
    ram: u32,
    history: VecDeque<[Option<f64>; 6]>,
    sampler: Option<metrics::Sampler>,
    frame: metrics::Frame,
    pub remote: Option<metrics::Channel>,
    policies: HashMap<(u32, u64), (Power, u32)>,
    pub query: String,
    pub offset: usize,
    sort: usize,
    descending: bool,
    pub selected: Option<(u32, u64)>,
    pub restore: Option<RECT>,
    pub paused: bool,
}
#[derive(Clone)]
struct Row {
    user: String,
    arch: String,
    observed_mb: Option<f64>,
    eco: Option<bool>,
    disk: Option<f64>,
    network: Option<f64>,
    gpu: Option<f64>,
    engine: String,
    group: usize,
    cpu_time: u64,
    session: u32,
    name: String,
    path: String,
    pid: u32,
    start: u64,
    threads: u32,
    mem: Option<usize>,
    cpu: Option<f64>,
}
fn ticks(t: FILETIME) -> u64 {
    (t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64
}
fn times(h: HANDLE) -> Option<(u64, u64)> {
    unsafe {
        let (mut a, mut b, mut c, mut d) = Default::default();
        (GetProcessTimes(h, &mut a, &mut b, &mut c, &mut d) != 0)
            .then(|| (ticks(a), ticks(c) + ticks(d)))
    }
}
fn share(delta: u64, total: u64) -> Option<f64> {
    (total > 0).then(|| 100. * delta.min(total) as f64 / total as f64)
}
pub fn executable() -> String {
    format!(r"{}\Taskmgr.exe", known(&FOLDERID_System))
}
impl Manager {
    pub fn section(&mut self, i: usize) {
        if i != self.page {
            self.query.clear();
            self.pick.clear();
            self.sort = 0;
            self.descending = false;
            self.order();
        }
        self.page = i;
        if i == 3 {
            self.items = inventory::startup()
        }
        if i == 6 {
            self.items = inventory::services()
        }
        if i == 5 {
            self.update()
        }
    }
    pub fn clear_history(&mut self) {
        self.seen.clear();
        self.offset = 0;
        let (t, d) = clock();
        self.started = format!("{d} {t}")
    }
    pub fn stop(&mut self) {
        self.sampler = None;
        self.remote = None;
        self.frame = Default::default();
        self.times = None;
        self.cpu = None;
        self.last.clear();
    }
    pub fn update(&mut self) {
        self.frame = self
            .sampler
            .get_or_insert_with(metrics::Sampler::start)
            .sample();
        if let Some(remote) = &self.remote {
            self.frame.traffic = remote.read();
        }

        unsafe {
            if self.started.is_empty() {
                self.clear_history();
            }
            if self.page == 3 {
                self.items = inventory::startup();
            }
            if self.page == 6 {
                self.items = inventory::services();
            }
            let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if snap == INVALID_HANDLE_VALUE {
                return;
            }
            let (mut idle, mut kernel, mut user) = Default::default();
            GetSystemTimes(&mut idle, &mut kernel, &mut user);
            let total = ticks(kernel) + ticks(user);
            let idle = ticks(idle);
            let mut delta = 0;
            if let Some((t, i)) = self.times.replace((total, idle)) {
                delta = total.saturating_sub(t);
                self.cpu = share(delta.saturating_sub(idle.saturating_sub(i)), delta);
            }
            let mut mem = MEMORYSTATUSEX {
                dwLength: size_of::<MEMORYSTATUSEX>() as u32,
                ..Default::default()
            };
            if GlobalMemoryStatusEx(&mut mem) != 0 {
                self.ram = mem.dwMemoryLoad;
                self.ram_bytes = (mem.ullTotalPhys - mem.ullAvailPhys, mem.ullTotalPhys);
            }
            if self.cpu.is_some() {
                self.history.push_back([
                    self.cpu,
                    Some(self.ram as f64),
                    self.frame.disk,
                    self.frame.network,
                    self.frame.gpu,
                    self.frame.mbps,
                ]);
                if self.history.len() > 60 {
                    self.history.pop_front();
                }
            }
            let mut entry = PROCESSENTRY32W {
                dwSize: size_of::<PROCESSENTRY32W>() as u32,
                ..Default::default()
            };
            let mut more = Process32FirstW(snap, &mut entry);
            let mut next = HashMap::new();
            let mut apps = std::collections::HashSet::<u32>::new();
            unsafe extern "system" fn visit(hwnd: HWND, data: LPARAM) -> i32 {
                unsafe {
                    if IsWindowVisible(hwnd) != 0
                        && GetWindow(hwnd, GW_OWNER).is_null()
                        && GetWindowTextLengthW(hwnd) > 0
                        && GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW == 0
                    {
                        let mut id = 0;
                        GetWindowThreadProcessId(hwnd, &mut id);
                        (*(data as *mut std::collections::HashSet<u32>)).insert(id);
                    }
                    1
                }
            }
            EnumWindows(Some(visit), (&raw mut apps) as isize);
            let root = known(&FOLDERID_Windows).to_lowercase();
            self.rows.clear();
            while more != 0 {
                let pid = entry.th32ProcessID;
                let traffic = self
                    .frame
                    .traffic
                    .as_ref()
                    .map(|map| map.get(&pid).copied().unwrap_or_default());
                let engine = self.frame.engines.get(&pid);
                let mut row = Row {
                    user: String::new(),
                    arch: String::new(),
                    observed_mb: None,
                    eco: None,
                    disk: traffic.map(|t| t.0),
                    network: traffic.map(|t| t.1),
                    gpu: self.frame.gpu.map(|_| engine.map_or(0., |e| e.0)),
                    engine: engine.map(|e| e.1.clone()).unwrap_or_default(),
                    group: 1,
                    cpu_time: 0,
                    session: u32::MAX,
                    name: String::from_utf16_lossy(
                        &entry.szExeFile
                            [..entry.szExeFile.iter().position(|&x| x == 0).unwrap_or(260)],
                    ),
                    pid,
                    threads: entry.cntThreads,
                    start: 0,
                    path: "stock:2".into(),
                    mem: None,
                    cpu: None,
                };
                let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
                if !h.is_null() {
                    if self.page == 5 {
                        (row.user, row.arch) = inventory::identity(h);
                    }
                    row.eco = power(h).map(eco_on);
                    if let Some((start, t)) = times(h) {
                        row.start = start;
                        row.cpu_time = t;
                        next.insert((pid, start), t);
                        row.cpu = self
                            .last
                            .get(&(pid, start))
                            .and_then(|p| share(t.saturating_sub(*p), delta));
                    }
                    let mut buf = [0u16; 1024];
                    let mut len = buf.len() as u32;
                    if QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut len) != 0 {
                        row.path = String::from_utf16_lossy(&buf[..len as usize]);
                    }
                    let mut m = PROCESS_MEMORY_COUNTERS::default();
                    if GetProcessMemoryInfo(h, &mut m, size_of::<PROCESS_MEMORY_COUNTERS>() as u32)
                        != 0
                    {
                        row.mem = Some(m.WorkingSetSize)
                    }
                    CloseHandle(h);
                }
                windows_sys::Win32::System::RemoteDesktop::ProcessIdToSessionId(
                    pid,
                    &mut row.session,
                );
                row.group = if apps.contains(&pid) {
                    0
                } else if pid <= 4 || row.path.to_lowercase().starts_with(&root) {
                    2
                } else {
                    1
                };
                self.rows.push(row);
                more = Process32NextW(snap, &mut entry);
            }
            CloseHandle(snap);
            for row in &self.rows {
                if row.start != 0 && row.group == 0 {
                    let id = (row.pid, row.start);
                    let old = self.seen.entry(id).or_insert_with(|| {
                        let mut snap = row.clone();
                        snap.cpu_time = 0;
                        snap
                    });
                    old.mem = old.mem.max(row.mem);
                    if let Some(mbps) = row.network {
                        *old.observed_mb.get_or_insert(0.) += mbps / 8. * delta as f64
                            / 10_000_000.
                            / GetActiveProcessorCount(0xffff).max(1) as f64;
                    }
                    if let Some(t) = self.last.get(&id) {
                        old.cpu_time += row.cpu_time.saturating_sub(*t);
                    }
                }
            }
            self.policies.retain(|id, _| next.contains_key(id));
            self.last = next;
            if self.selected.is_some_and(|id| !self.last.contains_key(&id)) {
                self.selected = None;
            }
            self.order();
        }
    }
    fn order(&mut self) {
        let sort = self.sort;
        let desc = self.descending;
        self.rows.sort_by(|a, b| {
            let cmp = match sort {
                1 => a.pid.cmp(&b.pid),
                2 => a
                    .cpu
                    .partial_cmp(&b.cpu)
                    .unwrap_or(std::cmp::Ordering::Equal),
                3 => a.mem.cmp(&b.mem),
                4 => a.threads.cmp(&b.threads),
                5 => a
                    .disk
                    .partial_cmp(&b.disk)
                    .unwrap_or(std::cmp::Ordering::Equal),
                6 => a
                    .network
                    .partial_cmp(&b.network)
                    .unwrap_or(std::cmp::Ordering::Equal),
                7 => a
                    .gpu
                    .partial_cmp(&b.gpu)
                    .unwrap_or(std::cmp::Ordering::Equal),
                _ => a
                    .name
                    .to_ascii_lowercase()
                    .cmp(&b.name.to_ascii_lowercase()),
            };
            (if desc { cmp.reverse() } else { cmp }).then(a.pid.cmp(&b.pid))
        })
    }
    pub fn sort(&mut self, col: usize) {
        self.descending = if self.sort == col {
            !self.descending
        } else {
            col >= 2
        };
        self.sort = col;
        self.offset = 0;
        self.order()
    }
    fn filtered(&self) -> impl Iterator<Item = &Row> {
        let q = self.query.to_lowercase();
        self.rows
            .iter()
            .filter(move |r| r.name.to_lowercase().contains(&q) || r.pid.to_string().contains(&q))
    }
    pub fn scroll(&mut self, d: isize, height: i32) {
        if matches!(self.page, 3 | 6) {
            let n = self
                .items
                .iter()
                .filter(|r| views::matches(r, &self.query))
                .count();
            let limit = if self.page == 3 {
                (height - 170) / 28
            } else {
                (height - 109) / 21
            };
            self.offset = self
                .offset
                .saturating_add_signed(d)
                .min(n.saturating_sub(limit.max(0) as usize));
            return;
        }
        let limit = match self.page {
            5 => ((height - 110) / 19).max(0) as usize,
            2 => ((height - 176) / 28).max(0) as usize,
            _ => capacity(height),
        };
        self.offset = self
            .offset
            .saturating_add_signed(d)
            .min(self.lines().len().saturating_sub(limit))
    }
    pub fn choice(&self) -> Option<(String, u32, u64)> {
        self.filtered()
            .find(|r| {
                Some((r.pid, r.start)) == self.selected
                    && r.start > 0
                    && r.pid != std::process::id()
                    && !r.name.eq_ignore_ascii_case("explorer.exe")
            })
            .map(|r| (r.name.clone(), r.pid, r.start))
    }
}
fn capacity(h: i32) -> usize {
    ((h - 155).max(0) / 28) as usize
}
pub fn close_window(owner: HWND) {
    unsafe {
        let Some((name, pid, start)) = state(|s| s.manager.choice()) else {
            return;
        };
        let title = wide("WinRust Task Manager");
        let mut search = (pid, null_mut::<std::ffi::c_void>());
        unsafe extern "system" fn find(h: HWND, l: LPARAM) -> i32 {
            unsafe {
                let pair = &mut *(l as *mut (u32, HWND));
                let mut id = 0;
                GetWindowThreadProcessId(h, &mut id);
                if id == pair.0
                    && IsWindowVisible(h) != 0
                    && GetWindow(h, GW_OWNER).is_null()
                    && GetWindowTextLengthW(h) > 0
                {
                    pair.1 = h;
                    return 0;
                }
                1
            }
        }
        EnumWindows(Some(find), (&raw mut search) as isize);
        let window = search.1;
        if window.is_null() {
            MessageBoxW(
                owner,
                wide("No visible application window for this process.").as_ptr(),
                title.as_ptr(),
                MB_OK,
            );
            return;
        }
        let mut caption = [0u16; 256];
        let n = GetWindowTextW(window, caption.as_mut_ptr(), 256);
        let question = format!(
            "Ask {name} (PID {pid}) to close this window?\n\n{}",
            String::from_utf16_lossy(&caption[..n as usize])
        );
        if MessageBoxW(
            owner,
            wide(&question).as_ptr(),
            title.as_ptr(),
            MB_YESNO | MB_DEFBUTTON2 | MB_ICONQUESTION,
        ) != IDYES
        {
            return;
        }
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        let mut id = 0;
        GetWindowThreadProcessId(window, &mut id);
        let ok = !h.is_null()
            && id == pid
            && times(h).is_some_and(|t| t.0 == start)
            && PostMessageW(window, WM_CLOSE, 0, 0) != 0;
        if !h.is_null() {
            CloseHandle(h);
        }
        if !ok {
            MessageBoxW(
                owner,
                wide("Window unavailable or access denied.").as_ptr(),
                title.as_ptr(),
                MB_ICONWARNING,
            );
        }
    }
}
enum Line<'a> {
    Heading(String),
    Item(&'a Row),
}
impl Manager {
    fn lines(&self) -> Vec<Line<'_>> {
        let mut lines = Vec::new();
        if self.page == 0 {
            for (group, name) in ["Apps", "Background processes", "Windows processes"]
                .iter()
                .enumerate()
            {
                let items = self
                    .filtered()
                    .filter(|r| r.group == group)
                    .collect::<Vec<_>>();
                if !items.is_empty() {
                    lines.push(Line::Heading(format!("{name} ({})", items.len())));
                    lines.extend(items.into_iter().map(Line::Item));
                }
            }
        } else if self.page == 2 {
            let q = self.query.to_lowercase();
            let mut rows = self
                .seen
                .values()
                .filter(|r| r.name.to_lowercase().contains(&q) || r.pid.to_string().contains(&q))
                .collect::<Vec<_>>();
            rows.sort_by_key(|r| (std::cmp::Reverse(r.cpu_time), r.pid));
            lines.extend(rows.into_iter().map(Line::Item));
        } else if self.page == 4 {
            let mut sessions = std::collections::BTreeMap::new();
            for r in self.filtered() {
                sessions.entry(r.session).or_insert_with(Vec::new).push(r);
            }
            for (id, rows) in sessions {
                let label = session_name(id);
                lines.push(Line::Heading(format!("{label} ({})", rows.len())));
                lines.extend(rows.into_iter().map(Line::Item))
            }
        } else {
            lines.extend(self.filtered().map(Line::Item));
        }
        lines
    }
}
fn session_name(id: u32) -> String {
    unsafe {
        use windows_sys::Win32::System::RemoteDesktop::*;
        let mut buf = null_mut();
        let mut size = 0;
        if id == u32::MAX {
            return "Unknown session".into();
        }
        if WTSQuerySessionInformationW(null_mut(), id, WTSUserName, &mut buf, &mut size) != 0
            && !buf.is_null()
        {
            let value = String::from_utf16_lossy(std::slice::from_raw_parts(
                buf,
                (size as usize / 2).saturating_sub(1),
            ));
            WTSFreeMemory(buf.cast());
            if !value.is_empty() {
                return value;
            }
        }
        format!("Session {id}")
    }
}
const RULE: u32 = 0x303134;
const MUTED: u32 = 0x92969d;
fn percent(v: Option<f64>) -> String {
    v.map(|n| {
        if n > 0. && n < 0.5 {
            "<1%".into()
        } else {
            format!("{n:.0}%")
        }
    })
    .unwrap_or("—".into())
}
fn rate(v: Option<f64>, unit: &str) -> String {
    v.map(|n| {
        if n == 0. {
            format!("0 {unit}")
        } else if n < 0.1 {
            format!("<0.1 {unit}")
        } else {
            format!("{n:.1} {unit}")
        }
    })
    .unwrap_or("—".into())
}
pub fn render(c: &mut Canvas, m: &Manager) {
    use Action::*;
    let (w, h) = (c.w, c.h);
    let side = if m.collapsed || w < 950 { 49 } else { 242 };
    c.fill(R(0, 0, w, h), 0x202123, 0);
    c.fill(R(side, 41, w - side, h - 41), 0x19191b, 9);
    c.icon(19, 13, 16, &executable());
    c.text(R(56, 0, 133, 41), "Task Manager", 12, WHITE, false);
    if m.page != 1 && m.page != 7 {
        let sw = ((w - 410).min(w / 3)).clamp(200, 600);
        let sx = (w - sw) / 2 - 15;
        c.fill(R(sx, 4, sw, 32), 0x2d2e31, 5);
        c.text(R(sx + 5, 4, 32, 32), "\u{e721}", 13, DIM, true);
        c.text(
            R(sx + 46, 4, sw - 53, 32),
            if m.query.is_empty() {
                "Type a name or PID to search"
            } else {
                &m.query
            },
            14,
            if m.query.is_empty() { DIM } else { WHITE },
            false,
        );
        c.hits.push((R(sx, 4, sw, 32), Section(m.page)));
    }
    for (j, col) in [0x28c840, 0xffbd2e, 0xff605a].into_iter().enumerate() {
        let x = w - 102 + j as i32 * 39;
        c.hit(R(x - 16, 0, 32, 26), [Min, Max, Hide][j].clone());
        c.fill(R(x - 6, 5, 12, 12), col, 6)
    }
    c.hit(R(5, 45, 40, 38), ToggleSidebar);
    c.text(R(5, 45, 40, 38), "\u{e700}", 15, WHITE, true);
    let nav = [
        ("Processes", "\u{e8a9}"),
        ("Performance", "\u{e9d9}"),
        ("App history", "\u{e81c}"),
        ("Startup apps", "\u{ec4a}"),
        ("Users", "\u{e716}"),
        ("Details", "\u{e8fd}"),
        ("Services", "\u{e713}"),
        ("Settings", "\u{e713}"),
    ];
    for (i, (t, g)) in nav.iter().enumerate() {
        let y = if i == 7 { h - 44 } else { 87 + i as i32 * 40 };
        let r = R(5, y, side - 10, 36);
        if i == m.page {
            c.fill(r, 0x2c2d30, 5);
            c.fill(R(5, y + 10, 3, 16), 0x66849a, 2)
        }
        c.hit(r, Section(i));
        c.text(R(6, y, 38, 36), g, 14, WHITE, true);
        if side > 50 {
            c.text(R(49, y, side - 59, 36), t, 14, WHITE, false)
        }
    }
    c.text(R(side + 17, 42, 160, 49), nav[m.page].0, 14, WHITE, false);
    c.fill(R(side, 90, w - side, 1), RULE, 0);
    if (1..=6).contains(&m.page) {
        views::render(c, m, side);
        return;
    }
    if m.page == 7 {
        for (i, (label, a)) in [
            (
                if m.paused {
                    "Resume live updates"
                } else {
                    "Pause live updates"
                },
                Pause,
            ),
            ("Open Windows Task Manager", Run(executable())),
            (
                if m.remote.as_ref().is_some_and(|r| r.failed()) {
                    "Detailed monitoring unavailable · reset"
                } else if m.remote.is_some() {
                    "Stop per-process disk and network monitoring"
                } else {
                    "Enable per-process disk and network monitoring (administrator)"
                },
                DetailsIO,
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let r = R(side + 18, 110 + i as i32 * 58, w - side - 38, 50);
            c.fill(r, 0x292a2d, 6);
            c.hit(r, a);
            c.text(R(r.0 + 15, r.1, r.2 - 30, r.3), label, 14, WHITE, false)
        }
        return;
    }
    if m.page == 2 {
        c.text(
            R(side + 145, 43, w - side - 550, 45),
            "Since monitoring started",
            12,
            DIM,
            false,
        );
    }
    let can_close = m.page != 2 && m.choice().is_some();
    let eco = m
        .rows
        .iter()
        .find(|r| Some((r.pid, r.start)) == m.selected && r.group != 2 && can_close)
        .and_then(|r| r.eco);
    if m.page == 0 && w - side > 710 {
        let r = R(side + 118, 50, 207, 32);
        let (label, button) = if m.remote.as_ref().is_some_and(|r| r.failed()) {
            ("Monitoring failed · Reset", true)
        } else if m.frame.traffic.is_some() {
            (
                if m.remote.is_some() {
                    "Disk & network live · Stop"
                } else {
                    "Disk & network live"
                },
                m.remote.is_some(),
            )
        } else if m.remote.is_some() {
            ("Starting monitor…", false)
        } else {
            ("Enable disk & network", true)
        };
        if button {
            c.hit(r, DetailsIO);
        }
        c.text(
            r,
            label,
            12,
            if m.frame.traffic.is_some() {
                0x80e080
            } else {
                BLUE
            },
            true,
        );
    }
    for (x, n, g, t, action) in [
        (w - 396, 115, "\u{e710}", "Run new task", Some(RunTask)),
        (
            w - 275,
            96,
            "\u{e711}",
            "End task",
            can_close.then_some(CloseApp),
        ),
        (
            w - 181,
            130,
            "\u{e8be}",
            "Efficiency mode",
            eco.map(|_| Eco),
        ),
        (w - 47, 42, "\u{e712}", "", Some(Section(7))),
    ] {
        let col = if t == "Efficiency mode" && eco == Some(true) {
            0x80e080
        } else if action.is_some() {
            WHITE
        } else {
            MUTED
        };
        if let Some(a) = action {
            c.hit(R(x, 49, n, 35), a)
        }
        c.text(R(x, 49, 32, 35), g, 15, col, true);
        if !t.is_empty() {
            c.text(R(x + 33, 49, n - 32, 35), t, 12, col, false)
        }
    }
    c.fill(R(w - 280, 51, 1, 31), RULE, 0);
    let width = w - side;
    let main = m.page == 0;
    let cols: Vec<(&str, i32, Option<usize>)> = if main {
        vec![
            ("Name", 405, Some(0)),
            ("Status", 115, None),
            ("CPU", 70, Some(2)),
            ("Disk", 70, Some(5)),
            ("Memory", 70, Some(3)),
            ("Network", 70, Some(6)),
            ("GPU", 70, Some(7)),
            ("GPU engine", 130, None),
        ]
    } else if m.page == 2 {
        vec![
            ("Name", 445, None),
            ("PID", 115, None),
            ("Peak memory", 220, None),
            ("CPU time", 220, None),
        ]
    } else {
        vec![
            ("Name", 406, Some(0)),
            ("PID", 96, Some(1)),
            ("CPU", 106, Some(2)),
            ("Memory", 126, Some(3)),
            ("Threads", 104, Some(4)),
            ("CPU time", 162, None),
        ]
    };
    let mut boundaries = vec![side];
    let mut sum = 0;
    for (_, frac, _) in &cols {
        sum += frac;
        boundaries.push(side + sum * width / 1000);
    }
    let end = cols.len();
    let cell = |i: usize, y: i32| {
        R(
            boundaries[i] + 6,
            y,
            boundaries[i + 1] - boundaries[i] - 12,
            28,
        )
    };
    for (i, (name, _, sort)) in cols.iter().enumerate() {
        let x = boundaries[i];
        let cw = boundaries[i + 1] - x;
        if i > 0 {
            c.fill(R(x, 91, 1, h - 107), RULE, 0)
        }
        if i >= 2 && i < end - 1 {
            c.fill(R(x + 1, 141, cw - 1, h - 156), 0x1e1e21, 0)
        }
        if let Some(sort) = sort {
            c.hit(R(x + 1, 91, cw - 1, 49), Sort(*sort));
            if *sort == m.sort {
                c.text(
                    R(x, 91, cw, 17),
                    if m.descending { "\u{e70d}" } else { "\u{e70e}" },
                    10,
                    DIM,
                    true,
                )
            }
        }
        if i >= 2 {
            let total = match *name {
                "CPU" => m.cpu.map(|v| format!("{v:.0}%")).unwrap_or("—".into()),
                "Memory" => format!("{}%", m.ram),
                "Disk" => percent(m.frame.disk),
                "Network" => percent(m.frame.network),
                "GPU" => percent(m.frame.gpu),
                _ => String::new(),
            };
            c.right(R(x + 4, 98, cw - 11, 21), &total, 15, WHITE);
        }
        let mut r = cell(i, 115);
        if i == 0 {
            r.0 += 10
        }
        if i < 2 || main && i == end - 1 {
            c.text(r, name, 12, WHITE, false)
        } else {
            c.right(r, name, 12, WHITE)
        }
    }
    c.fill(R(side, 140, width, 1), RULE, 0);
    let lines = m.lines();
    let count = lines.len();
    let limit = capacity(h);
    let first = m.offset.min(count.saturating_sub(limit));
    if count == 0 {
        c.label(R(side + 20, 152, width - 48, 36), "No matching processes")
    }
    for (j, line) in lines.into_iter().skip(first).take(limit).enumerate() {
        let y = 145 + j as i32 * 28;
        let row = match line {
            Line::Heading(t) => {
                c.text(R(side + 17, y, 320, 28), &t, 16, WHITE, false);
                continue;
            }
            Line::Item(r) => r,
        };
        let rect = R(side + 1, y, width - 11, 28);
        if m.selected == Some((row.pid, row.start)) {
            c.fill(rect, 0x31383e, 1)
        }
        c.hit(rect, SelectProcess(row.pid, row.start));
        let x = side + if main { 37 } else { 17 };
        c.icon(x, y + 6, 16, &row.path);
        c.text(
            R(x + 22, y, boundaries[1] - x - 28, 28),
            &row.name,
            12,
            WHITE,
            false,
        );
        for (i, (label, _, _)) in cols.iter().enumerate().skip(1) {
            let t = match *label {
                "Status" => {
                    if row.eco == Some(true) {
                        c.text(cell(i, y), "Efficiency mode", 12, 0x82e582, false)
                    }
                    continue;
                }
                "Disk" => rate(row.disk, "MB/s"),
                "Network" => rate(row.network, "Mbps"),
                "GPU" => percent(row.gpu),
                "PID" => row.pid.to_string(),
                "CPU" => row
                    .cpu
                    .map(|v| {
                        if v < 0.05 {
                            "0%".into()
                        } else {
                            format!("{v:.1}%")
                        }
                    })
                    .unwrap_or("—".into()),
                "Memory" | "Peak memory" => row
                    .mem
                    .map(|v| format!("{:.1} MB", v as f64 / 1048576.))
                    .unwrap_or("—".into()),
                "Threads" => row.threads.to_string(),
                "CPU time" => {
                    let t = row.cpu_time / 10_000_000;
                    format!("{:02}:{:02}:{:02}", t / 3600, t / 60 % 60, t % 60)
                }
                "GPU engine" => {
                    c.text(cell(i, y), &row.engine, 12, DIM, false);
                    continue;
                }
                _ => "—".into(),
            };
            if *label == "CPU" && row.cpu.unwrap_or_default() > 1. {
                c.fill(
                    R(
                        boundaries[i] + 1,
                        y,
                        boundaries[i + 1] - boundaries[i] - 1,
                        28,
                    ),
                    0x293641,
                    0,
                )
            }
            if i == 1 {
                c.text(cell(i, y), &t, 12, WHITE, false)
            } else {
                c.right(cell(i, y), &t, 12, if t == "—" { MUTED } else { WHITE })
            }
        }
    }
    if count > limit {
        let track = h - 178;
        let thumb = (track * limit as i32 / count as i32).max(30);
        let top = 157 + (track - thumb) * first as i32 / (count - limit) as i32;
        c.fill(R(w - 10, top, 2, thumb), 0x929292, 1)
    }
}
type Power = PROCESS_POWER_THROTTLING_STATE;
const SPEED: u32 = PROCESS_POWER_THROTTLING_EXECUTION_SPEED;
fn power(h: HANDLE) -> Option<Power> {
    unsafe {
        let mut value = Power {
            Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
            ..Default::default()
        };
        (GetProcessInformation(
            h,
            ProcessPowerThrottling,
            (&raw mut value).cast(),
            size_of::<Power>() as u32,
        ) != 0)
            .then_some(value)
    }
}
fn write_power(h: HANDLE, v: Power) -> bool {
    unsafe {
        SetProcessInformation(
            h,
            ProcessPowerThrottling,
            (&raw const v).cast(),
            size_of::<Power>() as u32,
        ) != 0
    }
}
fn eco_on(v: Power) -> bool {
    v.ControlMask & v.StateMask & SPEED != 0
}
fn set_eco(h: HANDLE, enable: bool, saved: Option<(Power, u32)>) -> Result<(Power, u32), String> {
    unsafe {
        let old = power(h).ok_or("Power information unavailable")?;
        let priority = GetPriorityClass(h);
        if priority == 0 {
            return Err("Priority unavailable".into());
        }
        let mut v = old;
        let new_priority = if enable {
            v.ControlMask |= SPEED;
            v.StateMask |= SPEED;
            IDLE_PRIORITY_CLASS
        } else {
            let (prev, p) = saved.unwrap_or((
                Power::default(),
                if priority == IDLE_PRIORITY_CLASS {
                    NORMAL_PRIORITY_CLASS
                } else {
                    priority
                },
            ));
            v.ControlMask = (v.ControlMask & !SPEED) | (prev.ControlMask & SPEED);
            v.StateMask = (v.StateMask & !SPEED) | (prev.StateMask & SPEED);
            p
        };
        if SetPriorityClass(h, new_priority) == 0 {
            return Err(std::io::Error::last_os_error().to_string());
        }
        if !write_power(h, v)
            || power(h).is_none_or(|x| eco_on(x) != enable)
            || GetPriorityClass(h) != new_priority
        {
            let rolled = write_power(h, old);
            let restored = SetPriorityClass(h, priority) != 0;
            return Err(if rolled && restored {
                "Windows did not apply Efficiency mode."
            } else {
                "Could not fully restore the original process policy."
            }
            .into());
        }
        Ok((old, priority))
    }
}
pub fn efficiency(owner: HWND) {
    unsafe {
        let Some((name, pid, start, enable, saved)) = state(|s| {
            let m = &s.manager;
            let (name, pid, start) = m.choice()?;
            let r = m.rows.iter().find(|r| r.pid == pid && r.group != 2)?;
            Some((
                name,
                pid,
                start,
                !r.eco?,
                m.policies.get(&(pid, start)).copied(),
            ))
        }) else {
            return;
        };
        let title = wide("Efficiency mode");
        let q = format!(
            "Turn {} Efficiency mode for {name} (PID {pid})?\n\nThis changes CPU priority and EcoQoS. The app may respond more slowly.",
            if enable { "on" } else { "off" }
        );
        if MessageBoxW(
            owner,
            wide(&q).as_ptr(),
            title.as_ptr(),
            MB_YESNO | MB_DEFBUTTON2 | MB_ICONQUESTION,
        ) != IDYES
        {
            return;
        }
        let h = OpenProcess(
            PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SET_INFORMATION,
            0,
            pid,
        );
        let mut critical = 1;
        let result = if h.is_null() {
            Err(std::io::Error::last_os_error().to_string())
        } else if times(h).is_none_or(|x| x.0 != start)
            || IsProcessCritical(h, &mut critical) == 0
            || critical != 0
            || power(h).is_none_or(|v| eco_on(v) == enable)
        {
            Err("The process changed or is protected.".to_string())
        } else {
            set_eco(h, enable, saved)
        };
        if !h.is_null() {
            CloseHandle(h);
        }
        match result {
            Ok(old) => state(|s| {
                if enable {
                    s.manager.policies.insert((pid, start), old);
                } else {
                    s.manager.policies.remove(&(pid, start));
                }
                s.manager.update();
            }),
            Err(e) => {
                MessageBoxW(owner, wide(&e).as_ptr(), title.as_ptr(), MB_ICONWARNING);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn usage() {
        assert_eq!(share(20, 80), Some(25.));
        assert_eq!(share(20, 0), None);
    }
    #[test]
    fn snapshot() {
        let mut m = Manager::default();
        m.update();
        assert!(
            m.rows
                .iter()
                .any(|r| r.pid == std::process::id() && r.mem.is_some())
        );
        m.query = std::process::id().to_string();
        assert!(m.filtered().any(|r| r.pid == std::process::id()));
    }

    #[test]
    fn eco_roundtrip() {
        let mut child = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "manager::tests::idle_child", "--ignored"])
            .spawn()
            .unwrap();
        let h = unsafe {
            OpenProcess(
                PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SET_INFORMATION,
                0,
                child.id(),
            )
        };
        std::thread::sleep(std::time::Duration::from_millis(150));
        let result = set_eco(h, true, None).and_then(|saved| set_eco(h, false, Some(saved)));
        unsafe {
            CloseHandle(h);
        }
        let _ = child.kill();
        let _ = child.wait();
        result.unwrap();
    }
    #[test]
    #[ignore]
    fn idle_child() {
        std::thread::sleep(std::time::Duration::from_secs(8));
    }
}
