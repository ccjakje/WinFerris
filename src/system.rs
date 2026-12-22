use super::*;
use windows::Win32::{
    Media::Audio::{Endpoints::IAudioEndpointVolume, *},
    System::Com::{CLSCTX_ALL, CoCreateInstance},
};
pub fn volume(set: Option<f32>) -> Option<i32> {
    unsafe {
        let e: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
        let device = e.GetDefaultAudioEndpoint(eRender, eMultimedia).ok()?;
        let v: IAudioEndpointVolume = device.Activate(CLSCTX_ALL, None).ok()?;
        if let Some(level) = set {
            v.SetMasterVolumeLevelScalar(level.clamp(0., 1.), null())
                .ok()?;
        }
        Some((v.GetMasterVolumeLevelScalar().ok()? * 100.).round() as i32)
    }
}
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
pub fn known(id: &windows_sys::core::GUID) -> String {
    unsafe {
        let mut p = null_mut();
        if SHGetKnownFolderPath(id, 0, null_mut(), &mut p) < 0 {
            return String::new();
        }
        let mut n = 0;
        while *p.add(n) != 0 {
            n += 1;
        }
        let s = String::from_utf16_lossy(std::slice::from_raw_parts(p, n));
        CoTaskMemFree(p.cast());
        s
    }
}
pub fn folder_target(path: &str) -> Option<String> {
    if path.is_empty() || path.starts_with("shell:") {
        return None;
    }
    let path = if Path::new(path)
        .extension()
        .is_some_and(|x| x.eq_ignore_ascii_case("lnk"))
    {
        dock::target(path)?
    } else {
        path.to_owned()
    };
    Path::new(&path).is_dir().then_some(path)
}
pub fn launch(path: &str, dir: Option<&str>) {
    unsafe {
        let d = wide(dir.unwrap_or(""));
        if path.is_empty()
            || ShellExecuteW(
                null_mut(),
                null(),
                wide(path).as_ptr(),
                null(),
                if dir.is_some() { d.as_ptr() } else { null() },
                SW_SHOWNORMAL,
            ) as usize
                <= 32
        {
            MessageBoxW(
                null_mut(),
                wide(&format!("Could not open {path}")).as_ptr(),
                wide("WinFerris").as_ptr(),
                MB_ICONWARNING,
            );
        }
    }
}
pub fn copy_path(h: HWND, s: &str) {
    unsafe {
        let data = wide(s);
        if OpenClipboard(h) == 0 {
            return;
        }
        let mem = GlobalAlloc(GMEM_MOVEABLE, data.len() * 2);
        if !mem.is_null() {
            let p = GlobalLock(mem);
            if !p.is_null() {
                std::ptr::copy_nonoverlapping(data.as_ptr(), p.cast(), data.len());
                GlobalUnlock(mem);
                if EmptyClipboard() != 0 && !SetClipboardData(13, mem).is_null() {
                    CloseClipboard();
                    return;
                }
            }
            GlobalFree(mem);
        }
        CloseClipboard();
    }
}
pub fn apps() -> Vec<(String, String)> {
    fn scan(dir: &Path, out: &mut Vec<(String, String)>, depth: u8) {
        if depth > 8 {
            return;
        }
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = e.path();
            if e.file_type().is_ok_and(|t| t.is_dir()) {
                scan(&path, out, depth + 1)
            } else if path
                .extension()
                .is_some_and(|x| x.eq_ignore_ascii_case("lnk"))
            {
                out.push((
                    path.file_stem()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into(),
                    path.display().to_string(),
                ));
            }
        }
    }
    let mut out = vec![];
    for id in [FOLDERID_Programs, FOLDERID_CommonPrograms] {
        scan(Path::new(&known(&id)), &mut out, 0)
    }
    out.sort_by_key(|a| a.0.to_lowercase());
    out.dedup_by(|a, b| a.0 == b.0);
    out
}
pub fn terminal() -> String {
    Path::new(&known(&FOLDERID_LocalAppData))
        .join(r"Microsoft\WindowsApps\wt.exe")
        .display()
        .to_string()
}
pub fn drives() -> Vec<(String, String, u64, u64)> {
    unsafe {
        let mut list = vec![];
        for ch in 'A'..='Z' {
            let path = format!("{ch}:\\");
            let p = wide(&path);
            if GetDriveTypeW(p.as_ptr()) != 3 {
                continue;
            }
            let (mut free, mut total) = (0, 0);
            if GetDiskFreeSpaceExW(p.as_ptr(), &mut free, &mut total, null_mut()) == 0 {
                continue;
            }
            let mut name = [0u16; 261];
            GetVolumeInformationW(
                p.as_ptr(),
                name.as_mut_ptr(),
                261,
                null_mut(),
                null_mut(),
                null_mut(),
                null_mut(),
                0,
            );
            let label = String::from_utf16_lossy(&name);
            list.push((
                path,
                format!("{} ({ch}:)", label.trim_matches('\0')),
                free,
                total,
            ));
        }
        list
    }
}
pub fn list(path: &str) -> Result<Vec<(String, String, bool)>, std::io::Error> {
    let mut v = vec![];
    for e in std::fs::read_dir(path)?.flatten() {
        let Ok(name) = e.file_name().into_string() else {
            continue;
        };
        v.push((
            name,
            e.path().display().to_string(),
            e.file_type().is_ok_and(|t| t.is_dir()),
        ));
    }
    v.sort_by_cached_key(|e| (!e.2, e.0.to_lowercase()));
    Ok(v)
}
pub fn clock() -> (String, String) {
    unsafe {
        let mut t = SYSTEMTIME::default();
        GetLocalTime(&mut t);
        (
            format!("{:02}:{:02}", t.wHour, t.wMinute),
            format!("{}-{:02}-{:02}", t.wYear, t.wMonth, t.wDay),
        )
    }
}

