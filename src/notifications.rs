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
type Message = (String, String);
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
    let app = item.AppInfo()?.DisplayInfo()?.DisplayName()?.to_string();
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
    Ok((app, text.replace(['\r', '\n'], " ")))
}
fn watch(tx: mpsc::SyncSender<Message>) -> windows::core::Result<()> {
    let listener = Listener::Current()?;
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
        std::thread::sleep(std::time::Duration::from_secs(3));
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
                Ok((title, body)) => tray::queue(0, title, body),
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
