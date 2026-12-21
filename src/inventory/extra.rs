use super::*;
use windows::{
    Win32::{
        Foundation::{VARIANT_FALSE, VARIANT_TRUE},
        System::{
            Com::{CLSCTX_INPROC_SERVER, CoCreateInstance},
            TaskScheduler::*,
            Variant::VARIANT,
        },
    },
    core::{BSTR, Interface, Result as WinResult},
};
fn root() -> WinResult<ITaskFolder> {
    unsafe {
        let api: ITaskService = CoCreateInstance(&TaskScheduler, None, CLSCTX_INPROC_SERVER)?;
        let v = VARIANT::default();
        api.Connect(&v, &v, &v, &v)?;
        api.GetFolder(&BSTR::from("\\"))
    }
}
pub(super) fn toggle(path: &str, enabled: bool) -> Result<(), String> {
    unsafe {
        root()
            .and_then(|r| r.GetTask(&BSTR::from(path)))
            .and_then(|task| task.SetEnabled(if enabled { VARIANT_TRUE } else { VARIANT_FALSE }))
            .map_err(|e| e.to_string())
    }
}
fn read<T: Default>(get: impl FnOnce(*mut T) -> WinResult<()>) -> WinResult<T> {
    let mut out = T::default();
    get(&mut out)?;
    Ok(out)
}
fn entry(t: IRegisteredTask) -> WinResult<Option<Item>> {
    unsafe {
        let d = t.Definition()?;
        let ts = d.Triggers()?;
        if !(1..=read(|p| ts.Count(p))?).any(|i| {
            ts.get_Item(i).is_ok_and(|tr| {
                read(|p| tr.Enabled(p)).is_ok_and(|v| v.as_bool())
                    && matches!(
                        read(|p| tr.Type(p)),
                        Ok(TASK_TRIGGER_LOGON | TASK_TRIGGER_BOOT)
                    )
            })
        }) {
            return Ok(None);
        }
        let path = d
            .Actions()
            .and_then(|a| a.get_Item(1))
            .and_then(|a| a.cast::<IExecAction>())
            .and_then(|a| read(|p| a.Path(p)))
            .map(|p| p.to_string().trim_matches('"').to_owned())
            .unwrap_or_default();
        let author = d
            .RegistrationInfo()
            .and_then(|i| read(|p| i.Author(p)))
            .map(|a| a.to_string())
            .unwrap_or_default();
        Ok(Some(Item {
            task: Some(t.Path()?.to_string()),
            columns: vec![
                t.Name()?.to_string(),
                author,
                if t.Enabled()?.as_bool() {
                    "Enabled"
                } else {
                    "Disabled"
                }
                .into(),
                String::new(),
                "Scheduled task".into(),
            ],
            path: local(&path),
            ..Default::default()
        }))
    }
}
fn local(path: &str) -> String {
    if path.as_bytes().get(1) == Some(&b':') && Path::new(path).is_absolute() {
        path.into()
    } else {
        "stock:2".into()
    }
}
fn scan(folder: ITaskFolder, rows: &mut Vec<Item>, depth: u8) {
    unsafe {
        if let Ok(list) = folder.GetTasks(0) {
            for i in 1..=list.Count().unwrap_or_default() {
                if let Ok(Some(row)) = list.get_Item(&VARIANT::from(i)).and_then(entry) {
                    rows.push(row)
                }
            }
        }
        if depth > 0
            && let Ok(sub) = folder.GetFolders(0)
        {
            for i in 1..=sub.Count().unwrap_or_default() {
                if let Ok(f) = sub.get_Item(&VARIANT::from(i))
                    && f.Path()
                        .is_ok_and(|p| !p.to_string().eq_ignore_ascii_case(r"\Microsoft"))
                {
                    scan(f, rows, depth - 1)
                }
            }
        }
    }
}
pub(super) fn append(rows: &mut Vec<Item>) {
    if let Ok(r) = root() {
        scan(r, rows, 12);
    }
    let win = known(&FOLDERID_Windows).to_lowercase() + "\\";
    for service in services() {
        let name = &service.columns[0];
        let key = format!(r"SYSTEM\CurrentControlSet\Services\{name}");
        if number(HKEY_LOCAL_MACHINE, &key, "Start") != Some(SERVICE_AUTO_START) {
            continue;
        }
        let cmd = reg(HKEY_LOCAL_MACHINE, &key, "ImagePath");
        let Some((path, _)) = split_run(&cmd) else {
            continue;
        };
        if path.to_lowercase().starts_with(&win) || local(path) == "stock:2" {
            continue;
        }
        let status = if number(HKEY_LOCAL_MACHINE, &key, "DelayedAutoStart") == Some(1) {
            "Auto (delayed)"
        } else {
            "Automatic"
        };
        rows.push(Item {
            columns: vec![
                name.clone(),
                version(path).1,
                status.into(),
                String::new(),
                "Service".into(),
            ],
            path: path.into(),
            ..Default::default()
        });
    }
}