pub fn folder_name(dir: &str) -> String {
    if dir.is_empty() {
        return "This PC".into();
    }
    let mut info = SHFILEINFOW::default();
    if unsafe {
        SHGetFileInfoW(
            wide(dir).as_ptr(),
            0,
            &mut info,
            size_of::<SHFILEINFOW>() as u32,
            SHGFI_DISPLAYNAME,
        )
    } != 0
    {
        let buf = info.szDisplayName;
        let n = buf.iter().position(|v| *v == 0).unwrap_or(buf.len());
        if n > 0 {
            return String::from_utf16_lossy(&buf[..n]);
        }
    }
    Path::new(dir)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(dir)
        .into()
}
pub fn without_frame_paint<T>(h: HWND, update: impl FnOnce() -> T) -> T {
    unsafe {
        // Re-enabling redraw on a hidden window would also make it visible.
        if IsWindowVisible(h) == 0 {
            return update();
        }
        SendMessageW(h, WM_SETREDRAW, 0, 0);
        let result = update();
        SendMessageW(h, WM_SETREDRAW, 1, 0);
        result
    }
}

pub fn folder_caption(h: HWND, info: Option<(&str, &str)>) {
    let icons = [(ICON_SMALL, true), (ICON_BIG, false)].map(|(kind, small)| {
        (
            kind,
            info.map_or(null_mut(), |(_, path)| icon_handle(path, small)),
        )
    });
    without_frame_paint(h, || unsafe {
        if let Some((title, _)) = info {
            SetWindowTextW(h, wide(title).as_ptr());
        }
        for (kind, icon) in icons {
            let old = SendMessageW(h, WM_SETICON, kind as usize, icon as isize) as HICON;
            if !old.is_null() && old != icon {
                DestroyIcon(old);
            }
        }
    });
}

pub fn icon_handle(path: &str, small: bool) -> HICON {
    unsafe {
        if path == "shell:Downloads" {
            let mut icon = null_mut();
            let dll = wide(&format!(r"{}\imageres.dll", known(&FOLDERID_System)));
            let (large, little) = if small {
                (null_mut(), &raw mut icon)
            } else {
                (&raw mut icon, null_mut())
            };
            ExtractIconExW(dll.as_ptr(), -184, large, little, 1);
            if !icon.is_null() {
                return icon;
            }
        }
        if let Some(id) = path.strip_prefix("tray:") {
            return tray::copy(id.parse().unwrap_or_default());
        }
        if let Some(id) = path.strip_prefix("stock:") {
            let mut info = SHSTOCKICONINFO {
                cbSize: size_of::<SHSTOCKICONINFO>() as u32,
                ..Default::default()
            };
            SHGetStockIconInfo(
                id.parse().unwrap_or(SIID_APPLICATION),
                SHGSI_ICON | if small { SHGSI_SMALLICON } else { 0 },
                &mut info,
            );
            return info.hIcon;
        }
        let mut info = SHFILEINFOW::default();
        let mut pidl = null_mut();
        let text = wide(path);
        let mut flags = SHGFI_ICON | if small { SHGFI_SMALLICON } else { 0 };
        let ptr = if path.starts_with("shell:") {
            if SHParseDisplayName(text.as_ptr(), null_mut(), &mut pidl, 0, null_mut()) < 0 {
                return null_mut();
            }
            flags |= SHGFI_PIDL;
            pidl.cast()
        } else {
            text.as_ptr()
        };
        let result = SHGetFileInfoW(
            ptr,
            0,
            &mut info,
            size_of::<SHFILEINFOW>() as u32,
            flags | SHGFI_SYSICONINDEX,
        );
        if !small
            && result != 0
            && let Ok(list) = windows::Win32::UI::Shell::SHGetImageList::<
                windows::Win32::UI::Controls::IImageList,
            >(SHIL_EXTRALARGE as i32)
            && let Ok(icon) = list.GetIcon(info.iIcon, 1)
            && !icon.0.is_null()
        {
            if !info.hIcon.is_null() {
                DestroyIcon(info.hIcon);
            }
            info.hIcon = icon.0;
        }
        if !pidl.is_null() {
            CoTaskMemFree(pidl.cast());
        }
        info.hIcon
    }
}
#[derive(Clone, PartialEq)]
pub struct Pin {
    pub name: String,
    pub target: String,
    pub icon: String,
}

