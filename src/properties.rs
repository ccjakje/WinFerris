use super::*;
use std::{
    os::windows::fs::MetadataExt,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
};
#[derive(Default)]
pub struct Details {
    path: String,
    rows: Vec<(&'static str, String)>,
    result: Option<mpsc::Receiver<(String, String)>>,
    cancel: Arc<AtomicBool>,
}
fn size(n: u64) -> String {
    if n < 1024 {
        return format!("{n} bytes");
    }
    let group = ((63 - n.leading_zeros()) / 10).min(4);
    format!(
        "{:.2} {} ({n} bytes)",
        n as f64 / (1u64 << (10 * group)) as f64,
        ["bytes", "KB", "MB", "GB", "TB"][group as usize]
    )
}
fn date(t: u64) -> String {
    unsafe {
        let ft = FILETIME {
            dwHighDateTime: (t >> 32) as u32,
            dwLowDateTime: t as u32,
        };
        let mut local = FILETIME::default();
        let mut st = SYSTEMTIME::default();
        if FileTimeToLocalFileTime(&ft, &mut local) == 0
            || windows_sys::Win32::System::Time::FileTimeToSystemTime(&local, &mut st) == 0
        {
            return "—".into();
        }
        format!(
            "{:04}-{:02}-{:02}   {:02}:{:02}:{:02}",
            st.wYear, st.wMonth, st.wDay, st.wHour, st.wMinute, st.wSecond
        )
    }
}
fn count(root: PathBuf, cancel: &AtomicBool) -> Option<(String, String)> {
    let mut stack = vec![root];
    let (mut bytes, mut files, mut dirs, mut partial) = (0u64, 0, 0, false);
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(dir) else {
            partial = true;
            continue;
        };
        for item in entries {
            if cancel.load(Ordering::Relaxed) {
                return None;
            }
            let Ok(e) = item else {
                partial = true;
                continue;
            };
            let Ok(m) = e.metadata() else {
                partial = true;
                continue;
            };
            if m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
                partial = true;
                continue;
            }
            if m.is_dir() {
                dirs += 1;
                stack.push(e.path())
            } else {
                files += 1;
                bytes = bytes.saturating_add(m.len());
            }
        }
    }
    Some((
        size(bytes),
        format!(
            "{files} files, {dirs} folders{}",
            if partial { " (partial)" } else { "" }
        ),
    ))
}
pub fn open(path: String) {
    let h = state(|s| s.win[PROPERTIES]);
    let target = PathBuf::from(&path);
    let Ok(meta) = std::fs::metadata(&target) else {
        native_path(h, &path);
        return;
    };
    let mut d = Details {
        path,
        ..Default::default()
    };
    let kind = if meta.is_dir() {
        "File folder".to_string()
    } else {
        target
            .extension()
            .map(|e| format!("{} file", e.to_string_lossy().to_uppercase()))
            .unwrap_or("File".into())
    };
    let attrs = meta.file_attributes();
    let mut flags = Vec::new();
    for (bit, name) in [
        (FILE_ATTRIBUTE_READONLY, "Read-only"),
        (FILE_ATTRIBUTE_HIDDEN, "Hidden"),
        (FILE_ATTRIBUTE_ARCHIVE, "Archive"),
        (FILE_ATTRIBUTE_SYSTEM, "System"),
    ] {
        if attrs & bit != 0 {
            flags.push(name)
        }
    }
    d.rows = vec![
        ("Type", kind),
        (
            "Location",
            target.parent().unwrap_or(&target).display().to_string(),
        ),
        ("Size", size(meta.len())),
        ("Created", date(meta.creation_time())),
        ("Modified", date(meta.last_write_time())),
        ("Accessed", date(meta.last_access_time())),
        (
            "Attributes",
            if flags.is_empty() {
                "Normal".into()
            } else {
                flags.join(", ")
            },
        ),
    ];
    if meta.is_dir() {
        d.rows[2].1 = "Calculating…".into();
        d.rows.insert(3, ("Contains", "Calculating…".into()));
        let (tx, rx) = mpsc::channel();
        d.result = Some(rx);
        let cancel = d.cancel.clone();
        std::thread::spawn(move || {
            if let Some(value) = count(target, &cancel) {
                let _ = tx.send(value);
            }
        });
    }
    state(|s| {
        s.details.stop();
        s.details = d;
    });
    let r = layout_on(pointer_area())[PROPERTIES];
    unsafe {
        SetWindowPos(h, HWND_TOP, r.0, r.1, r.2, r.3, SWP_SHOWWINDOW);
        SetForegroundWindow(h);
        SetTimer(h, 38, 100, None);
        redraw(h);
    }
}
fn native_path(h: HWND, p: &str) {
    unsafe {
        if SHObjectProperties(h, SHOP_FILEPATH as u32, wide(p).as_ptr(), null()) == 0 {
            filemenu::error(h, "Windows could not open the property sheet.");
        }
    }
}
pub fn native(h: HWND) {
    native_path(h, &state(|s| s.details.path.clone()));
}
impl Details {
    pub fn stop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
        self.result = None;
    }
    pub fn poll(&mut self) -> bool {
        if let Some(rx) = &self.result {
            match rx.try_recv() {
                Ok((size, n)) => {
                    self.rows[2].1 = size;
                    self.rows[3].1 = n;
                }
                Err(mpsc::TryRecvError::Empty) => return false,
                Err(_) => {
                    self.rows[2].1 = "Unavailable".into();
                    self.rows[3].1 = "Unavailable".into();
                }
            }
            self.result = None;
        }
        true
    }
    pub fn draw(&self, c: &mut Canvas) {
        use Action::*;
        let w = c.w;
        c.text(R(18, 3, w - 72, 34), "Properties", 13, WHITE, false);
        c.hit(R(w - 45, 5, 34, 32), CloseProps);
        c.fill(R(w - 34, 15, 12, 12), 0xff605c, 6);
        c.icon(21, 54, 38, &self.path);
        let title = Path::new(&self.path)
            .file_name()
            .and_then(|x| x.to_str())
            .unwrap_or(&self.path);
        c.text(R(76, 45, w - 98, 31), title, 18, WHITE, false);
        c.text(R(76, 76, w - 98, 20), "General", 12, DIM, false);
        c.fill(R(20, 110, w - 40, 1), LINE, 0);
        for (i, (label, text)) in self.rows.iter().enumerate() {
            let y = 120 + 32 * i as i32;
            c.text(R(20, y, 96, 32), label, 13, DIM, false);
            c.text(R(119, y, w - 139, 32), text, 13, WHITE, false);
        }
        c.fill(R(20, 386, w - 40, 1), LINE, 0);
        for (r, label, action) in [
            (
                R(18, 402, 101, 36),
                "Copy path",
                TaskCopy(self.path.clone()),
            ),
            (R(127, 402, 180, 36), "All properties & tabs", NativeProps),
            (R(315, 402, 96, 36), "OK", CloseProps),
        ] {
            c.fill(r, 0x38383c, 6);
            c.hit(r, action);
            c.text(r, label, 13, WHITE, true);
        }
    }
}
