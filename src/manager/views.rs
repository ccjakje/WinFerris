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
            let item = m.picked();
            button(
                "Properties",
                "\u{e90f}",
                106,
                item.filter(|r| Path::new(&r.path).is_absolute())
                    .map(|r| TaskProps(r.path.clone())),
            );
            button(
                "Disable",
                "\u{e711}",
                88,
                item.filter(|r| r.columns[2] == "Enabled")
                    .map(|_| Startup(false)),
            );
            button(
                "Enable",
                "\u{e73e}",
                84,
                item.filter(|r| r.columns[2] == "Disabled")
                    .map(|_| Startup(true)),
            );
        }
        4 => button(
            "Manage user accounts",
            "\u{e716}",
            176,
            Some(Run("ms-settings:otherusers".into())),
        ),
        5 => button("End task", "\u{e711}", 94, m.choice().map(|_| CloseApp)),
        6 => {
            button(
                "Open Services",
                "\u{e8a7}",
                132,
                Some(Run(format!(r"{}\services.msc", known(&FOLDERID_System)))),
            );
            for op in inventory::service::OPS.into_iter().rev() {
                button(
                    op.label(),
                    op.glyph(),
                    if op == inventory::service::Operation::Restart {
                        86
                    } else {
                        68
                    },
                    m.picked()
                        .filter(|r| op.allowed(r))
                        .map(|r| Service(r.columns[0].clone(), op)),
                );
            }
        }
        _ => {}
    }
    button("Run new task", "\u{e710}", 120, Some(RunTask));
}
fn performance(c: &mut Canvas, m: &super::Manager, left: i32) {
    let net = if m.hw.net.kind.is_empty() {
        "Network"
    } else {
        m.hw.net.kind
    };
    let names = ["CPU", "Memory", "Disk", net, "GPU"];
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
    let mut values = [
        percent(m.cpu),
        mem,
        percent(m.frame.disk),
        rate(m.frame.mbps, "Mbps"),
        percent(m.frame.gpu),
    ];
    if let (Some(tx), Some(rx)) = (m.frame.sent, m.frame.received) {
        values[3] = if tx.max(rx) < 1. {
            format!("S: {:.0} R: {:.0} Kbps", tx * 1000., rx * 1000.)
        } else {
            format!("S: {tx:.1} R: {rx:.1} Mbps")
        };
    }
    if let Some(temp) = m.hw.temp {
        values[4] = format!("{} ({temp:.0} °C)", values[4]);
    }
    let speed = m
        .frame
        .speed
        .map(|v| format!("{v:.2} GHz"))
        .unwrap_or_else(|| "—".into());
    let disk = m.frame.disk_name.split_once(' ').map_or_else(
        || format!("Disk {}", m.frame.disk_name),
        |(n, drives)| format!("Disk {n} ({drives})"),
    );
    let gpu = inventory::gpu();
    let sw = if c.w - left > 670 { 210 } else { 163 };
    let x = left + sw + 26;
    let w = c.w - x - 24;
    let label = match id {
        0 => inventory::cpu(),
        1 => format!(
            "{:.1} GB",
            m.hw.ram
                .as_ref()
                .filter(|r| r.installed > 0)
                .map_or(m.ram_bytes.1, |r| r.installed * 1024) as f64
                / 1073741824.
        ),
        2 => m.hw.disk.model.clone(),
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
        let title = match i {
            2 => disk.as_str(),
            4 => "GPU 0",
            _ => *name,
        };
        c.text(R(left + 85, y + 4, sw - 88, 21), title, 15, WHITE, false);
        let sub = match i {
            0 => format!("{}  {speed}", values[0]),
            2 if !m.hw.disk.kind.is_empty() => m.hw.disk.kind.into(),
            2 => rate(m.frame.disk_mb, "MB/s"),
            3 if !m.hw.net.name.is_empty() => m.hw.net.name.clone(),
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
    c.text(
        R(x, 98, w, 38),
        if id == 2 { &disk } else { names[id] },
        28,
        WHITE,
        false,
    );
    c.right(R(x + 150, 104, w - 150, 33), &label, 16, WHITE);
    let mut info = PERFORMANCE_INFORMATION::default();
    unsafe {
        GetPerformanceInfo(&mut info, size_of::<PERFORMANCE_INFORMATION>() as u32);
    }
    let gb = |v: f64| format!("{v:.1} GB");
    let bytes = |v: u64| gb(v as f64 / 1073741824.);
    let pages = |p: usize| p as f64 * info.PageSize as f64 / 1073741824.;
    let limits = m.hw.gpu_limits.unwrap_or_default();
    let graph = |c: &Canvas, r: R, data: &[Option<f64>], color| {
        let grid = (r.2 / 48).max(4);
        for j in 0..=10 {
            c.fill(R(r.0, r.1 + j * r.3 / 10, r.2, 1), RULE, 0);
        }
        for j in 0..=grid {
            c.fill(R(r.0 + j * r.2 / grid, r.1, 1, r.3), RULE, 0);
        }
        if data.iter().any(Option::is_some) {
            c.chart(r, data, color);
        }
    };
    let scaled = |i: usize, limit: f64| {
        m.history
            .iter()
            .map(|r| r[i].map(|v| 100. * v / limit.max(0.001)))
            .collect::<Vec<_>>()
    };
    let bottom = if id == 4 {
        let mut keys = m
            .engine_history
            .iter()
            .flat_map(|h| h.keys().cloned())
            .collect::<Vec<_>>();
        keys.sort();
        keys.dedup();
        keys.sort_by_key(|k| match k.as_str() {
            "3D" => 0,
            "Copy" => 1,
            "Copy 1" => 2,
            _ if k.starts_with("Compute") => 3,
            _ => 4,
        });
        let height = (c.h - 304).max(120);
        let half = (w - 14) / 2;
        let row = height / 3;
        for i in 0..4 {
            let xx = x + (i % 2) * (half + 14);
            let yy = 140 + (i / 2) * row;
            if let Some(key) = m.engine_slots[i as usize]
                .as_ref()
                .filter(|v| keys.contains(v))
                .or_else(|| keys.get(i as usize))
            {
                c.hit(R(xx, yy, half, 21), EngineMenu(i as usize));
                c.text(R(xx, yy, 16, 20), "\u{e70d}", 10, DIM, true);
                let data = m
                    .engine_history
                    .iter()
                    .map(|v| v.get(key).copied())
                    .collect::<Vec<_>>();
                c.text(R(xx + 18, yy, half - 68, 20), key, 12, WHITE, false);
                c.right(
                    R(xx + half - 50, yy, 50, 20),
                    &percent(m.frame.gpu_load.get(key).copied()),
                    12,
                    WHITE,
                );
                graph(c, R(xx, yy + 22, half, row - 30), &data, colors[4]);
            }
        }
        for (i, (label, limit)) in [
            ("Dedicated GPU memory usage", limits.0),
            ("Shared GPU memory usage", limits.1),
        ]
        .iter()
        .enumerate()
        {
            let yy = 140 + row * 2 + i as i32 * row / 2;
            c.text(R(x, yy, w - 85, 20), label, 12, WHITE, false);
            if *limit > 0. {
                c.right(R(x + w - 85, yy, 85, 20), &gb(*limit), 12, WHITE);
            }
            graph(
                c,
                R(x, yy + 21, w, (row / 2 - 28).max(8)),
                &scaled(10 + i, *limit),
                colors[4],
            );
        }
        140 + height
    } else {
        let top = match id {
            1 => bytes(m.ram_bytes.1),
            3 if scale < 1. => format!("{:.1} Kbps", scale * 1000.),
            3 => format!("{scale:.0} Mbps"),
            _ => "100%".into(),
        };
        c.text(
            R(x, 136, w - 110, 20),
            ["% Utilization", "Memory usage", "Active time", "Throughput"][id],
            12,
            WHITE,
            false,
        );
        c.right(R(x + w - 100, 136, 100, 20), &top, 12, WHITE);
        let h = (c.h - [365, 420, 426, 301][id]).max(65);
        let r = R(x, 157, w, h);
        let mut y = 157 + h;
        if id == 3 {
            graph(c, r, &scaled(9, scale), colors[id]);
            c.series(r, &scaled(8, scale), 0xffc7ea, false);
        } else {
            graph(c, r, &series(id), colors[id]);
        }
        c.text(R(x, y, 130, 20), "60 seconds", 12, DIM, false);
        c.right(R(x + w - 30, y, 30, 20), "0", 12, DIM);
        if id == 1 {
            c.text(R(x, y + 21, w, 18), "Memory composition", 12, WHITE, false);
            let used = (w as f64 * m.ram_bytes.0 as f64 / m.ram_bytes.1.max(1) as f64) as i32;
            c.fill(R(x, y + 41, w, 46), colors[1], 0);
            c.fill(R(x + 1, y + 42, w - 2, 44), 0x212126, 0);
            c.fill(R(x + 1, y + 42, used, 44), 0x445179, 0);
            c.fill(R(x + used, y + 41, 1, 46), colors[1], 0);
            y += 87;
        } else if id == 2 {
            let peak = m
                .history
                .iter()
                .flat_map(|r| [r[6], r[7]])
                .flatten()
                .fold(0.1, f64::max);
            let limit = 2f64.powf(peak.log2().ceil());
            c.text(
                R(x, y + 21, w - 90, 18),
                "Disk transfer rate",
                12,
                WHITE,
                false,
            );
            c.right(
                R(x + w - 90, y + 21, 90, 18),
                &rate(Some(limit), "MB/s"),
                12,
                WHITE,
            );
            let plot = R(x, y + 41, w, 62);
            graph(c, plot, &scaled(6, limit), colors[id]);
            c.series(plot, &scaled(7, limit), 0xa4eee8, false);
            y += 103;
        }
        y
    };
    let y = bottom + if id == 4 { 16 } else { 24 };
    let detail = |dx: i32, i: i32, key: &str, value: &str| {
        c.text(R(x + dx, y + i * 18, 115, 18), key, 12, DIM, false);
        c.text(
            R(x + dx + 116, y + i * 18, w - dx - 116, 18),
            if value.is_empty() { "—" } else { value },
            12,
            WHITE,
            false,
        );
    };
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
                (
                    "Virtualization",
                    if unsafe { IsProcessorFeaturePresent(PF_VIRT_FIRMWARE_ENABLED) } != 0 {
                        "Enabled"
                    } else {
                        "Disabled"
                    }
                    .into(),
                ),
                (
                    "SLAT",
                    if unsafe { IsProcessorFeaturePresent(PF_SECOND_LEVEL_ADDRESS_TRANSLATION) }
                        != 0
                    {
                        "Yes"
                    } else {
                        "No"
                    }
                    .into(),
                ),
                ("L1 cache", format!("{} KB", cache[0] / 1024)),
                ("L2 cache", format!("{} KB", cache[1] / 1024)),
                ("L3 cache", format!("{} MB", cache[2] / 1048576)),
            ]
            .iter()
            .enumerate()
            {
                detail(227, i as i32, k, v)
            }
        }
        1 => {
            stat(0, 0, 110, "In use", &bytes(m.ram_bytes.0));
            stat(
                118,
                0,
                106,
                "Available",
                &bytes(m.ram_bytes.1.saturating_sub(m.ram_bytes.0)),
            );
            stat(
                0,
                48,
                116,
                "Committed",
                &format!(
                    "{:.1}/{:.1}",
                    pages(info.CommitTotal),
                    pages(info.CommitLimit)
                ),
            );
            stat(118, 48, 106, "System cache", &gb(pages(info.SystemCache)));
            stat(
                0,
                96,
                116,
                "Paged pool",
                &format!("{:.0} MB", pages(info.KernelPaged) * 1024.),
            );
            stat(
                118,
                96,
                110,
                "Non-paged pool",
                &format!("{:.0} MB", pages(info.KernelNonpaged) * 1024.),
            );
            if let Some(ram) = &m.hw.ram {
                if ram.mhz > 0 {
                    detail(231, 0, "Speed", &format!("{} MT/s", ram.mhz));
                }
                if ram.slots > 0 {
                    detail(
                        231,
                        1,
                        "Slots used",
                        &format!("{} of {}", ram.used, ram.slots),
                    );
                    detail(231, 2, "Form factor", ram.form);
                }
                if ram.installed > 0 {
                    detail(
                        231,
                        3,
                        "Hardware reserved",
                        &format!(
                            "{:.1} MB",
                            (ram.installed * 1024).saturating_sub(m.ram_bytes.1) as f64 / 1048576.
                        ),
                    );
                }
            }
        }
        2 => {
            stat(0, 0, 90, "Active time", &values[2]);
            stat(95, 0, 138, "Response time", &rate(m.frame.latency, "ms"));
            stat(0, 50, 110, "Read speed", &rate(m.frame.read_mb, "MB/s"));
            stat(115, 50, 110, "Write speed", &rate(m.frame.write_mb, "MB/s"));
            if m.hw.disk.size > 0 {
                detail(230, 0, "Capacity", &bytes(m.hw.disk.size));
            }
            detail(230, 1, "Type", m.hw.disk.kind);
            detail(230, 2, "Total transfer", &rate(m.frame.disk_mb, "MB/s"));
        }
        3 => {
            let transfer = |v: Option<f64>| {
                if v.is_some_and(|v| v < 1.) {
                    rate(v.map(|v| v * 1000.), "Kbps")
                } else {
                    rate(v, "Mbps")
                }
            };
            stat(0, 0, 130, "Send", &transfer(m.frame.sent));
            stat(0, 50, 130, "Receive", &transfer(m.frame.received));
            detail(137, 0, "Adapter name", &m.hw.net.name);
            detail(137, 1, "Connection type", m.hw.net.kind);
            detail(137, 2, "IPv4 address", &m.hw.net.v4);
            detail(137, 3, "IPv6 address", &m.hw.net.v6);
        }
        _ => {
            let usage = |value: Option<f64>, limit: f64| match value {
                Some(v) if limit > 0. => format!("{v:.1}/{limit:.1} GB"),
                Some(v) => gb(v),
                None => "—".into(),
            };
            stat(0, 0, 143, "Utilization", &percent(m.frame.gpu));
            if let Some(t) = m.hw.temp {
                stat(155, 96, 165, "GPU temperature", &format!("{t:.0} °C"));
            }
            for (i, (key, val)) in [
                ("Driver version", &m.hw.driver.0),
                ("Driver date", &m.hw.driver.1),
            ]
            .iter()
            .enumerate()
            {
                let yy = y + i as i32 * 41;
                c.text(R(x + 315, yy, w - 315, 18), key, 12, DIM, false);
                c.text(R(x + 315, yy + 17, w - 315, 20), val, 13, WHITE, false);
            }
            stat(
                0,
                48,
                150,
                "GPU memory",
                &usage(
                    m.frame.dedicated.zip(m.frame.shared).map(|(a, b)| a + b),
                    limits.0 + limits.1,
                ),
            );
            stat(
                155,
                0,
                170,
                "Dedicated GPU memory",
                &usage(m.frame.dedicated, limits.0),
            );
            stat(
                155,
                48,
                170,
                "Shared GPU memory",
                &usage(m.frame.shared, limits.1),
            );
            stat(
                315,
                86,
                130,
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
        let widths = [215, 150, 106, 110, 122];
        heading(
            c,
            l,
            135,
            &widths,
            &["Name", "Publisher", "Status", "Startup impact", "Source"],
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
        c.text(
            R(l, y, c.w - l, 32),
            if startup && m.pending_startup.is_some() {
                "Loading startup apps…"
            } else {
                "No data available"
            },
            12,
            MUTED,
            true,
        )
    }
    for (i, r) in rows.into_iter().skip(first).take(limit).enumerate() {
        let yy = y + i as i32 * step;
        let rect = R(l + 1, yy, c.w - l - 12, step);
        if m.pick == r.key() {
            c.fill(rect, 0x363639, 1)
        }
        c.hit(rect, Pick(r.key()));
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
        &format!("Resource usage since {} in WinFerris", m.started),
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
            c.hit(R(l, y, c.w - l - 12, 28), TaskPath(r.path.clone()));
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
                c.hit(R(l, y, 627, 28), SelectProcess(r.pid, r.start));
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