impl Pin {
    pub fn new(name: String, target: String) -> Self {
        let settings = target
            .to_lowercase()
            .contains("windows.immersivecontrolpanel_");
        let icon = if settings {
            let file = Path::new(&known(&FOLDERID_Windows))
                .join(r"ImmersiveControlPanel\images\logo.targetsize-48_altform-unplated.png");
            if file.is_file() {
                format!("asset:{}", file.display())
            } else {
                target.clone()
            }
        } else if is_explorer(&target) {
            format!(r"{}\explorer.exe", known(&FOLDERID_Windows))
        } else {
            target.clone()
        };
        Self {
            name,
            icon,
            target: if settings {
                "ms-settings:".into()
            } else {
                target
            },
        }
    }
    pub fn action(&self) -> Action {
        if is_explorer(&self.target) {
            Action::Files
        } else {
            Action::Run(self.target.clone())
        }
    }
}
pub fn is_explorer(target: &str) -> bool {
    target.eq_ignore_ascii_case(r"shell:AppsFolder\Microsoft.Windows.Explorer")
        || Path::new(target).file_name().is_some_and(|s| {
            s.eq_ignore_ascii_case("File Explorer.lnk")
                || s.eq_ignore_ascii_case("Windows Explorer.lnk")
        })
}
pub fn task_order() -> Vec<u8> {
    unsafe {
        use windows_sys::Win32::System::Registry::*;
        let key = wide(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Taskband");
        let name = wide("Favorites");
        let mut size = 0;
        let read = |buf, len| {
            RegGetValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                name.as_ptr(),
                RRF_RT_REG_BINARY,
                null_mut(),
                buf,
                len,
            )
        };
        if read(null_mut(), &mut size) != 0 || size > 1024 * 1024 {
            return vec![];
        }
        let mut bytes = vec![0u8; size as usize];
        if read(bytes.as_mut_ptr().cast(), &mut size) != 0 {
            return vec![];
        }
        bytes
    }
}
fn position(bytes: &[u8], name: &str) -> usize {
    let pattern: Vec<_> = name.encode_utf16().flat_map(u16::to_le_bytes).collect();
    if pattern.is_empty() {
        return usize::MAX;
    }
    bytes
        .windows(pattern.len())
        .position(|v| v == pattern)
        .unwrap_or(usize::MAX)
}
pub fn taskbar() -> Vec<Pin> {
    let path = Path::new(&known(&FOLDERID_RoamingAppData))
        .join(r"Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar");
    let names = task_order();
    let mut items = Vec::new();
    for file in std::fs::read_dir(path).into_iter().flatten().flatten() {
        let path = file.path();
        if !path
            .extension()
            .is_some_and(|s| s.eq_ignore_ascii_case("lnk"))
        {
            continue;
        }
        let label = path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        items.push(Pin::new(label, path.display().to_string()));
    }
    items.sort_by_cached_key(|p| (position(&names, &p.name), p.name.to_lowercase()));
    items
}
pub struct StartLayout {
    pub icons: std::collections::HashMap<String, String>,
    pub pins: Vec<Pin>,
    pub apps: Vec<(String, String)>,
}
pub fn start_pins(offline: bool) -> Option<StartLayout> {
    let path = Path::new(&known(&FOLDERID_LocalAppData))
        .join("WinFerris")
        .join("start-layout.tsv");
    if offline {
        return Some(parse_layout(
            &std::fs::read_to_string(path)
                .or_else(|_| {
                    std::fs::read_to_string(
                        Path::new(&known(&FOLDERID_LocalAppData))
                            .join("WinRust")
                            .join("start-layout.tsv"),
                    )
                })
                .unwrap_or_default(),
            apps(),
        ));
    }
    use std::os::windows::process::CommandExt;
    let ps = Path::new(&known(&FOLDERID_System)).join(r"WindowsPowerShell\v1.0\powershell.exe");
    let output = std::process::Command::new(ps)
        .creation_flags(0x08000000)
        .args([
            "-NoLogo",
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            include_str!("start-layout.ps1"),
        ])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8(output.stdout).ok()?;
    if let Some(parent) = path.parent()
        && std::fs::create_dir_all(parent).is_ok()
    {
        let _ = std::fs::write(path, &text);
    }
    Some(parse_layout(&text, apps()))
}

