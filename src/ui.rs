use super::*;
use Action::*;
pub fn render(c: &mut Canvas, k: usize, s: &State) {
    let (w, h) = (c.w, c.h);
    let status = [
        "\u{e70e}",
        if s.connected { "\u{e839}" } else { "\u{f384}" },
        if s.muted { "\u{e74f}" } else { "\u{e767}" },
    ];
    match k {
        PROPERTIES => s.details.draw(c),
        NOTICE => tray::render_notice(c),
        SURFACE => {
            let (pitch, rows, capacity) = desktop_grid(s, w, h);
            let n = if s.large_desktop { 48 } else { 32 };
            for (i, (title, path, _)) in s
                .desktop
                .iter()
                .skip(s.desk_offset)
                .take(capacity)
                .enumerate()
            {
                let x = 8 + i as i32 / rows * 96;
                let y = 8 + i as i32 % rows * pitch;
                let r = R(x, y, 92, pitch - 4);
                if s.desk_selection == *path {
                    c.fill(r, 0x354151, 6);
                }
                c.hit(r, Open(path.clone()));
                c.icon(x + 46 - n / 2, y + 5, n, path);
                c.text(
                    R(x + 3, y + n + 9, 86, 20),
                    title.strip_suffix(".lnk").unwrap_or(title),
                    12,
                    WHITE,
                    true,
                );
            }
        }
        MENU if !s.manager.commands.is_empty() => s.manager.draw_context(c),
        MENU if s.desk_menu => {
            for (y, g, t, a) in [
                (
                    6,
                    "\u{e8a9}",
                    if s.large_desktop {
                        "View · Small icons"
                    } else {
                        "View · Large icons"
                    },
                    DeskView,
                ),
                (
                    39,
                    "\u{e8cb}",
                    if s.reverse_desktop {
                        "Sort by name · A–Z"
                    } else {
                        "Sort by name · Z–A"
                    },
                    DeskSort,
                ),
                (72, "\u{e72c}", "Refresh", DeskRefresh),
                (
                    114,
                    "\u{e7f4}",
                    "Display settings",
                    Run("ms-settings:display".into()),
                ),
                (147, "\u{e790}", "Personalize WinRust", Settings),
                (189, "\u{e8de}", "Show more options", More),
            ] {
                c.hit(R(5, y, w - 10, 32), a);
                c.glyph(R(10, y, 32, 32), g);
                c.label(R(48, y, w - 58, 32), t);
            }
            for y in [109, 184] {
                c.fill(R(10, y, w - 20, 1), LINE, 0);
            }
        }
        FILES => files(c, s),
        MANAGER => manager::render(c, &s.manager),
        DOCK => {
            for j in 0..3 {
                let x = s.bar.origin(w) + 10 + j * 46;
                let r = R(x, 2, 42, h - 5);
                c.hit(r, if j == 2 { Tasks } else { Show(START) });
                if j == 0 {
                    for dx in [0, 11] {
                        for dy in [0, 11] {
                            c.fill(R(x + 11 + dx, h / 2 - 10 + dy, 9, 9), BLUE, 1)
                        }
                    }
                } else {
                    c.text(
                        r,
                        if j == 1 { "\u{e721}" } else { "\u{e7c4}" },
                        20,
                        WHITE,
                        true,
                    )
                }
            }
            dock::render(c, s);
            if !s.bar.floating {
                let (t, d) = clock();
                tray::paint(c, &s.tray_icons, w - 200);
                c.hit(R(w - 200, 2, 31, h - 4), Overflow);
                c.hit(R(w - 169, 2, 66, h - 4), Show(CONTROL));
                c.hit(R(w - 103, 2, 90, h - 4), History);
                for (i, g) in status.iter().enumerate() {
                    c.glyph(R(w - 200 + i as i32 * 31, 0, 31, h), g);
                }
                c.right(R(w - 103, h / 2 - 17, 81, 17), &t, 12, WHITE);
                c.right(R(w - 103, h / 2, 81, 17), &d, 12, WHITE);
                c.hit(R(w - 12, 0, 12, h), Desktop);
                c.fill(R(w - 11, 7, 1, h - 14), LINE, 0);
            }
        }
        TRAY => {
            let (t, d) = clock();
            let shift = s.bar.tray_width;
            tray::paint(c, &s.tray_icons, shift + 4);
            c.hit(R(5 + shift, 2, 44, h - 4), Overflow);
            c.hit(R(49 + shift, 2, 70, h - 4), Show(CONTROL));
            c.hit(R(119 + shift, 2, w - 124 - shift, h - 4), History);
            for (i, g) in status.iter().enumerate() {
                c.glyph(R(shift + 15 + i as i32 * 34, 0, 34, h), g)
            }
            c.text(R(119 + shift, h / 2 - 17, 90, 17), &t, 13, WHITE, true);
            c.text(R(119 + shift, h / 2, 90, 17), &d, 12, WHITE, true);
        }
        START => {
            c.fill(R(26, 22, w - 52, 42), 0x212b39, 21);
            c.glyph(R(30, 22, 42, 42), "\u{e721}");
            c.label(
                R(76, 22, w - 110, 42),
                if s.search.is_empty() {
                    if s.run_mode {
                        "Run a program or enter a path"
                    } else {
                        "Search apps"
                    }
                } else {
                    &s.search
                },
            );
            if s.run_mode {
                c.text(R(40, 85, w - 80, 36), "Run new task", 17, WHITE, false);
                c.label(
                    R(40, 125, w - 80, 34),
                    "Enter a program, document or folder and press Enter.",
                );
                c.label(R(40, 165, w - 80, 34), "Press Esc to cancel.");
                return;
            }
            let all = s.all || !s.search.is_empty();
            c.text(
                R(38, 80, 150, 36),
                if all { "All apps" } else { "Pinned" },
                16,
                WHITE,
                false,
            );
            c.hit(R(w - 135, 80, 100, 35), All);
            c.text(
                R(w - 135, 80, 100, 35),
                if all { "‹  Back" } else { "All apps  ›" },
                14,
                WHITE,
                true,
            );
            if all {
                for (j, (name, path)) in s
                    .matches()
                    .skip(s.scroll_start)
                    .take(((h - 202) / 40) as usize)
                    .enumerate()
                {
                    let y = 120 + j as i32 * 40;
                    let pin = Pin::new(name.clone(), path.clone());
                    c.hit(R(26, y, w - 52, 40), pin.action());
                    c.icon(43, y + 7, 26, &pin.icon);
                    c.label(R(82, y, w - 130, 40), name)
                }
            } else {
                let rows = pin_rows(h);
                let width = (w - 50) / 5;
                for (i, pin) in s
                    .pins
                    .iter()
                    .skip(s.scroll_start * 5)
                    .take(rows * 5)
                    .enumerate()
                {
                    let x = 25 + (i as i32 % 5) * width;
                    let y = 120 + i as i32 / 5 * 85;
                    c.hit(R(x + 2, y, width - 4, 78), pin.action());
                    c.icon(x + width / 2 - 16, y + 10, 32, &pin.icon);
                    c.text(R(x + 3, y + 47, width - 6, 21), &pin.name, 13, WHITE, true);
                }
                if s.pins.is_empty() {
                    let text = if s.loading {
                        "Reading Windows pins…"
                    } else if s.pin_error {
                        "Windows pins unavailable. Browse All apps."
                    } else {
                        "No pinned apps in Windows Start."
                    };
                    c.text(R(28, 125, w - 56, 60), text, 13, DIM, true);
                }
                if s.pins.len() > rows * 5 {
                    c.fill(R(w - 14, 126, 3, rows as i32 * 85 - 12), LINE, 2);
                    let n = (rows * 85 - 12) as i32;
                    let total = s.pins.len().div_ceil(5) as i32;
                    c.fill(
                        R(
                            w - 14,
                            126 + n * s.scroll_start as i32 / total,
                            3,
                            n * rows as i32 / total,
                        ),
                        DIM,
                        2,
                    );
                }
                let y = 122 + rows as i32 * 85;
                c.fill(R(35, y, w - 70, 1), LINE, 0);
                c.text(
                    R(40, y + 6, 140, 30),
                    if s.recent.is_empty() {
                        "Quick access"
                    } else {
                        "Recent"
                    },
                    16,
                    WHITE,
                    false,
                );
                for (j, path) in (if s.recent.is_empty() {
                    &s.folders[..2]
                } else {
                    &s.recent[..]
                })
                .iter()
                .take(2)
                .enumerate()
                {
                    let y = y + 36 + j as i32 * 35;
                    if y + 34 > h - 60 {
                        break;
                    }
                    c.hit(R(30, y, w - 60, 34), Open(path.clone()));
                    c.icon(42, y + 6, 22, path);
                    c.label(
                        R(83, y, w - 135, 34),
                        Path::new(path)
                            .file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or(path),
                    )
                }
            }
            c.fill(R(0, h - 62, w, 1), LINE, 0);
            c.glyph(R(30, h - 60, 45, 58), "\u{e77b}");
            c.label(
                R(78, h - 60, 250, 58),
                &std::env::var("USERNAME").unwrap_or_default(),
            );
            c.hit(R(w - 80, h - 54, 50, 45), Quit);
            c.glyph(R(w - 80, h - 54, 50, 45), "\u{e7e8}");
        }
        CONTROL => {
            c.text(R(20, 12, 240, 40), "Quick settings", 16, WHITE, false);
            c.hit(R(w - 55, 12, 40, 40), Run("ms-settings:".into()));
            c.glyph(R(w - 55, 12, 40, 40), "\u{e713}");
            for (j, (g, name, uri)) in [
                ("\u{e701}", "Wi-Fi", "network-wifi"),
                ("\u{e702}", "Bluetooth", "bluetooth"),
                ("\u{e706}", "Night light", "nightlight"),
                ("\u{e708}", "Do not disturb", "notifications"),
                ("\u{e709}", "Airplane mode", "network-airplanemode"),
                ("\u{e72d}", "Cast", "display"),
            ]
            .iter()
            .enumerate()
            {
                let x = 18 + 200 * (j as i32 % 2);
                let y = 66 + 61 * (j as i32 / 2);
                let r = R(x, y, 186, 50);
                c.fill(r, 0x303b49, 13);
                c.hit(r, Run(format!("ms-settings:{uri}")));
                c.text(R(x, y, 46, 50), g, 17, WHITE, true);
                c.text(R(x + 47, y, 110, 50), name, 14, WHITE, false);
                c.glyph(R(x + 155, y, 26, 50), "\u{e76c}");
            }
            c.hit(R(15, 257, w - 30, 44), Run("ms-settings:display".into()));
            c.glyph(R(15, 257, 42, 44), "\u{e706}");
            c.label(R(64, 257, 270, 44), "Brightness and display");
            c.glyph(R(w - 55, 257, 40, 44), "\u{e76c}");
            c.hit(R(12, 310, 45, 44), Media(0xad));
            c.glyph(R(12, 310, 45, 44), "\u{e767}");
            if let Some(v) = s.vol {
                c.hits.push((R(55, 310, 308, 44), Volume));
                c.fill(R(65, 329, 288, 6), LINE, 3);
                let n = 288 * v / 100;
                c.fill(R(65, 329, n, 6), BLUE, 3);
                c.fill(R(58 + n, 325, 14, 14), WHITE, 7);
                c.label(R(369, 309, 50, 44), &format!("{v}%"));
            } else {
                c.hit(R(65, 310, 270, 44), Run("ms-settings:sound".into()));
                c.label(R(65, 310, 270, 44), "Sound settings")
            }
            c.fill(R(18, 378, w - 36, 76), 0x273342, 12);
            c.glyph(R(25, 380, 46, 72), "\u{e8d6}");
            c.label(R(77, 380, 110, 72), "Media");
            for (j, g) in ["\u{e892}", "\u{e768}", "\u{e893}"].iter().enumerate() {
                let r = R(207 + j as i32 * 61, 391, 51, 50);
                c.hit(r, Media([0xb1, 0xb3, 0xb0][j]));
                c.glyph(r, g)
            }
        }
        MENU if !s.bar.menu.is_empty() => dock::menu(c, &s.bar.menu, s.menu_offset),
        MENU if s.selected.is_empty() => {
            for (y, g, t, a) in [
                (7, "\u{e8b7}", "File Explorer", Files),
                (43, "\u{e9d9}", "Task Manager", Manager),
                (79, "\u{e72c}", "Refresh Windows pins", ReloadPins),
                (115, "\u{e790}", "Appearance", Settings),
                (
                    159,
                    "\u{e8bb}",
                    if s.standalone {
                        "Explorer for this session"
                    } else {
                        "Exit WinRust"
                    },
                    Quit,
                ),
            ] {
                c.hit(R(6, y, w - 12, 35), a);
                c.text(R(10, y, 34, 35), g, 15, DIM, true);
                c.text(R(51, y, w - 60, 35), t, 13, WHITE, false);
            }
            if s.standalone {
                c.hit(R(6, 195, w - 12, 35), Setup);
                c.glyph(R(10, 195, 34, 35), "\u{e713}");
                c.text(
                    R(51, 195, w - 60, 35),
                    "Manage sign-in shell",
                    13,
                    WHITE,
                    false,
                );
            }
            c.fill(R(12, 154, w - 24, 1), LINE, 0);
        }
        SUBMENU => {
            if let Some(m) = &s.file_menu {
                m.draw_sub(c)
            }
        }
        MENU if s.file_menu.is_some() => {
            if let Some(menu) = &s.file_menu {
                menu.draw(c, s.menu_offset);
            }
        }
        MENU => {
            let path = Path::new(&s.selected);
            let name = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or(&s.selected);
            c.icon(17, 12, 24, &s.selected);
            c.text(R(53, 5, w - 70, 39), name, 14, WHITE, false);
            for y in [47, 123, 199, 241] {
                c.fill(R(13, y, w - 26, 1), LINE, 0);
            }
            for (y, g, t, hint, a) in [
                if s.selected == s.dir {
                    (52, "\u{e72c}", "Refresh", "F5", Refresh)
                } else {
                    (52, "\u{e8e5}", "Open", "Enter", Open(s.selected.clone()))
                },
                (
                    86,
                    "\u{e8a7}",
                    if path.is_dir() {
                        "Open parent folder"
                    } else {
                        "Open file location"
                    },
                    "",
                    Reveal,
                ),
                (128, "\u{e8c8}", "Copy as path", "Ctrl+Shift+C", Copy),
                (162, "\u{e756}", "Open in Terminal", "", Terminal),
                (204, "\u{e946}", "Properties", "Alt+Enter", Props),
                (246, "\u{e8de}", "Show more options", "", More),
            ] {
                c.hit(R(6, y, w - 12, 34), a);
                c.text(R(11, y, 34, 34), g, 15, DIM, true);
                c.text(R(53, y, w - 68, 34), t, 13, WHITE, false);
                c.right(R(w - 99, y, 80, 34), hint, 12, 0xb7b7ba);
            }
        }
        _ => {}
    }
}
fn files(c: &mut Canvas, s: &State) {
    let (w, h) = (c.w, c.h);
    let home = s.dir.is_empty();
    let shift = s.entering.map_or(0, |t| {
        (10. * (1. - (t.elapsed().as_secs_f32() / 0.145).min(1.)).powi(3)).round() as i32
    });
    let accent = accent();
    c.icon(
        3,
        3,
        16,
        if home {
            "shell:MyComputerFolder"
        } else {
            &s.dir
        },
    );
    c.text(
        R(24, 0, w - 180, 23),
        if home {
            "This PC"
        } else {
            Path::new(&s.dir)
                .file_name()
                .and_then(|v| v.to_str())
                .unwrap_or(&s.dir)
        },
        12,
        WHITE,
        false,
    );
    crate::ui::caption(c);
    for (x, g, a) in [
        (0, "\u{e76b}", Back),
        (28, "\u{e76c}", Forward),
        (143, "\u{e74a}", Up),
        (w - 52, "\u{e72c}", Refresh),
    ] {
        let r = R(x, 33, 32, 32);
        c.hit(r, a);
        c.text(r, g, 13, WHITE, true);
    }
    c.icon(190, 41, 16, "shell:MyComputerFolder");
    let path = if home { "This PC" } else { &s.dir };
    let pw = (path.chars().count() as i32 * 7 + 10).min(w - 510).max(46);
    c.fill(R(222, 33, pw, 32), 0x1d1d1f, 4);
    c.text(R(227, 33, pw - 8, 32), path, 12, WHITE, false);
    let search = R(w - 265, 33, 200, 32);
    c.hit(search, Search);
    if !s.filter.is_empty() || search.contains(c.mouse.0, c.mouse.1) {
        c.text(
            R(w - 258, 33, 165, 32),
            if s.filter.is_empty() {
                "Search here"
            } else {
                &s.filter
            },
            12,
            DIM,
            false,
        )
    }
    c.text(R(w - 96, 33, 31, 32), "\u{e721}", 12, DIM, true);
    c.fill(R(159, 78, 1, h - 78), 0x38383a, 0);
    for (j, name) in [
        "Home",
        "Gallery",
        "Desktop",
        "Downloads",
        "Documents",
        "Pictures",
        "Music",
        "Videos",
        "This PC",
    ]
    .iter()
    .enumerate()
    {
        let y = 84
            + j as i32 * 32
            + if j >= 8 {
                64
            } else if j >= 2 {
                32
            } else {
                0
            };
        let r = R(3, y, 153, 32);
        if j == 2 || j == 8 {
            c.fill(R(10, y - 16, 138, 1), LINE, 0)
        }
        let index = [0, 3, 0, 2, 1, 4, 3, 5, 0][j];
        let path = if j == 0 || j == 8 {
            String::new()
        } else {
            s.folders[index].clone()
        };
        if (j == 8 && home) || (!home && j >= 2 && path == s.dir) {
            c.fill(r, 0x303032, 4);
            c.fill(R(1, y + 6, 3, 20), accent, 2)
        }
        c.hit(r, Open(path));
        c.icon(
            33,
            y + 8,
            16,
            match j {
                0 => "shell:::{679f85cb-0220-4080-b29b-5540cc05aab6}",
                3 => "shell:Downloads",
                8 => "shell:MyComputerFolder",
                _ => &s.folders[index],
            },
        );
        c.text(R(54, y, 81, 32), name, 12, WHITE, false);
        if (2..8).contains(&j) {
            c.text(R(137, y, 16, 32), "\u{e718}", 10, DIM, true)
        }
    }
    for (i, (path, title, _, _)) in s.drives.iter().enumerate() {
        let y = 436 + i as i32 * 32;
        c.hit(R(3, y, 153, 32), Open(path.clone()));
        c.icon(42, y + 8, 16, path);
        c.text(R(62, y, 92, 32), title, 12, WHITE, false)
    }
    let y = 436 + s.drives.len() as i32 * 32;
    c.hit(R(3, y, 153, 32), RunTask);
    c.icon(33, y + 8, 16, "shell:NetworkPlacesFolder");
    c.text(R(54, y, 98, 32), "Network path", 12, WHITE, false);
    if home {
        c.text(R(163, 81, 16, 32), "\u{e70d}", 10, DIM, true);
        c.text(R(182, 81, 290, 32), "Devices and drives", 14, WHITE, false);
        let cols = ((w - 173) / 268).max(1);
        for (j, (path, title, free, total)) in s
            .drives
            .iter()
            .filter(|d| d.1.to_lowercase().contains(&s.filter.to_lowercase()))
            .enumerate()
        {
            let x = 174 + j as i32 % cols * 268;
            let y = 110 + shift + j as i32 / cols * 61;
            if path == &s.selected {
                c.fill(R(x, y, 254, 55), 0x353537, 5);
            }
            c.hit(R(x, y, 254, 55), Open(path.clone()));
            c.icon(x + 6, y + 5, 40, path);
            c.text(R(x + 58, y + 1, 189, 19), title, 12, WHITE, false);
            c.fill(R(x + 56, y + 21, 192, 13), 0x39393b, 7);
            c.fill(
                R(x + 59, y + 24, (186. * used(*free, *total)) as i32, 7),
                0x138afa,
                4,
            );
            c.text(
                R(x + 57, y + 34, 200, 18),
                &format!("{} GB free of {} GB", free >> 30, total >> 30),
                12,
                DIM,
                false,
            )
        }
    } else {
        c.text(R(181, 78, w - 208, 30), "Name", 12, DIM, false);
        c.fill(R(174, 109, w - 190, 1), 0x38383a, 0);
        let mut count = 0;
        for (i, (name, path, _)) in s
            .filtered()
            .skip(s.scroll)
            .take(((h - 115) / 29).max(0) as usize)
            .enumerate()
        {
            let y = 115 + shift + i as i32 * 29;
            let r = R(171, y, w - 185, 27);
            if path == &s.selected {
                c.fill(r, 0x353537, 4)
            }
            c.hit(r, Open(path.clone()));
            c.icon(180, y + 5, 16, path);
            c.text(R(206, y, w - 222, 27), name, 12, WHITE, false);
            count += 1;
        }
        if count == 0 {
            c.text(
                R(180, 113, w - 205, 30),
                s.error.as_deref().unwrap_or("No items"),
                12,
                DIM,
                false,
            )
        }
    }
}
pub fn used(free: u64, total: u64) -> f64 {
    if total == 0 {
        0.
    } else {
        total.saturating_sub(free) as f64 / total as f64
    }
}

pub fn desktop_grid(s: &State, w: i32, h: i32) -> (i32, i32, usize) {
    let pitch = if s.large_desktop { 86 } else { 70 };
    let rows = ((h - 16 - s.bar.reserved()) / pitch).max(1);
    let columns = ((w - 16) / 96).max(1);
    (pitch, rows, (columns * rows) as usize)
}

pub fn caption(c: &mut Canvas) {
    for (j, col) in [0x28c840, 0xffbd2e, 0xff605a].into_iter().enumerate() {
        let x = c.w - 106 + j as i32 * 39;
        c.hit(
            R(x - 16, 6, 32, 26),
            [Action::Min, Action::Max, Action::Hide][j].clone(),
        );
        c.fill(R(x - 6, 13, 12, 12), col, 6);
    }
}
