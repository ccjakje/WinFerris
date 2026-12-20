use super::*;
use windows::Win32::UI::Shell::{self as shell, IContextMenu};

struct Item {
    cmd: u32,
    title: String,
    bitmap: HBITMAP,
}
pub struct Menu {
    shell: IContextMenu,
    raw: HMENU,
    path: String,
    bg: bool,
    can_rename: bool,
    terminal: Option<u32>,
    tools: Vec<(&'static str, u32)>,
    extra: Vec<Item>,
}
impl Drop for Menu {
    fn drop(&mut self) {
        unsafe {
            DestroyMenu(self.raw);
        }
    }
}
fn verb(menu: &IContextMenu, id: u32) -> String {
    let mut buf = [0u8; 256];
    if (1..=0x7fff).contains(&id) {
        unsafe {
            let _ = menu.GetCommandString(
                (id - 1) as usize,
                shell::GCS_VERBA,
                None,
                windows::core::PSTR(buf.as_mut_ptr()),
                buf.len() as u32,
            );
        }
    }
    let n = buf.iter().position(|v| *v == 0).unwrap_or(buf.len());
    String::from_utf8_lossy(&buf[..n]).to_ascii_lowercase()
}
impl Menu {
    fn load(owner: HWND, path: &str, background: bool) -> Option<Self> {
        use windows::Win32::{
            Foundation::HWND as H,
            UI::{Shell as shell, WindowsAndMessaging::HMENU as HM},
        };
        unsafe {
            let mut id = null_mut();
            if SHParseDisplayName(wide(path).as_ptr(), null_mut(), &mut id, 0, null_mut()) < 0 {
                return None;
            }
            let mut last = null_mut();
            let menu: windows::core::Result<shell::IContextMenu> =
                shell::SHBindToParent::<shell::IShellFolder>(id.cast(), Some(&mut last)).and_then(
                    |folder| {
                        if background {
                            let target: shell::IShellFolder = folder.BindToObject(last, None)?;
                            target.CreateViewObject(H(owner))
                        } else {
                            folder.GetUIObjectOf(H(owner), &[last], None)
                        }
                    },
                );

            CoTaskMemFree(id.cast());
            let shell = menu.ok()?;
            let raw = CreatePopupMenu();
            if raw.is_null() {
                return None;
            }
            let can_rename = !background && state(|s| s.entries.iter().any(|e| e.1 == path));
            let mut m = Self {
                raw,
                shell,
                path: path.into(),
                bg: background,
                can_rename,
                terminal: None,
                tools: vec![],
                extra: vec![],
            };
            let mut flags = if GetKeyState(VK_SHIFT as i32) < 0 {
                shell::CMF_EXTENDEDVERBS
            } else {
                0
            };
            if can_rename {
                flags |= shell::CMF_CANRENAME;
            }
            if m.shell
                .QueryContextMenu(HM(raw), 0, 1, 0x7fff, flags)
                .is_err()
            {
                return None;
            }
            let count = GetMenuItemCount(raw);
            if count <= 0 {
                return None;
            }
            for pos in 0..count {
                let mut buf = [0u16; 512];
                let mut info = MENUITEMINFOW {
                    cbSize: size_of::<MENUITEMINFOW>() as u32,
                    fMask: MIIM_ID
                        | MIIM_BITMAP
                        | MIIM_STRING
                        | MIIM_STATE
                        | MIIM_SUBMENU
                        | MIIM_FTYPE,
                    dwTypeData: buf.as_mut_ptr(),
                    cch: buf.len() as u32,
                    ..Default::default()
                };
                if GetMenuItemInfoW(raw, pos as u32, 1, &mut info) == 0
                    || info.fState & MFS_DISABLED != 0
                    || info.fType & MFT_SEPARATOR != 0
                    || !info.hSubMenu.is_null()
                    || !(1..=0x7fff).contains(&info.wID)
                {
                    continue;
                }
                let cmd = info.wID;
                let name = verb(&m.shell, cmd);
                let glyph = match name.as_str() {
                    "cut" => "\u{e8c6}",
                    "copy" => "\u{e8c8}",
                    "rename" if can_rename => "\u{e8ac}",
                    "delete" => "\u{e74d}",
                    "paste" => "\u{e77f}",
                    "open" | "explore" | "rename" | "copyaspath" | "windows.copyaspath"
                    | "properties" | "refresh" | "opennewwindow" | "opennewprocess" | "link"
                    | "pintohome" | "pintostartscreen" | "pinstartmenu" => continue,
                    _ => "",
                };
                if !glyph.is_empty() {
                    m.tools.push((glyph, cmd));
                    continue;
                }
                let len = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
                let title = String::from_utf16_lossy(&buf[..len])
                    .split('\t')
                    .next()?
                    .replace('&', "")
                    .trim()
                    .to_owned();
                if matches!(
                    title.to_lowercase().as_str(),
                    "open in terminal"
                        | "open in windows terminal"
                        | "otevřít v terminálu"
                        | "otevřít v terminálu windows"
                ) {
                    m.terminal = Some(cmd);
                    continue;
                }
                // Multiple handlers can register the same text. Retain the first
                // shortcut here, and keep every original verb in the native menu.
                if !title.is_empty()
                    && !m.extra.iter().any(|e| e.title.eq_ignore_ascii_case(&title))
                {
                    m.extra.push(Item {
                        cmd,
                        title,
                        bitmap: info.hbmpItem,
                    });
                }
            }
            m.tools
                .sort_by_key(|(_, cmd)| match verb(&m.shell, *cmd).as_str() {
                    "cut" => 0,
                    "copy" => 1,
                    "paste" => 2,
                    "rename" => 3,
                    _ => 4,
                });
            Some(m)
        }
    }
    pub fn invoke(&self, owner: HWND, cmd: u32) {
        unsafe {
            let name = verb(&self.shell, cmd);
            if matches!(
                name.as_str(),
                "open" | "explore" | "opennewwindow" | "opennewprocess"
            ) && Path::new(&self.path).is_dir()
            {
                action(FILES, Action::Open(self.path.clone()), 0);
            } else if name == "rename" && self.can_rename {
                begin_rename(owner);
            } else if (1..=0x7fff).contains(&cmd) {
                let info = shell::CMINVOKECOMMANDINFO {
                    cbSize: size_of::<shell::CMINVOKECOMMANDINFO>() as u32,
                    hwnd: windows::Win32::Foundation::HWND(owner),
                    lpVerb: windows::core::PCSTR((cmd - 1) as usize as *const u8),
                    nShow: SW_SHOWNORMAL,
                    ..Default::default()
                };
                if self.shell.InvokeCommand(&info).is_ok() {
                    state(|s| {
                        s.load(s.dir.clone());
                        if s.standalone || s.tray_preview {
                            s.load_desktop();
                            redraw(s.win[SURFACE]);
                        }
                    });
                    redraw(owner);
                }
            }
        }
    }
    pub fn more(&self, owner: HWND) {
        unsafe {
            let mut p = POINT::default();
            GetCursorPos(&mut p);
            SetForegroundWindow(owner);
            system::CONTEXT.with(|c| c.replace(Some(self.shell.clone())));
            let cmd = TrackPopupMenu(
                self.raw,
                TPM_RETURNCMD | TPM_RIGHTBUTTON,
                p.x,
                p.y,
                0,
                owner,
                null(),
            );
            system::CONTEXT.with(|c| c.replace(None));
            if cmd > 0 {
                self.invoke(owner, cmd as u32);
            }
        }
    }
    fn base(&self) -> i32 {
        if self.tools.is_empty() { 9 } else { 50 }
    }
    pub fn height(&self) -> i32 {
        self.base()
            + 4 * 32
            + 54
            + if self.extra.is_empty() {
                0
            } else {
                10 + 32 * self.extra.len().min(8) as i32
            }
    }
    pub fn limit(&self, h: i32) -> usize {
        self.extra
            .len()
            .saturating_sub(((h - self.base() - 128 - 54 - 10) / 32).max(0) as usize)
    }
    pub fn draw(&self, c: &mut Canvas, offset: usize) {
        let w = c.w;
        let compact = self.tools.len() == 1;
        if compact {
            let name = Path::new(&self.path)
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or(&self.path);
            c.icon(16, 14, 20, &self.path);
            c.label(R(47, 6, w - 100, 35), name);
        }
        for (i, (glyph, cmd)) in self.tools.iter().enumerate() {
            let r = R(if compact { w - 46 } else { 8 + i as i32 * 40 }, 6, 36, 35);
            c.hit(r, Action::ShellVerb(*cmd));
            c.glyph(r, glyph);
        }
        if !self.tools.is_empty() {
            c.fill(R(9, 45, w - 18, 1), LINE, 0);
        }
        let mut y = self.base();

        for (glyph, title, hint, action) in [
            if self.bg {
                ("\u{e72c}", "Refresh", "F5", Action::Refresh)
            } else {
                ("", "Open", "Enter", Action::Open(self.path.clone()))
            },
            (
                "\u{e756}",
                "Open in Terminal",
                "",
                self.terminal.map_or(Action::Terminal, Action::ShellVerb),
            ),
            ("\u{e8c8}", "Copy as path", "Ctrl+C", Action::Copy),
            ("\u{e946}", "Properties", "Alt+Enter", Action::Props),
        ] {
            c.hit(R(5, y, w - 10, 32), action);
            if glyph.is_empty() {
                c.icon(16, y + 8, 16, &self.path);
            } else {
                c.text(R(8, y, 32, 32), glyph, 16, DIM, true);
            }
            c.text(R(47, y, w - 145, 32), title, 13, WHITE, false);
            c.right(R(w - 97, y, 78, 32), hint, 12, DIM);
            y += 32;
        }
        if !self.extra.is_empty() {
            c.fill(R(9, y + 4, w - 18, 1), LINE, 0);
            y += 10;
            let visible = ((c.h - y - 54) / 32).max(0) as usize;
            for entry in self.extra.iter().skip(offset).take(visible) {
                c.hit(R(5, y, w - 10, 32), Action::ShellVerb(entry.cmd));
                if !c.shell_bitmap(entry.bitmap, 16, y + 8) {
                    c.text(R(8, y, 32, 32), "\u{e8a7}", 14, DIM, true);
                }
                c.text(R(47, y, w - 65, 32), &entry.title, 13, WHITE, false);
                y += 32;
            }
            if visible > 0 && visible < self.extra.len() {
                let track = visible as i32 * 32;
                let thumb = track * visible as i32 / self.extra.len() as i32;
                c.fill(
                    R(
                        w - 6,
                        y - track
                            + (track - thumb) * offset as i32 / (self.extra.len() - visible) as i32,
                        2,
                        thumb,
                    ),
                    DIM,
                    1,
                );
            }
        }
        c.fill(R(9, y + 5, w - 18, 1), LINE, 0);
        c.hit(R(5, y + 11, w - 10, 34), Action::More);
        c.text(R(8, y + 11, 32, 34), "\u{e8de}", 16, DIM, true);
        c.label(R(47, y + 11, w - 58, 34), "Show more options");
    }
}
pub fn show(path: String, bg: bool) {
    let menu = Menu::load(state(|s| s.win[FILES]), &path, bg);
    let old = state(|s| {
        s.menu_offset = 0;
        std::mem::replace(&mut s.file_menu, menu)
    });
    drop(old);
    popup(MENU);
}
pub fn native_menu(owner: HWND, path: &str, bg: bool) {
    if let Some(menu) = Menu::load(owner, path, bg) {
        menu.more(owner);
    }
}
