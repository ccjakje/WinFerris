use super::*;
mod extra;
pub mod service;
mod startup_data;
use std::collections::HashMap;
use windows_sys::Win32::{
    Security::*,
    System::{Registry::*, Services::*, Threading::*},
};
#[derive(Default, Clone)]
pub struct Item {
    pub task: Option<String>,
    pub package: Option<String>,
    pub can_stop: bool,
    pub approval: Option<(String, bool)>,
    pub columns: Vec<String>,
    pub path: String,
}
fn string(s: &[u16]) -> String {
    String::from_utf16_lossy(&s[..s.iter().position(|v| *v == 0).unwrap_or(s.len())])
}
pub(crate) unsafe fn from_ptr(p: *const u16) -> String {
    unsafe {
        if p.is_null() {
            return String::new();
        }
        let mut len = 0;
        while *p.add(len) != 0 {
            len += 1
        }
        String::from_utf16_lossy(std::slice::from_raw_parts(p, len))
    }
}
fn reg(root: HKEY, key: &str, name: &str) -> String {
    unsafe {
        let mut value = [0u16; 2048];
        let mut len = size_of_val(&value) as u32;
        if RegGetValueW(
            root,
            wide(key).as_ptr(),
            wide(name).as_ptr(),
            RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ,
            null_mut(),
            value.as_mut_ptr().cast(),
            &mut len,
        ) == 0
        {
            string(&value)
        } else {
            String::new()
        }
    }
}
fn number(root: HKEY, key: &str, name: &str) -> Option<u32> {
    unsafe {
        let mut data = [0u32; 32];
        let mut len = 128;
        (RegGetValueW(
            root,
            wide(key).as_ptr(),
            wide(name).as_ptr(),
            if key.contains("StartupApproved") {
                RRF_RT_REG_BINARY
            } else {
                RRF_RT_REG_DWORD
            },
            null_mut(),
            data.as_mut_ptr().cast(),
            &mut len,
        ) == 0)
            .then_some(data[0])
    }
}
pub fn bios() -> Option<u32> {
    number(
        HKEY_LOCAL_MACHINE,
        r"SYSTEM\CurrentControlSet\Control\Session Manager\Power",
        "FwPOSTTime",
    )
}
pub fn cpu() -> String {
    reg(
        HKEY_LOCAL_MACHINE,
        r"HARDWARE\DESCRIPTION\System\CentralProcessor\0",
        "ProcessorNameString",
    )
    .trim()
    .to_string()
}
pub fn mhz() -> Option<u32> {
    number(
        HKEY_LOCAL_MACHINE,
        r"HARDWARE\DESCRIPTION\System\CentralProcessor\0",
        "~MHz",
    )
}
pub fn gpu() -> String {
    unsafe {
        let mut d = DISPLAY_DEVICEW {
            cb: size_of::<DISPLAY_DEVICEW>() as u32,
            ..Default::default()
        };
        if EnumDisplayDevicesW(null(), 0, &mut d, 0) != 0 {
            string(&d.DeviceString)
        } else {
            String::new()
        }
    }
}
pub fn topology() -> (u32, u32, [u64; 3]) {
    unsafe {
        let mut len = 0;
        GetLogicalProcessorInformation(null_mut(), &mut len);
        let mut v = vec![
            SYSTEM_LOGICAL_PROCESSOR_INFORMATION::default();
            len as usize / size_of::<SYSTEM_LOGICAL_PROCESSOR_INFORMATION>()
        ];
        let (mut packages, mut cores, mut caches) = (0, 0, [0u64; 3]);
        if GetLogicalProcessorInformation(v.as_mut_ptr(), &mut len) != 0 {
            for x in &v {
                if x.Relationship == RelationProcessorCore {
                    cores += 1
                }
                if x.Relationship == RelationProcessorPackage {
                    packages += 1
                }
                if x.Relationship == RelationCache {
                    let c = x.Anonymous.Cache;
                    if (1..=3).contains(&c.Level) {
                        caches[c.Level as usize - 1] += c.Size as u64
                    }
                }
            }
        }
        (packages, cores, caches)
    }
}
pub fn identity(h: HANDLE) -> (String, String) {
    unsafe {
        let (mut arch, mut native) = (0, 0);
        IsWow64Process2(h, &mut arch, &mut native);
        let machine = match if arch == 0 { native } else { arch } {
            0x8664 => "x64",
            0x014c => "x86",
            0xaa64 => "ARM64",
            _ => "—",
        };
        let mut user = String::new();
        let mut token = null_mut();
        if OpenProcessToken(h, TOKEN_QUERY, &mut token) != 0 {
            let mut bytes = [0usize; 128];
            let mut len = 0;
            if GetTokenInformation(
                token,
                TokenUser,
                bytes.as_mut_ptr().cast(),
                size_of_val(&bytes) as u32,
                &mut len,
            ) != 0
            {
                let sid = (*bytes.as_ptr().cast::<TOKEN_USER>()).User.Sid;
                let (mut name, mut domain) = ([0u16; 256], [0u16; 256]);
                let (mut a, mut b, mut kind) = (256, 256, 0);
                if LookupAccountSidW(
                    null(),
                    sid,
                    name.as_mut_ptr(),
                    &mut a,
                    domain.as_mut_ptr(),
                    &mut b,
                    &mut kind,
                ) != 0
                {
                    user = string(&name)
                }
            }
            CloseHandle(token);
        }
        (user, machine.into())
    }
}
thread_local! {static VERSION:RefCell<HashMap<String,(String,String)>>=RefCell::new(HashMap::new());}
pub fn version(path: &str) -> (String, String) {
    VERSION.with(|cache| {
        if let Some(v) = cache.borrow().get(path) {
            return v.clone();
        }
        let mut result = (String::new(), String::new());
        if !path.starts_with("stock:") && !path.starts_with(r"\\") {
            unsafe {
                let p = wide(path);
                let size = GetFileVersionInfoSizeW(p.as_ptr(), null_mut());
                if (1..=4194304).contains(&size) {
                    let mut data = vec![0u32; (size as usize).div_ceil(4)];
                    if GetFileVersionInfoW(p.as_ptr(), 0, size, data.as_mut_ptr().cast()) != 0 {
                        let mut ptr = null_mut();
                        let mut len = 0;
                        if VerQueryValueW(
                            data.as_ptr().cast(),
                            wide(r"\VarFileInfo\Translation").as_ptr(),
                            &mut ptr,
                            &mut len,
                        ) != 0
                            && len >= 4
                        {
                            let l = ptr.cast::<u16>();
                            let prefix = format!(
                                r"\StringFileInfo\{:04x}{:04x}\",
                                l.read_unaligned(),
                                l.add(1).read_unaligned()
                            );
                            let get = |key: &str| {
                                let mut p = null_mut();
                                let mut n = 0;
                                if VerQueryValueW(
                                    data.as_ptr().cast(),
                                    wide(&(prefix.clone() + key)).as_ptr(),
                                    &mut p,
                                    &mut n,
                                ) != 0
                                    && n > 0
                                {
                                    string(std::slice::from_raw_parts(p.cast(), n as usize))
                                } else {
                                    String::new()
                                }
                            };
                            result = (get("FileDescription"), get("CompanyName"));
                        }
                    }
                }
            }
        }
        cache.borrow_mut().insert(path.into(), result.clone());
        result
    })
}
pub fn services() -> Vec<Item> {
    unsafe {
        let mut rows = vec![];
        let scm = OpenSCManagerW(null(), null(), SC_MANAGER_ENUMERATE_SERVICE);
        if scm.is_null() {
            return rows;
        }
        let mut resume = 0;
        loop {
            let mut buf = vec![0u64; 32768];
            let mut needed = 0;
            let mut count = 0;
            let ok = EnumServicesStatusExW(
                scm,
                SC_ENUM_PROCESS_INFO,
                SERVICE_WIN32,
                SERVICE_STATE_ALL,
                buf.as_mut_ptr().cast(),
                262144,
                &mut needed,
                &mut count,
                &mut resume,
                null(),
            );
            let more = ok == 0 && GetLastError() == ERROR_MORE_DATA;
            for e in std::slice::from_raw_parts(
                buf.as_ptr().cast::<ENUM_SERVICE_STATUS_PROCESSW>(),
                count as usize,
            ) {
                let name = from_ptr(e.lpServiceName);
                let pid = e.ServiceStatusProcess.dwProcessId;
                let state = match e.ServiceStatusProcess.dwCurrentState {
                    SERVICE_RUNNING => "Running",
                    SERVICE_STOPPED => "Stopped",
                    SERVICE_PAUSED => "Paused",
                    SERVICE_START_PENDING => "Starting",
                    SERVICE_STOP_PENDING => "Stopping",
                    _ => "Pending",
                };
                let image = reg(
                    HKEY_LOCAL_MACHINE,
                    &format!(r"SYSTEM\CurrentControlSet\Services\{name}"),
                    "ImagePath",
                );
                let group = image
                    .split_once(" -k ")
                    .and_then(|(_, v)| v.split_whitespace().next())
                    .unwrap_or("");
                rows.push(Item {
                    task: None,
                    package: None,
                    can_stop: e.ServiceStatusProcess.dwControlsAccepted & SERVICE_ACCEPT_STOP != 0,
                    approval: None,
                    columns: vec![
                        name,
                        if pid == 0 {
                            String::new()
                        } else {
                            pid.to_string()
                        },
                        from_ptr(e.lpDisplayName),
                        state.into(),
                        group.into(),
                    ],
                    path: String::new(),
                })
            }
            if !more || count == 0 {
                break;
            }
        }
        CloseServiceHandle(scm);
        rows.sort_by_cached_key(|r| r.columns[0].to_lowercase());
        rows
    }
}
pub fn startup() -> Vec<Item> {
    startup_data::enrich(startup_entries(|_, _, _| {}))
}
fn startup_entries(mut collect: impl FnMut(&str, &str, bool)) -> Vec<Item> {
    unsafe {
        let mut rows = vec![];
        for root in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
            let mut add = |name: String, path: String, group: &str, args: &str| {
                let approval = format!(
                    r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\{group}"
                );
                let approved = |hive| number(hive, &approval, &name).is_none_or(|v| v & 1 == 0);
                let enabled =
                    approved(root) && (root == HKEY_CURRENT_USER || approved(HKEY_CURRENT_USER));
                if enabled {
                    collect(&path, args, group == "StartupFolder");
                }
                let publisher = version(&path).1;
                rows.push(Item {
                    task: None,
                    package: None,
                    can_stop: false,
                    approval: Some((approval, root == HKEY_LOCAL_MACHINE)),
                    columns: vec![
                        name,
                        publisher,
                        if enabled { "Enabled" } else { "Disabled" }.into(),
                        "Not measured".into(),
                    ],
                    path,
                });
            };
            for (run, group) in [
                (r"Software\Microsoft\Windows\CurrentVersion\Run", "Run"),
                (
                    r"Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Run",
                    "Run32",
                ),
            ] {
                let mut key = null_mut();
                if RegOpenKeyExW(root, wide(run).as_ptr(), 0, KEY_QUERY_VALUE, &mut key) != 0 {
                    continue;
                }
                for index in 0..4096 {
                    let mut name = [0u16; 1024];
                    let mut len = 1024;
                    if RegEnumValueW(
                        key,
                        index,
                        name.as_mut_ptr(),
                        &mut len,
                        null(),
                        null_mut(),
                        null_mut(),
                        null_mut(),
                    ) != 0
                    {
                        break;
                    }
                    let name = string(&name);
                    let command = reg(root, run, &name);
                    if command.trim().is_empty() {
                        continue;
                    }
                    let (path, args) = split_run(&command).unwrap_or_default();
                    let path = resolve_run(path).unwrap_or_else(|| "stock:2".into());
                    add(name, path, group, args);
                }
                RegCloseKey(key);
            }
            let dir = known(if root == HKEY_CURRENT_USER {
                &FOLDERID_Startup
            } else {
                &FOLDERID_CommonStartup
            });
            for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
                let name = e.file_name().to_string_lossy().to_string();
                if !name.eq_ignore_ascii_case("desktop.ini") {
                    add(name, e.path().display().to_string(), "StartupFolder", "")
                }
            }
        }
        rows.sort_by_cached_key(|r| (r.columns[2] == "Disabled", r.columns[0].to_lowercase()));
        rows
    }
}

