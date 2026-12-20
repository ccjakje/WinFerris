use super::*;
use Action::*;
pub(super) fn matches(item: &inventory::Item, q: &str) -> bool {
    q.is_empty()
        || item
            .columns
            .iter()
            .any(|x| x.to_lowercase().contains(&q.to_lowercase()))
}
fn toolbar(c: &mut Canvas, m: &super::Manager) {
    let mut x = c.w - 46;
    c.hit(R(x, 47, 40, 36), Section(7));
    c.glyph(R(x, 47, 40, 36), "\u{e712}");
    let mut button = |name: &str, g: &str, n: i32, a: Option<Action>| {
        x -= n;
        let r = R(x, 48, n, 34);
        let col = if a.is_some() { WHITE } else { MUTED };
        if let Some(a) = a {
            c.hit(r, a)
        }
        c.text(R(x, 48, 30, 34), g, 14, col, true);
        c.text(R(x + 30, 48, n - 32, 34), name, 12, col, false);
    };
    match m.page {
        3 => {
            button(
                "Startup settings",
                "\u{e713}",
                131,
                Some(Run("ms-settings:startupapps".into())),
            );
        }
        4 => button(
            "Manage user accounts",
            "\u{e716}",
            176,
            Some(Run("ms-settings:otherusers".into())),
        ),
        5 => button("End task", "\u{e711}", 94, m.choice().map(|_| CloseApp)),
        6 => button(
            "Open Services",
            "\u{e8a7}",
            132,
            Some(Run(format!(r"{}\services.msc", known(&FOLDERID_System)))),
        ),
        _ => {}
    }
    button("Run new task", "\u{e710}", 120, Some(RunTask));
}
fn performance(c: &mut Canvas, m: &super::Manager, left: i32) {
    let names = ["CPU", "Memory", "Disk", "Network", "GPU"];
    let colors = [0x37bbda, 0x939af2, 0x69d1b3, 0xf497cd, 0xb79be6];
    let id = m.resource;
    let peak = m
        .history
        .iter()
        .filter_map(|row| row[5])
        .fold(0.01, f64::max);
    let scale = 2f64.powf(peak.log2().ceil());
    let series = |i: usize| {
        m.history
            .iter()
            .map(|row| {
                if i == 3 {
                    row[5].map(|v| 100. * v / scale)
                } else {
                    row[i]
                }
            })
            .collect::<Vec<_>>()
    };

    let mem = format!(
        "{:.1}/{:.1} GB ({}%)",
        m.ram_bytes.0 as f64 / 1073741824.,
        m.ram_bytes.1 as f64 / 1073741824.,
        m.ram
    );
    let values = [
        percent(m.cpu),
        mem,
        percent(m.frame.disk),
        rate(m.frame.mbps, "Mbps"),
        percent(m.frame.gpu),
    ];
    let speed = m
        .frame
        .speed
        .map(|v| format!("{v:.2} GHz"))
        .unwrap_or_else(|| "—".into());
    let disk = format!("Disk {}", m.frame.disk_name);
    let gpu = inventory::gpu();
    let sw = if c.w - left > 820 { 210 } else { 163 };
    let x = left + sw + 26;
    let w = c.w - x - 24;
    let label = match id {
        0 => inventory::cpu(),
        1 => format!("{:.1} GB", m.ram_bytes.1 as f64 / 1073741824.),
        2 => disk.clone(),
        3 => m.frame.adapter.clone(),
        _ => inventory::gpu(),
    };
    for (i, name) in names.iter().enumerate() {
        let y = 96 + i as i32 * 66;
        let r = R(left + 5, y, sw - 6, 60);
        if i == id {
            c.fill(r, 0x2a2a2c, 1)
        }
        c.hit(r, Resource(i));
        let mini = R(left + 15, y + 10, 60, 39);
        c.fill(mini, 0x252527, 0);
        let data = series(i);
        c.chart(mini, &data, colors[i]);
        let title = if i == 2 { disk.as_str() } else { *name };
        c.text(R(left + 85, y + 4, sw - 88, 21), title, 15, WHITE, false);
        let sub = match i {
            0 => format!("{}  {speed}", values[0]),
            2 => rate(m.frame.disk_mb, "MB/s"),
            3 => m.frame.adapter.clone(),
            4 => gpu.clone(),
            _ => values[i].clone(),
        };
        c.text(R(left + 85, y + 23, sw - 88, 17), &sub, 12, WHITE, false);
        if i >= 2 {
            c.text(
                R(left + 85, y + 39, sw - 88, 17),
                &values[i],
                12,
                WHITE,
                false,
            );
        }
    }
    c.text(R(x, 98, w, 38), names[id], 28, WHITE, false);
    c.right(R(x + 150, 104, w - 150, 33), &label, 16, WHITE);
    c.text(
        R(x, 136, w - 70, 20),
        [
            "% Utilization",
            "Memory usage",
            "Active time",
            "Throughput",
            "Utilization",
        ][id],
        12,
        WHITE,
        false,
    );
    let top = if id == 3 {
        if scale < 1. {
            format!("{:.1} Kbps", scale * 1000.)
        } else {
            format!("{scale:.0} Mbps")
        }
    } else {
        "100%".into()
    };
    c.right(R(x + w - 125, 136, 125, 20), &top, 12, WHITE);
    let h = (c.h - 365).max(85);
    let y = 157;
    let grid = (w / 64).max(3);
    for j in 0..=10 {
        c.fill(R(x, y + j * h / 10, w, 1), RULE, 0)
    }
    for j in 0..=grid {
        c.fill(R(x + j * w / grid, y, 1, h), RULE, 0)
    }
    c.chart(R(x, y, w, h), &series(id), colors[id]);
    let bottom = y + h;
    c.text(R(x, bottom, 130, 20), "60 seconds", 12, DIM, false);
    c.right(R(x + w - 30, bottom, 30, 20), "0", 12, DIM);
    let mut info = PERFORMANCE_INFORMATION::default();
    unsafe {
        GetPerformanceInfo(&mut info, size_of::<PERFORMANCE_INFORMATION>() as u32);
    }
    let y = bottom + 24;
    let stat = |dx, dy, n, title: &str, v: &str| {
        c.text(R(x + dx, y + dy, n, 17), title, 12, DIM, false);
        c.text(R(x + dx, y + dy + 16, n, 27), v, 20, WHITE, false)
    };
    match id {
        0 => {
            stat(0, 0, 85, "Utilization", &values[id]);
            stat(87, 0, 133, "Speed", &speed);
            stat(0, 50, 73, "Processes", &info.ProcessCount.to_string());
            stat(74, 50, 70, "Threads", &info.ThreadCount.to_string());
            stat(146, 50, 84, "Handles", &info.HandleCount.to_string());
            let secs = unsafe { GetTickCount64() } / 1000;
            stat(
                0,
                100,
                202,
                "Up time",
                &format!(
                    "{}:{:02}:{:02}:{:02}",
                    secs / 86400,
                    secs / 3600 % 24,
                    secs / 60 % 60,
                    secs % 60
                ),
            );
            let (packages, cores, cache) = inventory::topology();
            let ghz = inventory::mhz()
                .map(|n| format!("{:.2} GHz", n as f64 / 1000.))
                .unwrap_or_default();
            for (i, (k, v)) in [
                ("Base speed", ghz),
                ("Sockets", packages.to_string()),
                ("Cores", cores.to_string()),
                (
                    "Logical processors",
                    unsafe { GetActiveProcessorCount(0xffff) }.to_string(),
                ),
                ("L1 cache", format!("{} KB", cache[0] / 1024)),
                ("L2 cache", format!("{} KB", cache[1] / 1024)),
                ("L3 cache", format!("{} MB", cache[2] / 1048576)),
            ]
            .iter()
            .enumerate()
            {
                let yy = y + i as i32 * 18;
                c.text(R(x + 235, yy, 130, 18), k, 12, DIM, false);
                c.text(R(x + 370, yy, 100, 18), v, 12, WHITE, false)
            }
        }
        1 => {
            stat(0, 0, 310, "In use", &values[id]);
            stat(
                0,
                52,
                200,
                "Available",
                &format!(
                    "{:.1} GB",
                    m.ram_bytes.1.saturating_sub(m.ram_bytes.0) as f64 / 1073741824.
                ),
            );
        }
        2 => {
            stat(0, 0, 184, "Active time", &values[id]);
            stat(185, 0, 200, "Read + write", &rate(m.frame.disk_mb, "MB/s"));
            stat(0, 50, 180, "Read speed", &rate(m.frame.read_mb, "MB/s"));
            stat(185, 50, 200, "Write speed", &rate(m.frame.write_mb, "MB/s"));
        }
        3 => {
            stat(0, 0, 195, "Send + receive", &values[id]);
            stat(0, 50, 195, "Send", &rate(m.frame.sent, "Mbps"));
            stat(200, 50, 195, "Receive", &rate(m.frame.received, "Mbps"));
            stat(200, 0, 160, "Utilization", &percent(m.frame.network));
        }
        _ => {
            stat(0, 0, 180, "Utilization", &values[id]);
            stat(
                183,
                0,
                170,
                "Active processes",
                &m.frame.engines.len().to_string(),
            );
        }
    }
}
fn heading(c: &Canvas, left: i32, y: i32, widths: &[i32], names: &[&str], height: i32) {
    let mut x = left;
    for (i, (n, name)) in widths.iter().zip(names).enumerate() {
        c.fill(R(x + n - 1, y, 1, height), RULE, 0);
        c.text(
            R(
                x + if i == 0 && height > 24 { 16 } else { 6 },
                y + height - 21,
                n - 10,
                21,
            ),
            name,
            12,
            WHITE,
            false,
        );
        x += n;
    }
    c.fill(R(left, y + height, c.w - left, 1), RULE, 0);
}
fn cells(
    c: &Canvas,
    left: i32,
    y: i32,
    widths: &[i32],
    fields: &[String],
    height: i32,
    indent: i32,
) {
    let mut x = left;
    for (i, (n, text)) in widths.iter().zip(fields).enumerate() {
        let off = if i == 0 { indent } else { 6 };
        c.text(R(x + off, y, n - off - 5, height), text, 12, WHITE, false);
        c.fill(R(x + n - 1, y, 1, height), RULE, 0);
        x += n;
    }
}
fn scroll(c: &Canvas, count: usize, limit: usize, first: usize, y: i32) {
    if count <= limit {
        return;
    }
    let h = c.h - y - 17;
    let n = (h * limit as i32 / count as i32).max(22);
    c.fill(
        R(
            c.w - 8,
            y + (h - n) * first as i32 / (count - limit) as i32,
            2,
            n,
        ),
        MUTED,
        1,
    );
}
fn inventory_page(c: &mut Canvas, m: &super::Manager, l: i32) {
    let startup = m.page == 3;
    let (y, step, widths) = if startup {
        if let Some(ms) = inventory::bios() {
            c.right(
                R(l + 15, 101, c.w - l - 30, 25),
                &format!("Last BIOS time: {:.1} seconds", ms as f64 / 1000.),
                12,
                WHITE,
            )
        }
        let widths = [215, 150, 100, 102];
        heading(
            c,
            l,
            135,
            &widths,
            &["Name", "Publisher", "Status", "Startup impact"],
            32,
        );
        (168, 28, widths.to_vec())
    } else {
        let widths = [181, 50, c.w - l - 450, 100, 101];
        heading(
            c,
            l,
            89,
            &widths,
            &["Name", "PID", "Description", "Status", "Group"],
            20,
        );
        (110, 21, widths.to_vec())
    };
    let rows = m
        .items
        .iter()
        .filter(|r| matches(r, &m.query))
        .collect::<Vec<_>>();
    let limit = ((c.h - y) / step).max(0) as usize;
    let first = m.offset.min(rows.len().saturating_sub(limit));
    scroll(c, rows.len(), limit, first, y);
    if rows.is_empty() {
        c.text(R(l, y, c.w - l, 32), "No data available", 12, MUTED, true)
    }
    for (i, r) in rows.into_iter().skip(first).take(limit).enumerate() {
        let yy = y + i as i32 * step;
        let rect = R(l + 1, yy, c.w - l - 12, step);
        if m.pick == r.columns[0] {
            c.fill(rect, 0x363639, 1)
        }
        c.hit(rect, Pick(r.columns[0].clone()));
        if startup {
            c.icon(l + 37, yy + 6, 16, &r.path)
        } else {
            c.text(R(l + 3, yy, 20, step), "\u{e713}", 14, 0xb8cede, true)
        }
        cells(
            c,
            l,
            yy,
            &widths,
            &r.columns,
            step,
            if startup { 58 } else { 24 },
        );
    }
}
fn details(c: &mut Canvas, m: &super::Manager, l: i32) {
    let widths = [145, 50, 100, 90, 40, 83, 68, (c.w - l - 592).max(96)];
    heading(
        c,
        l,
        89,
        &widths,
        &[
            "Name",
            "PID",
            "Status",
            "User name",
            "CPU",
            "Memory",
            "Arch.",
            "Description",
        ],
        20,
    );
    let mut x = l;
    for (i, n) in widths.iter().enumerate() {
        if let Some(col) = [Some(0), Some(1), None, None, Some(2), Some(3), None, None][i] {
            c.hit(R(x, 89, *n, 20), Sort(col))
        }
        x += n;
    }
    let rows = m.filtered().collect::<Vec<_>>();
    let limit = ((c.h - 110) / 19).max(0) as usize;
    let first = m.offset.min(rows.len().saturating_sub(limit));
    scroll(c, rows.len(), limit, first, 110);
    for (i, r) in rows.into_iter().skip(first).take(limit).enumerate() {
        let y = 110 + i as i32 * 19;
        let rect = R(l, y, c.w - l - 12, 19);
        if m.selected == Some((r.pid, r.start)) {
            c.fill(rect, 0x353538, 0)
        }
        c.hit(rect, SelectProcess(r.pid, r.start));
        c.icon(l + 5, y + 1, 16, &r.path);
        let desc = inventory::version(&r.path).0;
        cells(
            c,
            l,
            y,
            &widths,
            &[
                r.name.clone(),
                r.pid.to_string(),
                if r.eco == Some(true) {
                    "Efficiency"
                } else {
                    "Running"
                }
                .into(),
                r.user.clone(),
                r.cpu.map(|v| format!("{v:02.0}")).unwrap_or_default(),
                r.mem.map(|b| format!("{} K", b / 1024)).unwrap_or_default(),
                r.arch.clone(),
                if desc.is_empty() {
                    r.name.clone()
                } else {
                    desc
                },
            ],
            19,
            24,
        );
    }
}
fn history(c: &mut Canvas, m: &super::Manager, l: i32) {
    c.text(
        R(l + 16, 99, c.w - l - 40, 18),
        &format!("Resource usage since {} in WinRust", m.started),
        12,
        WHITE,
        false,
    );
    c.hit(R(l + 10, 117, 150, 21), ClearHistory);
    c.text(
        R(l + 16, 117, 145, 21),
        "Delete usage history",
        12,
        BLUE,
        false,
    );
    let widths = [200, 107, 107, 108];
    heading(
        c,
        l,
        144,
        &widths,
        &["Name", "CPU time", "Network", "Notifications"],
        32,
    );
    let lines = m.lines();
    let limit = ((c.h - 177) / 28).max(0) as usize;
    let first = m.offset.min(lines.len().saturating_sub(limit));
    scroll(c, lines.len(), limit, first, 177);
    if lines.is_empty() {
        c.text(R(l, 178, c.w - l, 30), "No data available", 12, MUTED, true)
    }
    for (i, line) in lines.into_iter().skip(first).take(limit).enumerate() {
        if let Line::Item(r) = line {
            let y = 177 + i as i32 * 28;
            let t = r.cpu_time / 10_000_000;
            c.icon(l + 17, y + 6, 16, &r.path);
            cells(
                c,
                l,
                y,
                &widths,
                &[
                    r.name.clone(),
                    format!("{}:{:02}:{:02}", t / 3600, t / 60 % 60, t % 60),
                    rate(r.observed_mb, "MB"),
                    "—".into(),
                ],
                28,
                39,
            );
        }
    }
}
fn users(c: &mut Canvas, m: &super::Manager, l: i32) {
    let widths = [215, 120, 73, 73, 73, 73];
    heading(
        c,
        l,
        90,
        &widths,
        &["User", "Status", "CPU", "Memory", "Disk", "Network"],
        48,
    );
    for (i, v) in [m.cpu, Some(m.ram as f64), m.frame.disk, m.frame.network]
        .into_iter()
        .enumerate()
    {
        c.right(
            R(l + 335 + i as i32 * 73, 92, 67, 22),
            &percent(v),
            15,
            WHITE,
        )
    }
    let mut sessions = std::collections::BTreeMap::new();
    for r in m
        .filtered()
        .filter(|r| r.session > 0 && r.session != u32::MAX)
    {
        sessions.entry(r.session).or_insert_with(Vec::new).push(r);
    }
    let mut y = 139;
    for (id, rows) in sessions {
        let label = session_name(id);
        let count = rows.len();
        let open = m.expanded == Some(id);
        let sum =
            |get: fn(&Row) -> Option<f64>| rows.iter().filter_map(|r| get(r)).reduce(|a, b| a + b);
        c.hit(R(l, y, 627, 28), Expand(id));
        c.text(
            R(l + 9, y, 23, 28),
            if open { "\u{e70d}" } else { "\u{e76c}" },
            11,
            DIM,
            true,
        );
        c.text(R(l + 31, y, 22, 28), "\u{e77b}", 13, DIM, true);
        cells(
            c,
            l,
            y,
            &widths,
            &[
                format!("{label} ({count})"),
                String::new(),
                percent(sum(|r| r.cpu)),
                rate(sum(|r| r.mem.map(|b| b as f64 / 1048576.)), "MB"),
                rate(sum(|r| r.disk), "MB/s"),
                rate(sum(|r| r.network), "Mbps"),
            ],
            28,
            57,
        );
        y += 28;
        if open {
            for r in rows.into_iter().skip(m.offset) {
                if y + 28 > c.h {
                    break;
                }
                c.icon(l + 51, y + 6, 16, &r.path);
                cells(
                    c,
                    l,
                    y,
                    &widths,
                    &[
                        r.name.clone(),
                        String::new(),
                        percent(r.cpu),
                        rate(r.mem.map(|b| b as f64 / 1048576.), "MB"),
                        rate(r.disk, "MB/s"),
                        rate(r.network, "Mbps"),
                    ],
                    28,
                    73,
                );
                y += 28;
            }
        }
    }
}
pub(super) fn render(c: &mut Canvas, m: &super::Manager, l: i32) {
    toolbar(c, m);
    match m.page {
        1 => performance(c, m, l),
        2 => history(c, m, l),
        3 | 6 => inventory_page(c, m, l),
        4 => users(c, m, l),
        5 => details(c, m, l),
        _ => {}
    }
}
