// Optional, explicitly consented Windows toast bridge for the identity build.
// Notification text is kept only in the UI thread's bounded history.
use super::*;
use std::sync::mpsc::{self, Receiver};
use windows::{
    ApplicationModel::Package,
    UI::Notifications::{
        KnownNotificationBindings,
        Management::{
            UserNotificationListener as Listener, UserNotificationListenerAccessStatus as Access,
        },
        NotificationKinds, UserNotification,
    },
};
type Message = (String, String, String);
thread_local! {
    static INBOX:RefCell<Option<Receiver<Message>>>=const{RefCell::new(None)};
    static PACKAGED:std::cell::Cell<bool>=const{std::cell::Cell::new(false)};
}
pub fn available() -> bool {
    PACKAGED.get() && INBOX.with_borrow(Option::is_none)
}
pub fn init(owner: HWND) {
    if Package::Current().is_ok() {
        PACKAGED.set(true);
        unsafe {
            SetTimer(owner, 29, 1000, None);
        }
    }
}
pub fn request() {
    if available()
        && Listener::Current()
            .and_then(|l| l.RequestAccessAsync())
            .and_then(|a| a.when(|_| {}))
            .is_err()
    {
        tray::queue(
            0,
            "Windows notifications".into(),
            "Could not request access. Check the installed package and notification settings."
                .into(),
        );
    }
}
fn content(item: &UserNotification) -> windows::core::Result<Message> {
    let info = item.AppInfo()?;
    let app = info.DisplayInfo()?.DisplayName()?.to_string();
    let binding = item
        .Notification()?
        .Visual()?
        .GetBinding(&KnownNotificationBindings::ToastGeneric()?)?;
    let text = binding
        .GetTextElements()?
        .into_iter()
        .filter_map(|t| t.Text().ok())
        .map(|s| s.to_string())
        .collect::<Vec<_>>()
        .join(" · ");
    Ok((
        app,
        text.replace(['\r', '\n'], " "),
        info.AppUserModelId()?.to_string(),
    ))
}
fn watch(tx: mpsc::SyncSender<Message>) -> windows::core::Result<()> {
    let listener = Listener::Current()?;
    let (wake, changed) = mpsc::sync_channel(1);
    let listener_event = listener
        .NotificationChanged(&windows::Foundation::TypedEventHandler::new(move |_, _| {
            let _ = wake.try_send(());
            Ok(())
        }))
        .ok();
    struct Subscription<'a>(&'a Listener, Option<i64>);
    impl Drop for Subscription<'_> {
        fn drop(&mut self) {
            if let Some(token) = self.1 {
                let _ = self.0.RemoveNotificationChanged(token);
            }
        }
    }
    let _subscription = Subscription(&listener, listener_event);
    let mut previous = None::<std::collections::HashSet<(u32, i64)>>;
    while listener.GetAccessStatus()? == Access::Allowed {
        let mut current = std::collections::HashSet::new();
        for n in listener
            .GetNotificationsAsync(NotificationKinds::Toast)?
            .join()?
        {
            let key = (n.Id()?, n.CreationTime()?.UniversalTime);
            current.insert(key);
            if previous.as_ref().is_some_and(|seen| !seen.contains(&key))
                && let Ok(msg) = content(&n)
                && !msg.1.is_empty()
                && tx.send(msg).is_err()
            {
                return Ok(());
            }
        }
        previous = Some(current);
        let timeout = std::time::Duration::from_secs(3);
        if listener_event.is_some() {
            if changed.recv_timeout(timeout) == Err(mpsc::RecvTimeoutError::Disconnected) {
                return Ok(());
            }
        } else {
            std::thread::sleep(timeout);
        }
    }
    Ok(())
}
pub fn drain() {
    if !PACKAGED.get() {
        return;
    }
    INBOX.with_borrow_mut(|slot| {
        if let Some(rx) = slot {
            match rx.try_recv() {
                Ok((title, body, app)) => tray::modern(title, body, app),
                Err(mpsc::TryRecvError::Disconnected) => *slot = None,
                _ => {}
            }
        } else if Listener::Current()
            .and_then(|l| l.GetAccessStatus())
            .is_ok_and(|v| v == Access::Allowed)
        {
            let (tx, rx) = mpsc::sync_channel(32);
            *slot = Some(rx);
            std::thread::spawn(move || unsafe {
                if CoInitializeEx(null(), COINIT_MULTITHREADED as u32) >= 0 {
                    let _ = watch(tx);
                    CoUninitialize();
                }
            });
        }
    })
}

pub fn activate(app: &str) -> windows::core::Result<()> {
    use windows::{
        Win32::{
            System::Com::{CLSCTX_LOCAL_SERVER, CoCreateInstance},
            UI::Shell::{AO_NONE, ApplicationActivationManager, IApplicationActivationManager},
        },
        core::PCWSTR,
    };
    unsafe {
        let manager: IApplicationActivationManager =
            CoCreateInstance(&ApplicationActivationManager, None, CLSCTX_LOCAL_SERVER)?;
        manager.ActivateApplication(PCWSTR(wide(app).as_ptr()), PCWSTR::null(), AO_NONE)?;
    }
    Ok(())
}
pub fn register() -> windows::core::Result<()> {
    use windows::{
        Foundation::Uri,
        Management::Deployment::{AddPackageOptions, PackageManager},
        core::HSTRING,
    };
    let dir = Path::new(&known(&FOLDERID_LocalAppData))
        .join("Programs")
        .join("WinFerris");
    let path = dir
        .to_string_lossy()
        .replace('\\', "/")
        .replace('%', "%25")
        .replace('#', "%23")
        .replace(' ', "%20");
    let uri = |suffix: &str| Uri::CreateUri(&HSTRING::from(format!("file:///{path}/{suffix}")));
    let options = AddPackageOptions::new()?;
    options.SetExternalLocationUri(&uri("")?)?;
    options.SetAllowUnsigned(true)?;
    let result = PackageManager::new()?
        .AddPackageByUriAsync(&uri("WinFerris.msix")?, &options)?
        .join()?;
    result.ExtendedErrorCode()?.ok()
}
