use super::*;
use std::path::PathBuf;
use windows::{
    Data::Xml::Dom::{IXmlNode, XmlDocument, XmlLoadSettings},
    Management::Deployment::PackageManager,
    core::HSTRING,
};
const ROOT: &str = r"Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\SystemAppData";

fn document(path: &Path) -> Option<XmlDocument> {
    if path.metadata().ok()?.len() > 8 * 1024 * 1024 {
        return None;
    }
    let data = std::fs::read(path).ok()?;
    let text = if data.starts_with(&[255, 254]) {
        let (units, []) = data[2..].as_chunks::<2>() else {
            return None;
        };
        String::from_utf16(
            &units
                .iter()
                .copied()
                .map(u16::from_le_bytes)
                .collect::<Vec<_>>(),
        )
        .ok()?
    } else {
        String::from_utf8(data).ok()?
    };
    let doc = XmlDocument::new().ok()?;
    let options = XmlLoadSettings::new().ok()?;
    options.SetProhibitDtd(true).ok()?;
    options.SetResolveExternals(false).ok()?;
    doc.LoadXmlWithSettings(
        &HSTRING::from(text.trim_start_matches('\u{feff}')),
        &options,
    )
    .ok()?;
    Some(doc)
}
fn field(node: &IXmlNode, xpath: &str) -> Option<String> {
    Some(
        node.SelectSingleNode(&xpath.into())
            .ok()?
            .InnerText()
            .ok()?
            .to_string(),
    )
}
fn sid() -> Option<String> {
    unsafe {
        let mut token = null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return None;
        }
        let mut buf = [0usize; 128];
        let mut len = 0;
        let ok = GetTokenInformation(
            token,
            TokenUser,
            buf.as_mut_ptr().cast(),
            size_of_val(&buf) as u32,
            &mut len,
        );
        CloseHandle(token);
        if ok == 0 {
            return None;
        }
        let mut text = null_mut();
        if Authorization::ConvertSidToStringSidW(
            (*buf.as_ptr().cast::<TOKEN_USER>()).User.Sid,
            &mut text,
        ) == 0
        {
            return None;
        }
        let id = from_ptr(text);
        LocalFree(text.cast());
        Some(id)
    }
}
fn rating(cpu_us: u64, bytes: u64) -> &'static str {
    if cpu_us > 1_000_000 || bytes > 3 * 1024 * 1024 {
        "High"
    } else if cpu_us >= 300_000 || bytes >= 292 * 1024 {
        "Medium"
    } else {
        "Low"
    }
}
fn impacts() -> HashMap<String, &'static str> {
    let mut result = HashMap::new();
    let Some(user) = sid() else {
        return result;
    };
    let dir = PathBuf::from(known(&FOLDERID_System)).join(r"wdi\LogFiles\StartupInfo");
    // The user's own reports are readable even when directory listing is denied.
    let mut reports = (0..=10)
        .filter_map(|i| {
            let p = dir.join(format!("{user}_StartupInfo{i}.xml"));
            Some((std::fs::metadata(&p).ok()?.modified().ok()?, p))
        })
        .collect::<Vec<_>>();
    reports.sort_by_key(|r| std::cmp::Reverse(r.0));
    for (_, path) in reports {
        let Some(nodes) = document(&path).and_then(|d| d.SelectNodes(&"//Process".into()).ok())
        else {
            continue;
        };
        let mut totals = HashMap::new();
        for i in 0..nodes.Length().unwrap_or(0) {
            let Ok(n) = nodes.Item(i) else {
                continue;
            };
            let Some(name) = field(&n, "@Name") else {
                continue;
            };
            let Some(cpu) = field(&n, "CpuUsage[@Units='us']").and_then(|v| v.parse::<u64>().ok())
            else {
                continue;
            };
            let Some(io) =
                field(&n, "DiskUsage[@Units='bytes']").and_then(|v| v.parse::<u64>().ok())
            else {
                continue;
            };
            let pair = totals.entry(name.to_lowercase()).or_insert((0u64, 0u64));
            pair.0 = pair.0.saturating_add(cpu);
            pair.1 = pair.1.saturating_add(io);
        }
        for (name, (cpu, io)) in totals {
            result.entry(name).or_insert(rating(cpu, io));
        }
    }
    result
}
fn packages() -> Vec<Item> {
    let mut rows = vec![];
    let Ok(list) =
        PackageManager::new().and_then(|p| p.FindPackagesByUserSecurityId(&HSTRING::new()))
    else {
        return rows;
    };
    for pkg in list {
        if pkg.IsFramework().unwrap_or(true) || pkg.IsResourcePackage().unwrap_or(true) {
            continue;
        }
        let Ok(family) = pkg.Id().and_then(|v| v.FamilyName()) else {
            continue;
        };
        let Ok(root) = pkg.InstalledPath() else {
            continue;
        };
        let folder = PathBuf::from(root.to_string());
        let Some(doc) = document(&folder.join("AppxManifest.xml")) else {
            continue;
        };
        let Ok(tasks) = doc.SelectNodes(&"//*[local-name()='StartupTask' and @TaskId]".into())
        else {
            continue;
        };
        for i in 0..tasks.Length().unwrap_or(0) {
            let Ok(task) = tasks.Item(i) else {
                continue;
            };
            let Some(id) = field(&task, "@TaskId") else {
                continue;
            };
            if id.contains(['\\', '/']) || id.is_empty() {
                continue;
            }
            let key = format!(r"{ROOT}\{family}\{id}");
            let Some(value) = number(HKEY_CURRENT_USER, &key, "State") else {
                continue;
            };
            let mut title = field(&task, "@DisplayName").unwrap_or_default();
            if title.is_empty() || title.to_ascii_lowercase().starts_with("ms-resource:") {
                title = pkg.DisplayName().map(|n| n.to_string()).unwrap_or_default();
            }
            if title.is_empty() {
                title = id;
            }
            let exe = field(&task, "../@Executable")
                .or_else(|| field(&task, "ancestor::*[local-name()='Application']/@Executable"))
                .unwrap_or_default();
            let exe = folder.join(exe);
            let path = if exe.starts_with(&folder) && exe.is_file() {
                exe.display().to_string()
            } else {
                "stock:2".into()
            };
            let publisher = pkg
                .PublisherDisplayName()
                .map(|n| n.to_string())
                .unwrap_or_default();
            let status = match value {
                0 | 1 => "Disabled",
                2 => "Enabled",
                3 => "Disabled by policy",
                4 => "Enabled by policy",
                _ => "Unknown",
            };
            rows.push(Item {
                package: Some(key),
                columns: vec![title, publisher, status.into(), String::new()],
                path,
                ..Default::default()
            });
        }
    }
    rows
}
pub(super) fn toggle(key: &str, enable: bool) -> Result<(), String> {
    let state =
        number(HKEY_CURRENT_USER, key, "State").ok_or("Startup task is no longer registered.")?;
    if state > 2 || !key.starts_with(ROOT) {
        return Err("This startup task is managed by Windows.".into());
    }
    let value = if enable { 2u32 } else { 1u32 };
    unsafe {
        let mut handle = null_mut();
        let err = RegOpenKeyExW(
            HKEY_CURRENT_USER,
            wide(key).as_ptr(),
            0,
            KEY_SET_VALUE,
            &mut handle,
        );
        if err != 0 {
            return Err(std::io::Error::from_raw_os_error(err as i32).to_string());
        }
        let err = RegSetValueExW(
            handle,
            wide("State").as_ptr(),
            0,
            REG_DWORD,
            (&raw const value).cast(),
            4,
        );
        RegCloseKey(handle);
        if err != 0 {
            return Err(std::io::Error::from_raw_os_error(err as i32).to_string());
        }
    }
    Ok(())
}
pub(super) fn enrich(mut rows: Vec<Item>) -> Vec<Item> {
    let scores = impacts();
    rows.extend(packages());
    for r in &mut rows {
        r.columns.push(
            if r.package.is_some() {
                "Package"
            } else if r
                .approval
                .as_ref()
                .is_some_and(|(key, _)| key.ends_with("StartupFolder"))
            {
                "Startup folder"
            } else {
                "Registry"
            }
            .into(),
        );
    }
    extra::append(&mut rows);
    for r in &mut rows {
        if r.path.to_ascii_lowercase().ends_with(".lnk")
            && let Some(target) = dock::target(&r.path)
        {
            r.columns[1] = version(&target).1;
            r.path = target;
        }
        r.columns[3] = scores
            .get(&r.path.to_lowercase())
            .copied()
            .unwrap_or_else(|| {
                if r.columns[2].starts_with("Disabled") {
                    "None"
                } else {
                    "Not measured"
                }
            })
            .into();
    }
    rows.sort_by_cached_key(|r| {
        (
            !(r.columns[2].starts_with("Enabled") || r.columns[2].starts_with("Auto")),
            r.columns[0].to_lowercase(),
        )
    });
    rows
}
#[test]
fn thresholds() {
    assert_eq!(rating(0, 0), "Low");
    assert_eq!(rating(300000, 0), "Medium");
    assert_eq!(rating(0, 292 * 1024), "Medium");
    assert_eq!(rating(1000001, 0), "High");
    assert_eq!(rating(0, 3 * 1024 * 1024 + 1), "High");
}
#[test]
#[ignore = "reads the active Windows account's startup records"]
fn inspect_startup() {
    unsafe {
        CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32);
    }
    let start = std::time::Instant::now();
    let rows = startup();
    for source in ["Service", "Scheduled task"] {
        println!(
            "{source}: {}",
            rows.iter().filter(|r| r.columns[4] == source).count()
        );
    }
    println!(
        "{} packages, {} measured in {:?}",
        rows.iter().filter(|r| r.package.is_some()).count(),
        rows.iter()
            .filter(|r| matches!(r.columns[3].as_str(), "Low" | "Medium" | "High"))
            .count(),
        start.elapsed()
    );
    for r in rows.iter().filter(|r| {
        r.package.is_some() || matches!(r.columns[3].as_str(), "Low" | "Medium" | "High")
    }) {
        println!("{:?}", r.columns);
    }
    unsafe {
        CoUninitialize();
    }
}
