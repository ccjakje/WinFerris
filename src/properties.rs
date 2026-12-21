use super::*;
use windows_sys::{
    Win32::{
        System::Threading::GetCurrentProcessId,
        UI::{Accessibility::*, Controls::*},
    },
    core::w,
};

pub fn open(owner: HWND, path: String) {
    unsafe {
        if SHObjectProperties(owner, SHOP_FILEPATH as u32, wide(&path).as_ptr(), null()) == 0 {
            filemenu::error(owner, "Windows could not open the property sheet.");
        }
    }
}
const MARK: *const u16 = w!("WinFerris.Sheet");
pub struct Watch(HWINEVENTHOOK);
impl Drop for Watch {
    fn drop(&mut self) {
        unsafe {
            if !self.0.is_null() {
                UnhookWinEvent(self.0);
            }
        }
    }
}
pub fn watch() -> Watch {
    unsafe {
        Watch(SetWinEventHook(
            EVENT_OBJECT_SHOW,
            EVENT_OBJECT_SHOW,
            null_mut(),
            Some(shown),
            GetCurrentProcessId(),
            0,
            WINEVENT_OUTOFCONTEXT,
        ))
    }
}
fn class(h: HWND) -> String {
    let mut buf = [0; 64];
    let len = unsafe { GetClassNameW(h, buf.as_mut_ptr(), 64) };
    String::from_utf16_lossy(&buf[..len as usize])
}
fn sheet_control(h: HWND) -> bool {
    matches!(
        class(h).as_str(),
        "#32770" | "DirectUIHWND" | "CHECKLIST_ACLUI" | "SHELLDLL_DefView" | "SysListView32"
    )
}
// Shell32 creates each property sheet on its own STA. Subclass only on that thread.
unsafe extern "system" fn shown(
    _: HWINEVENTHOOK,
    _: u32,
    h: HWND,
    obj: i32,
    _: i32,
    tid: u32,
    _: u32,
) {
    unsafe {
        if obj != 0 || h.is_null() || !sheet_control(h) {
            return;
        }
        let sheet = GetAncestor(h, GA_ROOT);
        let mut pid = 0;
        if GetWindowThreadProcessId(sheet, &mut pid) != tid
            || pid != GetCurrentProcessId()
            || class(sheet) != "#32770"
            || FindWindowExW(sheet, null_mut(), w!("SysTabControl32"), null()).is_null()
        {
            return;
        }
        if !GetPropW(h, MARK).is_null() {
            return;
        }
        let mut hc = HIGHCONTRASTW {
            cbSize: size_of::<HIGHCONTRASTW>() as u32,
            ..Default::default()
        };
        if SystemParametersInfoW(SPI_GETHIGHCONTRAST, hc.cbSize, (&raw mut hc).cast(), 0) != 0
            && hc.dwFlags & 1 != 0
        {
            return;
        }
        let hook = SetWindowsHookExW(WH_CALLWNDPROC, Some(install), null_mut(), tid);
        if !hook.is_null() {
            SendMessageTimeoutW(
                h,
                WM_NULL,
                0,
                0,
                SMTO_ABORTIFHUNG | SMTO_BLOCK,
                500,
                null_mut(),
            );
            UnhookWindowsHookEx(hook);
        }
    }
}
unsafe extern "system" fn install(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        if code >= 0 && l != 0 {
            let msg = &*(l as *const CWPSTRUCT);
            if msg.message == WM_NULL
                && sheet_control(msg.hwnd)
                && GetPropW(msg.hwnd, MARK).is_null()
            {
                let root = GetAncestor(msg.hwnd, GA_ROOT);
                if !FindWindowExW(root, null_mut(), w!("SysTabControl32"), null()).is_null() {
                    if GetPropW(root, MARK).is_null() {
                        theme(root, 0);
                        let attr = |id: i32, n: u32| {
                            DwmSetWindowAttribute(root, id as u32, (&raw const n).cast(), 4)
                        };
                        attr(DWMWA_USE_IMMERSIVE_DARK_MODE, 1);
                        attr(DWMWA_WINDOW_CORNER_PREFERENCE, 2);
                        attr(DWMWA_CAPTION_COLOR, 0x222020);
                        attr(DWMWA_SYSTEMBACKDROP_TYPE, 3);
                        DwmExtendFrameIntoClientArea(
                            root,
                            &MARGINS {
                                cxLeftWidth: -1,
                                cxRightWidth: -1,
                                cyTopHeight: -1,
                                cyBottomHeight: -1,
                            },
                        );
                    }
                    EnumChildWindows(root, Some(theme), 0);
                    RedrawWindow(
                        root,
                        null(),
                        null_mut(),
                        RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN | RDW_FRAME,
                    );
                }
            }
        }
        CallNextHookEx(null_mut(), code, w, l)
    }
}
unsafe extern "system" fn theme(h: HWND, _: LPARAM) -> i32 {
    unsafe {
        if !GetPropW(h, MARK).is_null() {
            return 1;
        }
        let kind = class(h);
        let mode = match kind.as_str() {
            "#32770" => 1,
            "SysTabControl32" => 2,
            "CHECKLIST_ACLUI" => 5,
            "DirectUIHWND" if class(GetParent(h)) == "SHELLDLL_DefView" => 5,
            "SHELLDLL_DefView" | "DirectUIHWND" => 4,
            "Button" => 3,
            "Edit" | "ComboBox" | "SysListView32" | "SysTreeView32" | "SysHeader32" | "ListBox"
            | "SysLink" => 4,
            _ => return 1,
        };
        if SetWindowSubclass(h, Some(paint), 1, mode) == 0 {
            return 1;
        }
        SetPropW(h, MARK, mode as HANDLE);
        if mode == 1 {
            EnableThemeDialogTexture(h, ETDT_DISABLE);
        } else if mode == 3 && matches!(GetWindowLongW(h, GWL_STYLE) as u32 & 15, 2..=7 | 9) {
            SetWindowTheme(h, w!(""), w!(""));
        } else if mode != 2 {
            SetWindowTheme(h, w!("DarkMode_Explorer"), null());
        }
        if kind == "SysListView32" {
            SendMessageW(h, LVM_SETBKCOLOR, 0, BG as isize);
            SendMessageW(h, LVM_SETTEXTBKCOLOR, 0, BG as isize);
            SendMessageW(h, LVM_SETTEXTCOLOR, 0, FG as isize);
        }
        if kind == "SysTreeView32" {
            SendMessageW(h, TVM_SETBKCOLOR, 0, BG as isize);
            SendMessageW(h, TVM_SETTEXTCOLOR, 0, FG as isize);
        }
        1
    }
}
const BG: u32 = 0x242222;
const FG: u32 = 0xf5f5f5;
unsafe fn fill(dc: HDC, r: &RECT, color: u32) {
    unsafe {
        SetDCBrushColor(dc, color);
        FillRect(dc, r, GetStockObject(DC_BRUSH) as HBRUSH);
    }
}
unsafe fn tabs(h: HWND) {
    unsafe {
        let mut ps = PAINTSTRUCT::default();
        let dc = BeginPaint(h, &mut ps);
        let old = SelectObject(dc, SendMessageW(h, WM_GETFONT, 0, 0) as HGDIOBJ);
        SetBkMode(dc, TRANSPARENT as i32);
        fill(dc, &ps.rcPaint, 0);
        let sel = SendMessageW(h, TCM_GETCURSEL, 0, 0);
        for i in 0..SendMessageW(h, TCM_GETITEMCOUNT, 0, 0).max(0) as usize {
            let mut r = RECT::default();
            SendMessageW(h, TCM_GETITEMRECT, i, (&raw mut r) as isize);
            let mut name = [0u16; 256];
            let mut item = TCITEMW {
                mask: TCIF_TEXT,
                pszText: name.as_mut_ptr(),
                cchTextMax: 256,
                ..Default::default()
            };
            SendMessageW(h, TCM_GETITEMW, i, (&raw mut item) as isize);
            let active = i as isize == sel;
            fill(dc, &r, if active { 0x393736 } else { 0x292726 });
            if active {
                fill(
                    dc,
                    &RECT {
                        left: r.left + 3,
                        right: r.right - 3,
                        top: r.bottom - 2,
                        bottom: r.bottom,
                    },
                    accent().swap_bytes() >> 8,
                );
                if GetFocus() == h {
                    DrawFocusRect(dc, &r);
                }
            }
            SetTextColor(dc, FG);
            DrawTextW(
                dc,
                name.as_mut_ptr(),
                -1,
                &mut r,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
            );
        }
        SelectObject(dc, old);
        EndPaint(h, &ps);
    }
}
unsafe extern "system" fn paint(
    h: HWND,
    m: u32,
    w: WPARAM,
    l: LPARAM,
    id: usize,
    mode: usize,
) -> LRESULT {
    unsafe {
        match m {
            WM_NCDESTROY => {
                RemovePropW(h, MARK);
                RemoveWindowSubclass(h, Some(paint), id);
            }
            // The ACL checklist and the previous-versions view paint their own white
            // canvas. Only adjust a freshly painted light region in those controls.
            WM_PAINT if mode == 5 => {
                let mut r = RECT::default();
                if GetUpdateRect(h, &mut r, 0) == 0 {
                    return DefSubclassProc(h, m, w, l);
                }
                let result = DefSubclassProc(h, m, w, l);
                let dc = GetDC(h);
                if !dc.is_null() {
                    let x = (r.left + r.right) / 2;
                    let light = [r.left + 2, x, r.right - 3]
                        .iter()
                        .filter(|&&px| GetPixel(dc, px, r.top + 2) == 0xffffff)
                        .count();
                    if light >= 2 {
                        InvertRect(dc, &r);
                    }
                    ReleaseDC(h, dc);
                }
                return result;
            }
            WM_PAINT if mode == 2 => {
                tabs(h);
                return 0;
            }
            WM_ERASEBKGND if mode == 1 || mode == 2 => {
                let mut r = RECT::default();
                GetClientRect(h, &mut r);
                fill(w as HDC, &r, 0);
                return 1;
            }
            WM_CTLCOLORSTATIC | WM_CTLCOLORDLG | WM_CTLCOLORBTN | WM_CTLCOLOREDIT
            | WM_CTLCOLORLISTBOX => {
                let dc = w as HDC;
                let bg = if m == WM_CTLCOLOREDIT || m == WM_CTLCOLORLISTBOX {
                    BG
                } else {
                    0
                };
                SetBkMode(dc, TRANSPARENT as i32);
                SetTextColor(dc, FG);
                SetBkColor(dc, bg);
                SetDCBrushColor(dc, bg);
                return GetStockObject(DC_BRUSH) as isize;
            }
            _ => {}
        }
        DefSubclassProc(h, m, w, l)
    }
}
