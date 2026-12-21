//! Only the Windows modifier and the Files shortcut are handled here.
//! Forward all other shortcuts unmodified. Keep the hook off the rendering thread.
use super::*;
use std::cell::Cell;
#[derive(Default, Copy, Clone)]
struct Keys {
    win: u8,
    chord: bool,
    files: bool,
}
#[derive(PartialEq, Debug)]
enum Event {
    Pass,
    Start,
    Files,
    Consume,
}
impl Keys {
    fn transition(&mut self, key: u16, down: bool, modified: bool) -> Event {
        if key == VK_LWIN || key == VK_RWIN {
            let bit = if key == VK_LWIN { 1 } else { 2 };
            if down {
                if self.win == 0 {
                    self.chord = modified;
                }
                self.win |= bit;
            } else if self.win & bit != 0 {
                self.win &= !bit;
                if self.win == 0 && !self.chord {
                    return Event::Start;
                }
            }
        } else if key == VK_E && self.files {
            if !down {
                self.files = false;
            }
            return Event::Consume;
        } else if down && self.win != 0 {
            self.chord = true;
            if key == VK_E && !modified {
                self.files = true;
                return Event::Files;
            }
        }
        Event::Pass
    }
}
thread_local! {
    static KEYS:Cell<Keys>=Cell::default();
    static OWNER:Cell<HWND>=const{Cell::new(null_mut())};
}
unsafe extern "system" fn shortcut(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        if code == HC_ACTION as i32 && l != 0 {
            let key = &*(l as *const KBDLLHOOKSTRUCT);
            if key.flags & LLKHF_INJECTED == 0 {
                let mut keys = KEYS.get();
                if keys.win == 0 && !keys.files && !matches!(key.vkCode as u16, VK_LWIN | VK_RWIN) {
                    return CallNextHookEx(null_mut(), code, w, l);
                }
                let modified = [VK_SHIFT, VK_MENU, VK_CONTROL]
                    .iter()
                    .any(|k| GetAsyncKeyState(*k as i32) < 0);
                let event = keys.transition(key.vkCode as u16, key.flags & LLKHF_UP == 0, modified);
                KEYS.set(keys);
                match event {
                    Event::Start | Event::Files => {
                        // Mask the native Start action while allowing the real key-up through.
                        keybd_event(0xe8, 0, 0, 0);
                        keybd_event(0xe8, 0, KEYEVENTF_KEYUP, 0);
                        PostMessageW(
                            OWNER.get(),
                            WM_APP + 10,
                            usize::from(event == Event::Files),
                            0,
                        );
                        if event == Event::Files {
                            return 1;
                        }
                    }
                    Event::Consume => return 1,
                    Event::Pass => {}
                }
            }
        }
        CallNextHookEx(null_mut(), code, w, l)
    }
}
pub struct Hook(u32, Option<std::thread::JoinHandle<()>>);
pub fn start(h: HWND) -> Option<Hook> {
    let owner = h as usize;
    let (tx, rx) = std::sync::mpsc::channel();
    let thread = std::thread::Builder::new()
        .name("WinFerris shortcuts".into())
        .spawn(move || unsafe {
            OWNER.set(owner as HWND);
            let mut msg = MSG::default();
            PeekMessageW(&mut msg, null_mut(), 0, 0, PM_NOREMOVE);
            let hook =
                SetWindowsHookExW(WH_KEYBOARD_LL, Some(shortcut), GetModuleHandleW(null()), 0);
            if hook.is_null() {
                return;
            }
            let _ = tx.send(windows_sys::Win32::System::Threading::GetCurrentThreadId());
            while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
                DispatchMessageW(&msg);
            }
            UnhookWindowsHookEx(hook);
        })
        .ok()?;
    Some(Hook(rx.recv().ok()?, Some(thread)))
}
impl Drop for Hook {
    fn drop(&mut self) {
        unsafe {
            PostThreadMessageW(self.0, WM_QUIT, 0, 0);
        }
        if let Some(worker) = self.1.take() {
            let _ = worker.join();
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shortcuts() {
        let mut k = Keys::default();
        k.transition(VK_RWIN, true, false);
        assert_eq!(k.transition(VK_RWIN, false, false), Event::Start);
        k.transition(VK_LWIN, true, false);
        assert_eq!(k.transition(VK_E, true, false), Event::Files);
        assert_eq!(k.transition(VK_LWIN, false, false), Event::Pass);
        assert_eq!(k.transition(VK_E, false, false), Event::Consume);
        for key in [VK_TAB, VK_D, VK_R, VK_L] {
            k.transition(VK_LWIN, true, false);
            assert_eq!(k.transition(key, true, false), Event::Pass);
            assert_eq!(k.transition(VK_LWIN, false, false), Event::Pass);
        }
    }
}