fn parse_layout(text: &str, mut apps: Vec<(String, String)>) -> StartLayout {
    let mut pins = Vec::new();
    let mut icons = std::collections::HashMap::new();
    for line in text.lines() {
        let fields: Vec<_> = line.split('\t').collect();
        match fields.as_slice() {
            ["icon", id, asset, exe]
                if id.starts_with(r"shell:AppsFolder\")
                    && asset.ends_with(".png")
                    && Path::new(asset).is_file() =>
            {
                icons.insert(id.to_lowercase(), format!("asset:{asset}"));
                if exe.to_lowercase().ends_with(".exe") {
                    icons.insert(exe.to_lowercase(), format!("asset:{asset}"));
                }
            }
            ["app", name, path] if path.starts_with(r"shell:AppsFolder\") => {
                apps.push((name.to_string(), path.to_string()));
            }
            [name, path]
                if path.starts_with(r"shell:AppsFolder\")
                    || Path::new(path)
                        .extension()
                        .is_some_and(|e| e.eq_ignore_ascii_case("lnk")) =>
            {
                pins.push(Pin::new(name.to_string(), path.to_string()));
            }
            _ => {}
        }
    }
    apps.sort_by_cached_key(|a| a.0.to_lowercase());
    apps.dedup_by(|a, b| a.0.eq_ignore_ascii_case(&b.0));
    apps.insert(0, ("WinFerris Task Manager".into(), manager::executable()));
    StartLayout { pins, apps, icons }
}
thread_local! {pub(crate) static CONTEXT:RefCell<Option<windows::Win32::UI::Shell::IContextMenu>>=const{RefCell::new(None)};}
pub fn menu_event(msg: u32, w: WPARAM, l: LPARAM) -> Option<isize> {
    use windows::{
        Win32::{
            Foundation as win,
            UI::Shell::{IContextMenu2, IContextMenu3},
        },
        core::Interface,
    };
    let menu = CONTEXT.with(|c| c.borrow().clone())?;
    unsafe {
        if let Ok(v) = menu.cast::<IContextMenu3>() {
            let mut r = win::LRESULT(0);
            v.HandleMenuMsg2(msg, win::WPARAM(w), win::LPARAM(l), Some(&mut r))
                .ok()?;
            Some(r.0)
        } else {
            menu.cast::<IContextMenu2>()
                .ok()?
                .HandleMenuMsg(msg, win::WPARAM(w), win::LPARAM(l))
                .ok()?;
            Some(0)
        }
    }
}
pub fn muted() -> bool {
    unsafe {
        let Ok(e): windows::core::Result<IMMDeviceEnumerator> =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
        else {
            return false;
        };
        let Ok(device) = e.GetDefaultAudioEndpoint(eRender, eMultimedia) else {
            return false;
        };
        let Ok(v): windows::core::Result<IAudioEndpointVolume> = device.Activate(CLSCTX_ALL, None)
        else {
            return false;
        };
        v.GetMute().is_ok_and(|b| b.as_bool())
    }
}

#[cfg(test)]
mod pin_tests {
    use super::*;
    #[test]
    fn separate_pins_and_apps() {
        let result = parse_layout(
            "B\tB.lnk\r\nA\tA.lnk\nbad\tfile.exe\napp\tC\tshell:AppsFolder\\C!App\n",
            vec![],
        );
        assert_eq!(
            result
                .pins
                .iter()
                .map(|p| p.name.as_str())
                .collect::<Vec<_>>(),
            ["B", "A"]
        );
        assert_eq!(result.apps[1].0, "C");
    }
    #[test]
    fn unaligned_order() {
        let mut b = vec![0];
        b.extend("First".encode_utf16().flat_map(u16::to_le_bytes));
        assert_eq!(position(&b, "First"), 1);
        assert_eq!(position(&b, "Absent"), usize::MAX)
    }
    #[test]
    fn explorer_link() {
        assert!(is_explorer(r"C:\test\File Explorer.lnk"));
        assert!(!is_explorer(r"C:\test\Other.lnk"))
    }
}

#[test]
fn downloads_icon() {
    for small in [true, false] {
        let icon = icon_handle("shell:Downloads", small);
        assert!(!icon.is_null());
        unsafe {
            DestroyIcon(icon);
        }
    }
}
