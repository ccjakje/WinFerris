use super::*;
use std::time::{Duration, Instant};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operation {
    Start,
    Stop,
    Restart,
}
impl Operation {
    pub fn label(self) -> &'static str {
        match self {
            Self::Start => "Start",
            Self::Stop => "Stop",
            Self::Restart => "Restart",
        }
    }
    pub fn glyph(self) -> &'static str {
        match self {
            Self::Start => "\u{e768}",
            Self::Stop => "\u{e71a}",
            Self::Restart => "\u{e72c}",
        }
    }
    pub fn allowed(self, item: &Item) -> bool {
        match item.columns.get(3).map(String::as_str) {
            Some("Stopped") => self == Self::Start,
            Some("Running" | "Paused") => self != Self::Start && item.can_stop,
            _ => false,
        }
    }
}
pub const OPS: [Operation; 3] = [Operation::Start, Operation::Stop, Operation::Restart];
struct Handle(SC_HANDLE);
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            CloseServiceHandle(self.0);
        }
    }
}
impl Handle {
    fn new(raw: SC_HANDLE) -> std::io::Result<Self> {
        if raw.is_null() {
            Err(std::io::Error::last_os_error())
        } else {
            Ok(Self(raw))
        }
    }
    fn status(&self) -> std::io::Result<SERVICE_STATUS> {
        let mut status = SERVICE_STATUS::default();
        if unsafe { QueryServiceStatus(self.0, &mut status) } == 0 {
            return Err(std::io::Error::last_os_error());
        }
        Ok(status)
    }
    fn wait(&self, goal: u32) -> std::io::Result<()> {
        let start = Instant::now();
        loop {
            let s = self.status()?;
            if s.dwCurrentState == goal {
                return Ok(());
            }
            if goal == SERVICE_RUNNING && s.dwCurrentState == SERVICE_STOPPED {
                if s.dwWin32ExitCode != 0 {
                    return Err(std::io::Error::from_raw_os_error(s.dwWin32ExitCode as i32));
                }
                return Err(std::io::Error::other("The service stopped after starting."));
            }
            if start.elapsed() > Duration::from_secs(30) {
                return Err(std::io::ErrorKind::TimedOut.into());
            }
            std::thread::sleep(Duration::from_millis(180));
        }
    }
}
fn execute(name: &str, op: Operation) -> std::io::Result<()> {
    unsafe {
        let scm = Handle::new(OpenSCManagerW(null(), null(), SC_MANAGER_CONNECT))?;
        let mut rights = SERVICE_QUERY_STATUS;
        if op != Operation::Stop {
            rights |= SERVICE_START;
        }
        if op != Operation::Start {
            rights |= SERVICE_STOP;
        }
        // Acquire both rights before stopping as part of a restart.
        let service = Handle::new(OpenServiceW(scm.0, wide(name).as_ptr(), rights))?;
        let mut status = service.status()?;
        if op != Operation::Start {
            if !matches!(status.dwCurrentState, SERVICE_RUNNING | SERVICE_PAUSED)
                || status.dwControlsAccepted & SERVICE_ACCEPT_STOP == 0
            {
                return Err(std::io::Error::other("The service no longer accepts Stop."));
            }
            if ControlService(service.0, SERVICE_CONTROL_STOP, &mut status) == 0 {
                return Err(std::io::Error::last_os_error());
            }
            service.wait(SERVICE_STOPPED)?;
        }
        if op != Operation::Stop {
            if service.status()?.dwCurrentState != SERVICE_STOPPED {
                return Err(std::io::Error::other("The service is no longer stopped."));
            }
            if StartServiceW(service.0, 0, null()) == 0 {
                return Err(std::io::Error::last_os_error());
            }
            service.wait(SERVICE_RUNNING)?;
        }
    }
    Ok(())
}
fn confirm(owner: HWND, name: &str, op: Operation) -> bool {
    unsafe {
        MessageBoxW(
            owner,
            wide(&format!(
                "{} service {name}?\n\nWindows may request administrator permission.",
                op.label()
            ))
            .as_ptr(),
            wide("WinFerris Task Manager").as_ptr(),
            MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2,
        ) == IDYES
    }
}
fn valid(name: &str) -> bool {
    !name.is_empty()
        && name.encode_utf16().count() <= 256
        && !name.contains(['"', '\\', '/'])
        && !name.chars().any(char::is_control)
}
pub fn request(owner: HWND, name: String, op: Operation) {
    if !valid(&name) || !confirm(owner, &name, op) {
        return;
    }
    let hwnd = owner as usize;
    std::thread::spawn(move || unsafe {
        let owner = hwnd as HWND;
        if let Err(e) = execute(&name, op) {
            if e.raw_os_error() == Some(ERROR_ACCESS_DENIED as i32) {
                let Ok(exe) = std::env::current_exe() else {
                    return;
                };
                let args = format!("--service-action {} \"{name}\"", op.label());
                let exe = wide(&exe.to_string_lossy());
                let args = wide(&args);
                let mut info = SHELLEXECUTEINFOW {
                    cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
                    fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
                    hwnd: owner,
                    lpVerb: windows_sys::w!("runas"),
                    lpFile: exe.as_ptr(),
                    lpParameters: args.as_ptr(),
                    nShow: SW_HIDE,
                    ..Default::default()
                };
                if ShellExecuteExW(&mut info) == 0 {
                    filemenu::error(owner, "Windows did not grant service management access.");
                } else if !info.hProcess.is_null() {
                    // Refresh even a paused Services view after the helper finishes.
                    WaitForSingleObject(info.hProcess, 75000);
                    CloseHandle(info.hProcess);
                }
            } else {
                filemenu::error(owner, &format!("{} {name}: {e}", op.label()));
            }
        }
        PostMessageW(owner, WM_APP + 14, 0, 0);
    });
}
pub fn helper() {
    let args: Vec<_> = std::env::args().skip(2).collect();
    if let [verb, name] = args.as_slice()
        && valid(name)
        && let Some(op) = OPS.into_iter().find(|op| op.label() == verb)
        && let Err(e) = execute(name, op)
    {
        filemenu::error(null_mut(), &format!("{} {name}: {e}", op.label()));
    }
}
#[test]
fn permissions_by_status() {
    let mut row = Item {
        columns: vec![String::new(); 4],
        ..Default::default()
    };
    for (status, can_stop, expected) in [
        ("Stopped", false, [true, false, false]),
        ("Running", true, [false, true, true]),
        ("Running", false, [false; 3]),
        ("Starting", false, [false; 3]),
    ] {
        row.columns[3] = status.into();
        row.can_stop = can_stop;
        assert_eq!(OPS.map(|op| op.allowed(&row)), expected);
    }
    assert!(valid("service name_21"));
    assert!(!valid("test\" arg"));
}