// No current-directory executable lookup. Resolve bare app names through the
// registered App Paths or the system directory, never a user document folder.
fn resolve_run(path: &str) -> Option<String> {
    let p = Path::new(path);
    if p.is_absolute() && !path.starts_with(['\\', '/']) {
        return Some(path.into());
    }
    if p.file_name()?.to_str()? != path || !path.to_ascii_lowercase().ends_with(".exe") {
        return None;
    }
    for root in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
        let registered = reg(
            root,
            &format!(r"Software\Microsoft\Windows\CurrentVersion\App Paths\{path}"),
            "",
        );
        let target = registered.trim_matches('"');
        if startup_target(target, false) && Path::new(target).is_file() {
            return Some(target.to_owned());
        }
    }
    let system = Path::new(&known(&FOLDERID_System)).join(p);
    system.is_file().then(|| system.display().to_string())
}
fn split_run(command: &str) -> Option<(&str, &str)> {
    let command = command.trim();
    if let Some(quoted) = command.strip_prefix('"') {
        let (path, tail) = quoted.split_once('"')?;
        return Some((path, tail.trim_start()));
    }
    let lower = command.to_ascii_lowercase();
    let end = lower
        .match_indices(".exe")
        .map(|(i, _)| i + 4)
        .find(|&i| lower[i..].is_empty() || lower[i..].starts_with(char::is_whitespace))?;
    Some((&command[..end], command[end..].trim_start()))
}
fn startup_target(path: &str, folder: bool) -> bool {
    let p = Path::new(path);
    if !p.is_absolute() || path.starts_with(['\\', '/']) {
        return false;
    }
    let name = p
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase();
    !matches!(
        name.as_str(),
        "winrust.exe"
            | "winrust-setup.exe"
            | "winferris.exe"
            | "winferris-setup.exe"
            | "explorer.exe"
    ) && (name.ends_with(".exe")
        || folder
            && [".lnk", ".url", ".bat", ".cmd", ".com", ".appref-ms"]
                .iter()
                .any(|ext| name.ends_with(ext)))
}
// Require the exact installer policy, a non-elevated token and a fresh logon ID.
// Volatile keys disappear on hive unload. No Run/Startup entries are modified.
fn claim_logon() -> bool {
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let policy = reg(
        HKEY_CURRENT_USER,
        r"Software\Microsoft\Windows\CurrentVersion\Policies\System",
        "Shell",
    );
    if !policy.eq_ignore_ascii_case(&format!("\"{}\" --shell", exe.display())) {
        return false;
    }
    unsafe {
        let mut token = null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return false;
        }
        let mut elevated = TOKEN_ELEVATION::default();
        let mut stats = TOKEN_STATISTICS::default();
        let mut len = 0;
        let ok = GetTokenInformation(
            token,
            TokenElevation,
            (&raw mut elevated).cast(),
            size_of_val(&elevated) as u32,
            &mut len,
        ) != 0
            && elevated.TokenIsElevated == 0
            && GetTokenInformation(
                token,
                TokenStatistics,
                (&raw mut stats).cast(),
                size_of_val(&stats) as u32,
                &mut len,
            ) != 0;
        CloseHandle(token);
        if !ok {
            return false;
        }
        let id = stats.AuthenticationId;
        let key = wide(&format!(
            r"Software\WinRust\Logon-{:x}-{:x}",
            id.HighPart, id.LowPart
        ));
        let mut handle = null_mut();
        let mut disposition = 0;
        if RegCreateKeyExW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            0,
            null(),
            REG_OPTION_VOLATILE,
            KEY_QUERY_VALUE,
            null(),
            &mut handle,
            &mut disposition,
        ) != 0
        {
            return false;
        }
        RegCloseKey(handle);
        disposition == REG_CREATED_NEW_KEY
    }
}
fn run_command(path: &str, args: &str) -> std::process::Command {
    use std::os::windows::process::CommandExt;
    let mut cmd = std::process::Command::new(path);
    cmd.current_dir(known(&FOLDERID_System));
    if !args.is_empty() {
        cmd.raw_arg(args);
    }
    cmd
}
#[test]
fn startup_child() {
    let exe = std::env::current_exe().unwrap();
    let command = format!(r#""{}" --exact inventory::logon_commands"#, exe.display());
    let (path, args) = split_run(&command).unwrap();
    assert!(startup_target(path, false));
    let out = run_command(path, args).output().unwrap();
    assert!(out.status.success());
    assert!(String::from_utf8_lossy(&out.stdout).contains("1 passed"));
}
pub fn logon() {
    use std::collections::HashSet;
    if unsafe { GetSystemMetrics(SM_CLEANBOOT) } != 0 || !claim_logon() {
        return;
    }
    std::thread::spawn(|| unsafe {
        if CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32) < 0 {
            return;
        }
        let mut seen = HashSet::new();
        let mut failed = 0;
        startup_entries(|path, args, folder| {
            if !startup_target(path, folder)
                || !seen.insert((path.to_lowercase(), args.to_owned()))
                || !Path::new(path).is_file()
            {
                return;
            }
            if folder {
                let result = ShellExecuteW(
                    null_mut(),
                    wide("open").as_ptr(),
                    wide(path).as_ptr(),
                    null(),
                    null(),
                    SW_SHOWNORMAL,
                );
                if result as usize <= 32 {
                    failed += 1;
                }
            } else if run_command(path, args).spawn().is_err() {
                failed += 1;
            }
        });
        if failed > 0 {
            let owner = FindWindowW(
                wide("WinFerris.Desktop.v1").as_ptr(),
                wide("WinFerris Dock").as_ptr(),
            );
            if !owner.is_null() {
                PostMessageW(owner, WM_APP + 12, failed, 0);
            }
        }
        CoUninitialize();
    });
}
#[test]
fn logon_commands() {
    assert!(resolve_run("cmd.exe").is_some_and(|p| Path::new(&p).is_absolute()));
    assert!(resolve_run(r"relative\notepad.exe").is_none());
    assert!(startup_target(r"C:\Startup\Sample.cmd", true));
    assert!(!startup_target(r"C:\Startup\Sample.cmd", false));
    assert_eq!(
        split_run(r#""C:\App Data\test.exe" --flag "hi there""#),
        Some((r"C:\App Data\test.exe", r#"--flag "hi there""#))
    );
    assert_eq!(
        split_run(r"C:\Program Files\test.EXE -i"),
        Some((r"C:\Program Files\test.EXE", "-i"))
    );
    assert_eq!(split_run(r#""broken.exe"#), None);
    assert!(startup_target(r"C:\Stuff\App.lnk", true));
    for path in [
        r"relative.exe",
        r"\\server\app.exe",
        r"C:\WinFerris.exe",
        r"C:\Windows\explorer.exe",
        r"C:\Stuff\App.lnk",
    ] {
        assert!(!startup_target(path, false));
    }
}

impl Item {
    pub fn key(&self) -> String {
        if let Some(task) = &self.task {
            return format!("task:{task}");
        }
        if self.columns.get(4).is_some_and(|x| x == "Service") {
            return format!("service:{}", self.columns[0]);
        }
        if let Some(key) = &self.package {
            return key.clone();
        }
        match &self.approval {
            Some((group, machine)) => format!("{machine}:{group}:{}", self.columns[0]),
            None => self.columns[0].clone(),
        }
    }
    pub fn set_enabled(&self, enable: bool) -> Result<(), String> {
        if let Some(path) = &self.task {
            return extra::toggle(path, enable);
        }
        if let Some(key) = &self.package {
            return startup_data::toggle(key, enable);
        }
        let (key, machine) = self.approval.as_ref().ok_or("Not a startup item")?;
        let name = &self.columns[0];
        let machine_off =
            *machine && number(HKEY_LOCAL_MACHINE, key, name).is_some_and(|v| v & 1 != 0);
        if machine_off && enable {
            return Err(
                "This entry is disabled for all users. An administrator must enable it in Windows."
                    .into(),
            );
        }
        if *machine
            && startup_entries(|_, _, _| {}).iter().any(|r| {
                r.approval.as_ref().is_some_and(|(k, m)| !m && k == key)
                    && r.columns[0].eq_ignore_ascii_case(name)
            })
        {
            return Err(
                "A user entry has the same name. Change it in Windows Startup settings.".into(),
            );
        }
        write_approval(key, name, enable)
    }
}
fn write_approval(key: &str, name: &str, enable: bool) -> Result<(), String> {
    let mut data = [0u8; 12];
    data[0] = if enable { 2 } else { 3 };
    unsafe {
        if !enable {
            let mut time = FILETIME::default();
            GetSystemTimeAsFileTime(&mut time);
            data[4..8].copy_from_slice(&time.dwLowDateTime.to_le_bytes());
            data[8..].copy_from_slice(&time.dwHighDateTime.to_le_bytes());
        }
        let status = RegSetKeyValueW(
            HKEY_CURRENT_USER,
            wide(key).as_ptr(),
            wide(name).as_ptr(),
            REG_BINARY,
            data.as_ptr().cast(),
            12,
        );
        if status != 0 {
            return Err(std::io::Error::from_raw_os_error(status as i32).to_string());
        }
    }
    Ok(())
}
#[test]
#[ignore = "writes an isolated temporary HKCU test value"]
fn approval_roundtrip() {
    let key = format!(
        r"Software\WinFerrisTestStartupApproved{}",
        std::process::id()
    );
    assert!(number(HKEY_CURRENT_USER, &key, "test").is_none());
    for enable in [false, true] {
        write_approval(&key, "test", enable).unwrap();
        assert_eq!(
            number(HKEY_CURRENT_USER, &key, "test"),
            Some(if enable { 2 } else { 3 })
        );
    }
    unsafe {
        assert_eq!(RegDeleteKeyW(HKEY_CURRENT_USER, wide(&key).as_ptr()), 0);
    }
}

pub fn driver() -> (String, String) {
    unsafe {
        let mut d = DISPLAY_DEVICEW {
            cb: size_of::<DISPLAY_DEVICEW>() as u32,
            ..Default::default()
        };
        if EnumDisplayDevicesW(null(), 0, &mut d, 0) != 0 {
            let k = string(&d.DeviceKey);
            if let Some(key) = k
                .get(18..)
                .filter(|_| k.to_ascii_lowercase().starts_with("\\registry\\machine\\"))
            {
                return (
                    reg(HKEY_LOCAL_MACHINE, key, "DriverVersion"),
                    reg(HKEY_LOCAL_MACHINE, key, "DriverDate"),
                );
            }
        }
        Default::default()
    }
}
