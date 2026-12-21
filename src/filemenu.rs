use super::*;
use windows::Win32::UI::Shell::{self as shell, IContextMenu};

struct Item {
    action: Action,
    glyph: &'static str,
    hint: &'static str,
    title: String,
    bitmap: HBITMAP,
}
pub struct Menu {
    shell: IContextMenu,
    raw: HMENU,
    path: String,
    can_rename: bool,
    folder: bool,
    rows: Vec<Item>,
    apps: Vec<(String, String, shell::IAssocHandler)>,
    icon: String,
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
// Packaged commands exposed by the shell use canonical GUID verbs.
// Keep named legacy verbs in the unmodified native menu, even if they have icons.
fn is_extension(name: &str) -> bool {
    name.strip_prefix('{')
        .and_then(|v| v.strip_suffix('}'))
        .is_some_and(|v| {
            v.len() == 36
                && v.bytes().enumerate().all(|(i, b)| {
                    if matches!(i, 8 | 13 | 18 | 23) {
                        b == b'-'
                    } else {
                        b.is_ascii_hexdigit()
                    }
                })
        })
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
                can_rename,
                folder: Path::new(path).is_dir(),
                rows: vec![],
                apps: vec![],
                icon: path.into(),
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
            let mut terminal = false;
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

                let title = String::from_utf16_lossy(&buf[..(info.cch as usize).min(buf.len())])
                    .split('\t')
                    .next()?
                    .replace('&', "")
                    .trim()
                    .to_owned();
                let tool = match name.as_str() {
                    "cut" => "\u{e8c6}",
                    "copy" => "\u{e8c8}",
                    "rename" if can_rename => "\u{e8ac}",
                    "delete" => "\u{e74d}",
                    "paste" => "\u{e77f}",
                    "windows.modernshare" if !m.folder => "\u{e72d}",
                    _ => "",
                };
                if !tool.is_empty() {
                    m.tools.push((tool, cmd));
                }
                let glyph = match name.as_str() {
                    "runas" => "\u{ea18}",
                    "windows.modernshare" if !m.folder => "\u{e72d}",
                    "pintohomefile" | "unpinfromhomefile" => "\u{e734}",
                    "pintostartscreen" | "pinstartmenu" => "\u{e718}",
                    "unpinfromstartscreen" => "\u{e77a}",
                    "extractall" | "windows.extractall" => "\u{e8b7}",
                    _ => "",
                };
                if title.is_empty() {
                    continue;
                }
                let mut item = Item {
                    title,
                    action: Action::ShellVerb(cmd),
                    glyph,
                    hint: "",
                    bitmap: info.hbmpItem,
                };
                if !glyph.is_empty() && !background {
                    if !m.rows.iter().any(|r| r.glyph == glyph) {
                        m.rows.push(item);
                    }
                    continue;
                }
                // Classic registry verbs remain accessible through the original HMENU.
                let lower = item.title.to_lowercase();
                if matches!(
                    lower.as_str(),
                    "open in terminal"
                        | "open in windows terminal"
                        | "otevřít v terminálu"
                        | "otevřít v terminálu windows"
                ) {
                    if !m.folder || terminal {
                        continue;
                    }
                    terminal = true;
                    item.glyph = "\u{e756}";
                } else if !is_extension(&name) {
                    continue;
                }
                if !m
                    .extra
                    .iter()
                    .any(|e| e.title.eq_ignore_ascii_case(&item.title))
                {
                    m.extra.push(item);
                }
            }
            m.tools.sort_by_key(|(glyph, _)| match *glyph {
                "\u{e8c6}" => 0,
                "\u{e8c8}" => 1,
                "\u{e77f}" => 2,
                "\u{e8ac}" => 3,
                "\u{e72d}" => 4,
                _ => 5,
            });
            let row = |glyph, title: &str, hint, action| Item {
                title: title.into(),
                glyph,
                hint,
                action,
                bitmap: null_mut(),
            };
            if background {
                m.rows
                    .push(row("\u{e72c}", "Refresh", "F5", Action::Refresh));
            } else {
                m.rows.sort_by_key(|i| match i.glyph {
                    "\u{ea18}" => 0,
                    "\u{e72d}" => 1,
                    _ => 2,
                });
                m.rows
                    .insert(0, row("", "Open", "Enter", Action::Open(path.into())));
                if m.folder {
                    m.rows.insert(
                        1,
                        row(
                            "\u{e8a7}",
                            "Open in new window",
                            "",
                            Action::NewWindow(path.into()),
                        ),
                    );
                } else if !m.rows.iter().any(|i| i.glyph == "\u{ea18}") {
                    m.rows
                        .insert(1, row("\u{e8e5}", "Open with", "", Action::OpenWith));
                    if let Some(ext) = Path::new(path).extension() {
                        let ext = wide(&format!(".{}", ext.to_string_lossy()));
                        use windows::core::{PCWSTR, PWSTR};
                        let mut exe = [0u16; 1024];
                        let mut len = exe.len() as u32;
                        if shell::AssocQueryStringW(
                            shell::ASSOCF_NONE,
                            shell::ASSOCSTR_EXECUTABLE,
                            PCWSTR(ext.as_ptr()),
                            windows::core::w!("open"),
                            Some(PWSTR(exe.as_mut_ptr())),
                            &mut len,
                        )
                        .is_ok()
                            && len > 1
                            && len <= 1024
                        {
                            m.icon = String::from_utf16_lossy(&exe[..len as usize - 1]);
                        }
                        if let Ok(list) = shell::SHAssocEnumHandlers(
                            PCWSTR(ext.as_ptr()),
                            shell::ASSOC_FILTER_RECOMMENDED,
                        ) {
                            while m.apps.len() < 10 {
                                let mut next = [None];
                                if list.Next(&mut next, None).is_err() {
                                    break;
                                }
                                let Some(app) = next[0].take() else {
                                    break;
                                };
                                let string = |result: windows::core::Result<PWSTR>| {
                                    let v = result.ok()?;
                                    if v.is_null() {
                                        return None;
                                    }
                                    let text = v.to_string().ok();
                                    CoTaskMemFree(v.0.cast());
                                    text
                                };
                                if let Some(title) = string(app.GetUIName())
                                    && !title.is_empty()
                                    && !m.apps.iter().any(|a| a.0 == title)
                                {
                                    m.apps.push((
                                        title,
                                        string(app.GetName()).unwrap_or_default(),
                                        app,
                                    ));
                                }
                            }
                        }
                    }
                }
                if Path::new(path).file_name().is_some() {
                    m.rows.push(row(
                        "\u{f012}",
                        "Compress to ZIP file",
                        "",
                        Action::Zip(path.into()),
                    ));
                }
            }
            m.rows.push(row(
                "\u{e8c8}",
                "Copy as path",
                "Ctrl+Shift+C",
                Action::Copy,
            ));
            m.rows
                .push(row("\u{e90f}", "Properties", "Alt+Enter", Action::Props));
            if m.folder && !terminal {
                m.extra
                    .push(row("\u{e756}", "Open in Terminal", "", Action::Terminal));
            }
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
                let a = if name.starts_with("opennew") {
                    Action::NewWindow(self.path.clone())
                } else {
                    Action::Open(self.path.clone())
                };
                action(FILES, a, 0);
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
                if self.shell.InvokeCommand(&info).is_err() {
                    error(owner, "Windows could not run this command.");
                } else if !matches!(name.as_str(), "cut" | "copy" | "windows.modernshare") {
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

    pub fn choose(&self, h: HWND, index: usize) -> windows::core::Result<()> {
        use windows::core::PCWSTR;
        unsafe {
            let path = wide(&self.path);
            if let Some((_, _, handler)) = self.apps.get(index) {
                let item: shell::IShellItem =
                    shell::SHCreateItemFromParsingName(PCWSTR(path.as_ptr()), None)?;
                let data: windows::Win32::System::Com::IDataObject =
                    item.BindToHandler(None, &shell::BHID_DataObject)?;
                handler.Invoke(&data)
            } else {
                shell::SHOpenWithDialog(
                    Some(windows::Win32::Foundation::HWND(h)),
                    &shell::OPENASINFO {
                        pcszFile: PCWSTR(path.as_ptr()),
                        oaifInFlags: shell::OAIF_EXEC | shell::OAIF_ALLOW_REGISTRATION,
                        ..Default::default()
                    },
                )
            }
        }
    }
    fn base(&self) -> i32 {
        if self.tools.is_empty() { 6 } else { 52 }
    }
    pub fn width(&self) -> i32 {
        if self.folder { 316 } else { 295 }
    }
    pub fn height(&self) -> i32 {
        self.base()
            + 32 * (self.rows.len() + self.extra.len()) as i32
            + 44
            + if self.extra.is_empty() { 0 } else { 8 }
    }
    pub fn limit(&self, h: i32) -> usize {
        ((self.height() - h).max(0) as usize).div_ceil(32)
    }
    pub fn subheight(&self) -> i32 {
        44 + 32 * self.apps.len() as i32
    }
    pub fn draw_sub(&self, c: &mut Canvas) {
        for (i, (title, icon, _)) in self.apps.iter().enumerate() {
            let y = 4 + i as i32 * 32;
            c.hit(R(4, y, c.w - 8, 32), Action::With(i));
            if Path::new(icon).is_absolute() {
                c.icon(16, y + 8, 16, icon);
            } else {
                c.glyph(R(8, y, 32, 32), "\u{e71d}");
            }
            c.text(R(43, y, c.w - 56, 32), title, 14, WHITE, false);
        }
        let y = c.h - 36;
        if !self.apps.is_empty() {
            c.fill(R(0, y - 4, c.w, 1), LINE, 0);
        }
        c.hit(R(4, y, c.w - 8, 32), Action::With(usize::MAX));
        c.glyph(R(8, y, 32, 32), "\u{e712}");
        c.text(
            R(43, y, c.w - 56, 32),
            "Choose another app",
            14,
            WHITE,
            false,
        );
    }
    pub fn draw(&self, c: &mut Canvas, offset: usize) {
        let w = c.w;
        for (i, (glyph, cmd)) in self.tools.iter().enumerate() {
            let r = R(6 + i as i32 * 40, 6, 36, 36);
            c.hit(r, Action::ShellVerb(*cmd));
            c.menu_icon(r, glyph);
        }
        if !self.tools.is_empty() {
            c.fill(R(0, 47, w, 1), LINE, 0);
        }
        let mut y = self.base();
        for (i, row) in self.rows.iter().chain(&self.extra).enumerate().skip(offset) {
            if i == self.rows.len() {
                c.fill(R(0, y + 3, w, 1), LINE, 0);
                y += 8;
            }
            if y + 32 > c.h - 44 {
                break;
            }
            c.hit(R(4, y, w - 8, 32), row.action.clone());
            if row.glyph.is_empty() && i == 0 {
                c.icon(16, y + 8, 16, &self.icon);
            } else if !c.shell_bitmap(row.bitmap, 16, y + 8) {
                c.text(
                    R(8, y, 32, 32),
                    if row.glyph.is_empty() {
                        "\u{e8a7}"
                    } else {
                        row.glyph
                    },
                    16,
                    WHITE,
                    true,
                );
            }
            c.text(
                R(43, y, w - if row.hint.is_empty() { 60 } else { 145 }, 32),
                &row.title,
                14,
                WHITE,
                false,
            );
            if matches!(row.action, Action::OpenWith) {
                c.text(R(w - 35, y, 26, 32), "\u{e76c}", 11, DIM, true);
            } else {
                c.right(R(w - 108, y, 92, 32), row.hint, 12, DIM);
            }
            y += 32;
        }
        let y = c.h - 36;
        c.fill(R(0, y - 5, w, 1), LINE, 0);
        c.hit(R(4, y, w - 8, 32), Action::More);
        c.glyph(R(8, y, 32, 32), "\u{e8a7}");
        c.text(R(43, y, w - 56, 32), "Show more options", 14, WHITE, false);
    }
}
pub fn show(path: String, bg: bool) {
    let menu = Menu::load(state(|s| s.win[FILES]), &path, bg);
    let old = state(|s| {
        s.menu_offset = 0;
        std::mem::replace(&mut s.file_menu, menu)
    });
    drop(old);
    state(|s| s.mouse[MENU] = (-1, -1));
    popup(MENU);
}
pub fn native_menu(owner: HWND, path: &str, bg: bool) {
    if let Some(menu) = Menu::load(owner, path, bg) {
        menu.more(owner);
    }
}

pub fn submenu(show: bool) {
    unsafe {
        let Some((parent, sub, geometry)) = STATE.with(|s| {
            let s = s.try_borrow().ok()?;
            let geometry = s.file_menu.as_ref().and_then(|m| {
                s.hits[MENU]
                    .iter()
                    .find(|(_, a)| matches!(a, Action::OpenWith))
                    .map(|(r, _)| (r.1, m.subheight()))
            });
            Some((s.win[MENU], s.win[SUBMENU], geometry))
        }) else {
            return;
        };
        if sub.is_null() {
            return;
        }
        if !show {
            if IsWindowVisible(sub) != 0 {
                ShowWindow(sub, SW_HIDE);
            }
            return;
        }
        if IsWindowVisible(sub) != 0 {
            return;
        }
        let Some((y, height)) = geometry else {
            return;
        };
        let mut r = RECT::default();
        GetWindowRect(parent, &mut r);
        let work = area(MonitorFromWindow(parent, MONITOR_DEFAULTTONEAREST));
        state(|s| s.mouse[SUBMENU] = (-1, -1));
        let width = 260.min(work.right - work.left);
        let x = if r.right + width <= work.right {
            r.right - 2
        } else {
            r.left - width + 2
        };
        SetWindowPos(
            sub,
            HWND_TOPMOST,
            x.clamp(work.left, work.right - width),
            (r.top + y - 4).clamp(work.top, (work.bottom - height).max(work.top)),
            width,
            height,
            SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
        redraw(sub);
        UpdateWindow(sub);
    }
}
pub fn copy_selected(k: usize) {
    let (h, path) = state(|s| (s.win[FILES], s.selected.clone()));
    if k == MENU {
        unsafe {
            ShowWindow(state(|s| s.win[MENU]), SW_HIDE);
        }
    }
    if let Some(menu) = Menu::load(h, &path, false)
        && let Some((_, cmd)) = menu.tools.iter().find(|(g, _)| *g == "\u{e8c8}")
    {
        menu.invoke(h, *cmd);
    }
}
pub fn error(h: HWND, msg: &str) {
    unsafe {
        MessageBoxW(
            h,
            wide(msg).as_ptr(),
            wide("WinFerris").as_ptr(),
            MB_ICONERROR,
        );
    }
}
pub fn archive(h: HWND, path: String) {
    let owner = h as usize;
    std::thread::spawn(move || {
        let ok = zip(Path::new(&path)).is_ok();
        unsafe {
            PostMessageW(owner as HWND, WM_APP + 13, ok as usize, 0);
        }
    });
}
fn zip(path: &Path) -> std::io::Result<std::path::PathBuf> {
    use std::{fs::OpenOptions, io::ErrorKind, os::windows::process::CommandExt, process::Command};
    let parent = path.parent().ok_or(ErrorKind::InvalidInput)?;
    let name = path.file_name().ok_or(ErrorKind::InvalidInput)?;
    let stem = if path.is_dir() {
        name
    } else {
        path.file_stem().unwrap_or(name)
    }
    .to_string_lossy();
    let tar = Path::new(&known(&FOLDERID_System)).join("tar.exe");
    for i in 1..=999 {
        let target = parent.join(if i == 1 {
            format!("{stem}.zip")
        } else {
            format!("{stem} ({i}).zip")
        });
        let file = match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&target)
        {
            Ok(f) => f,
            Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        };
        let status = Command::new(&tar)
            .creation_flags(0x08000000)
            .current_dir(parent)
            .args(["--format=zip", "-cf", "-", "--"])
            .arg(Path::new(".").join(name))
            .stdout(file)
            .status();
        if status.is_ok_and(|s| s.success()) {
            return Ok(target);
        }
        let _ = std::fs::remove_file(target);
        return Err(ErrorKind::Other.into());
    }
    Err(ErrorKind::AlreadyExists.into())
}

#[test]
fn archive_preserves_names_and_existing_files() {
    let dir = std::env::temp_dir().join(format!("winferris-zip-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let input = dir.join("-sample space.txt");
    std::fs::write(&input, b"WinFerris").unwrap();
    let folder = dir.join("sample folder");
    std::fs::create_dir(&folder).unwrap();
    let nested = folder.join("simple.txt");
    std::fs::write(&nested, b"folder data").unwrap();
    let archived = zip(&folder).unwrap();
    let bytes = std::process::Command::new(Path::new(&known(&FOLDERID_System)).join("tar.exe"))
        .arg("-xOf")
        .arg(&archived)
        .output()
        .unwrap();
    assert_eq!(bytes.stdout, b"folder data");
    std::fs::remove_file(archived).unwrap();
    std::fs::remove_file(nested).unwrap();
    std::fs::remove_dir(folder).unwrap();
    let a = zip(&input).unwrap();
    let b = zip(&input).unwrap();
    assert_ne!(a, b);
    let output = std::process::Command::new(Path::new(&known(&FOLDERID_System)).join("tar.exe"))
        .arg("-xOf")
        .arg(&a)
        .output()
        .unwrap();
    assert_eq!(output.stdout, b"WinFerris");
    for path in [a, b, input] {
        std::fs::remove_file(path).unwrap();
    }
    std::fs::remove_dir(dir).unwrap();
}

#[test]
#[ignore]
fn local_menu() {
    unsafe {
        CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32);
    }
    for path in ["src", "Cargo.toml"] {
        let path = std::env::current_dir()
            .unwrap()
            .join(path)
            .display()
            .to_string();
        state(|s| s.entries.push((path.clone(), path.clone(), false)));
        let m = Menu::load(null_mut(), &path, false).unwrap();
        assert!(m.rows.iter().any(|r| matches!(r.action, Action::Zip(_))));
        assert!(
            m.tools
                .iter()
                .any(|(_, cmd)| verb(&m.shell, *cmd) == "rename")
        );
        assert!(!m.extra.iter().any(
            |r| matches!(r.action,Action::ShellVerb(cmd) if verb(&m.shell,cmd).starts_with("git_"))
        ));
        assert_eq!(
            m.rows
                .iter()
                .any(|r| matches!(r.action, Action::NewWindow(_))),
            m.folder
        );
        assert_eq!(
            m.rows.iter().any(|r| matches!(r.action, Action::OpenWith)),
            !m.folder
        );
    }
    unsafe {
        CoUninitialize();
    }
}

pub fn navigate(key: u16) {
    let (parent, sub) = state(|s| (s.win[MENU], s.win[SUBMENU]));
    let child = unsafe { IsWindowVisible(sub) != 0 };
    let k = if child { SUBMENU } else { MENU };
    let selected = state(|s| {
        let hits = &s.hits[k];
        if hits.is_empty() {
            return None;
        }
        let (x, y) = s.mouse[k];
        let current = hits.iter().position(|(r, _)| r.contains(x, y));
        let next = match key {
            VK_UP => current
                .unwrap_or(0)
                .checked_sub(1)
                .unwrap_or(hits.len() - 1),
            VK_DOWN => current.map_or_else(
                || {
                    hits.iter()
                        .position(|(r, _)| r.1 >= 48)
                        .filter(|_| !child && s.file_menu.is_some())
                        .unwrap_or(0)
                },
                |i| (i + 1) % hits.len(),
            ),
            VK_RETURN => return current.map(|i| hits[i].1.clone()),
            _ => return None,
        };
        let r = hits[next].0;
        s.mouse[k] = (r.0 + r.2 / 2, r.1 + r.3 / 2);
        None
    });
    if key == VK_RETURN {
        if let Some(a) = selected {
            action(k, a, 0);
        } else if !child && state(|s| s.file_menu.is_some()) {
            action(k, Action::Open(state(|s| s.selected.clone())), 0);
        }
    } else {
        redraw(if child { sub } else { parent });
    }
}
