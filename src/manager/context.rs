use super::*;
use Action::*;
type Command = (&'static str, &'static str, Action);

impl super::Manager {
    pub fn picked(&self) -> Option<&inventory::Item> {
        self.items
            .iter()
            .find(|r| r.key() == self.pick && views::matches(r, &self.query))
    }
    pub fn context_height(&self) -> Option<i32> {
        (!self.commands.is_empty()).then_some(10 + self.commands.len() as i32 * 32)
    }
    pub fn draw_context(&self, c: &mut Canvas) {
        for (i, (g, t, a)) in self.commands.iter().enumerate() {
            let y = 5 + i as i32 * 32;
            c.hit(R(4, y, c.w - 8, 32), a.clone());
            c.text(R(8, y, 32, 32), g, 16, WHITE, true);
            let title = if let EngineChoice(_, label) = a {
                label.as_str()
            } else {
                t
            };
            c.text(R(43, y, c.w - 56, 32), title, 14, WHITE, false);
        }
    }
    fn commands(&self, target: Option<Action>) -> Vec<Command> {
        let mut v: Vec<Command> = vec![];
        let mut path = String::new();
        match target {
            Some(EngineMenu(slot)) => {
                let mut keys = self.frame.gpu_load.keys().collect::<Vec<_>>();
                keys.sort();
                for name in keys {
                    v.push(("\u{e9d9}", "", EngineChoice(slot, name.clone())));
                }
            }
            Some(SelectProcess(pid, start)) => {
                if let Some(r) = self.rows.iter().find(|r| r.pid == pid && r.start == start) {
                    if self.choice().is_some() {
                        v.push(("\u{e711}", "End task", CloseApp));
                        if r.eco.is_some() && r.group != 2 {
                            v.push((
                                "\u{ec0a}",
                                if r.eco == Some(true) {
                                    "Turn off efficiency mode"
                                } else {
                                    "Efficiency mode"
                                },
                                Eco,
                            ));
                        }
                    }
                    path = r.path.clone();
                    if self.page != 5 {
                        v.push(("\u{e8fd}", "Go to details", TaskDetails(pid, start)));
                    }
                    v.push(("\u{e8c8}", "Copy PID", TaskCopy(pid.to_string())));
                }
            }
            Some(Pick(_)) => {
                if let Some(r) = self.picked() {
                    if self.page == 3 {
                        let enabled = r.columns[2] == "Enabled";
                        if matches!(r.columns[2].as_str(), "Enabled" | "Disabled") {
                            v.push((
                                if enabled { "\u{e711}" } else { "\u{e73e}" },
                                if enabled { "Disable" } else { "Enable" },
                                Startup(!enabled),
                            ));
                        }
                        path = r.path.clone();
                        let (label, target) = match r.columns.get(4).map(String::as_str) {
                            Some("Service") => ("Open Services", "services.msc"),
                            Some("Scheduled task") => ("Task Scheduler", "taskschd.msc"),
                            _ => ("Startup settings", "ms-settings:startupapps"),
                        };
                        let target = if target.ends_with(".msc") {
                            Path::new(&known(&FOLDERID_System))
                                .join(target)
                                .display()
                                .to_string()
                        } else {
                            target.into()
                        };
                        v.push(("\u{e713}", label, Run(target)));
                    } else {
                        for op in inventory::service::OPS {
                            if op.allowed(r) {
                                v.push((op.glyph(), op.label(), Service(r.columns[0].clone(), op)));
                            }
                        }
                        if let Ok(pid) = r.columns[1].parse::<u32>()
                            && let Some(proc) = self.rows.iter().find(|p| p.pid == pid)
                        {
                            v.push(("\u{e8fd}", "Go to details", TaskDetails(pid, proc.start)));
                        }
                        v.push((
                            "\u{e713}",
                            "Open Services",
                            Run(format!(r"{}\services.msc", known(&FOLDERID_System))),
                        ));
                    }
                    v.push(("\u{e8c8}", "Copy name", TaskCopy(r.columns[0].clone())));
                }
            }
            Some(Expand(id)) => {
                v.push((
                    "\u{e76c}",
                    if self.expanded == Some(id) {
                        "Collapse"
                    } else {
                        "Expand"
                    },
                    Expand(id),
                ));
                v.push((
                    "\u{e716}",
                    "Manage user accounts",
                    Run("ms-settings:otherusers".into()),
                ));
            }
            Some(TaskPath(p)) => path = p,
            Some(Resource(i)) => v.push(("\u{e9d9}", "Show performance", Resource(i))),
            Some(Sort(i)) => v.push(("\u{e8cb}", "Sort by this column", Sort(i))),
            _ => {}
        }
        if Path::new(&path).is_absolute() {
            v.push(("\u{e8b7}", "Open file location", TaskPath(path.clone())));
            v.push(("\u{e8c8}", "Copy as path", TaskCopy(path.clone())));
            v.push(("\u{e90f}", "Properties", TaskProps(path)));
        }
        if v.is_empty() {
            v.push(("\u{e710}", "Run new task", RunTask));
            v.push(("\u{e72c}", "Refresh", TaskRefresh));
            v.push((
                "\u{e769}",
                if self.paused {
                    "Resume updates"
                } else {
                    "Pause updates"
                },
                Pause,
            ));
            if self.page == 2 {
                v.push(("\u{e74d}", "Delete usage history", ClearHistory));
            }
        }
        v
    }
    pub fn details(&mut self, pid: u32, start: u64) {
        self.section(5);
        self.query.clear();
        let pos = self
            .rows
            .iter()
            .position(|r| r.pid == pid && r.start == start);
        self.offset = pos.unwrap_or_default();
        self.selected = pos.map(|_| (pid, start));
    }
}
pub fn show(target: Option<Action>) {
    let h = state(|s| {
        s.desk_menu = false;
        s.tray_open = false;
        s.bar.menu.clear();
        s.selected.clear();
        s.mouse[MENU] = (-1, -1);
        let m = &mut s.manager;
        match &target {
            Some(SelectProcess(pid, start)) => m.selected = Some((*pid, *start)),
            Some(Pick(key)) => m.pick = key.clone(),
            _ => {}
        }
        m.commands = m.commands(target);
        s.win[MANAGER]
    });
    redraw(h);
    popup(MENU);
}
pub fn set_startup(owner: HWND, enable: bool) {
    let Some(item) = state(|s| s.manager.picked().cloned()) else {
        return;
    };
    if let Err(e) = item.set_enabled(enable) {
        filemenu::error(owner, &e);
    }
    state(|s| s.manager.load_startup());
}

#[test]
fn startup_menu_uses_selected_record() {
    let mut m = super::Manager {
        page: 3,
        ..Default::default()
    };
    for (group, status) in [("Run", "Enabled"), ("StartupFolder", "Disabled")] {
        m.items.push(inventory::Item {
            columns: vec!["same".into(), String::new(), status.into(), String::new()],
            approval: Some((group.into(), false)),
            ..Default::default()
        });
    }
    for i in 0..2 {
        m.pick = m.items[i].key();
        let commands = m.commands(Some(Pick(m.pick.clone())));
        assert!(matches!(commands[0].2,Startup(enable) if enable==(i==1)));
    }
    m.query = "no match".into();
    assert!(m.picked().is_none());
}
