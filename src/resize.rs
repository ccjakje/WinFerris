// Keep a borderless DWM surface. Capture starts on the non-client edge
// and all geometry is calculated from the original screen-space bounds.
use super::*;
use std::cell::Cell;
#[derive(Clone, Copy)]
struct Drag {
    h: HWND,
    edge: u32,
    anchor: POINT,
    bounds: RECT,
    min: POINT,
    last: RECT,
}
thread_local! {static DRAG:Cell<Option<Drag>>=const{Cell::new(None)};}
fn point(l: LPARAM) -> POINT {
    POINT {
        x: l as i16 as i32,
        y: (l >> 16) as i16 as i32,
    }
}
pub fn cursor(edge: u32) -> bool {
    let shape = match edge {
        HTLEFT | HTRIGHT => IDC_SIZEWE,
        HTTOP | HTBOTTOM => IDC_SIZENS,
        HTTOPLEFT | HTBOTTOMRIGHT => IDC_SIZENWSE,
        HTTOPRIGHT | HTBOTTOMLEFT => IDC_SIZENESW,
        _ => return false,
    };
    unsafe {
        SetCursor(LoadCursorW(null_mut(), shape));
    }
    true
}
pub fn begin(h: HWND, edge: u32, l: LPARAM) -> bool {
    unsafe {
        if IsZoomed(h) != 0 || !cursor(edge) {
            return false;
        }
        let mut bounds = RECT::default();
        let mut limits = MINMAXINFO::default();
        GetWindowRect(h, &mut bounds);
        SendMessageW(h, WM_GETMINMAXINFO, 0, (&raw mut limits) as isize);
        SetCapture(h);
        if GetCapture() != h {
            return false;
        }
        DRAG.set(Some(Drag {
            h,
            edge,
            anchor: point(l),
            bounds,
            min: limits.ptMinTrackSize,
            last: bounds,
        }));
        true
    }
}
thread_local! {
    static NATIVE: Cell<Option<HWND>> = const { Cell::new(None) };
    static ENTERED: Cell<bool> = const { Cell::new(false) };
}
pub fn entered(h: HWND) {
    if NATIVE.get() == Some(h) {
        ENTERED.set(true);
    }
}
// Give USER32 the real non-client drag. Keep capture as a fallback for
// borderless themes that reject SC_SIZE and for sent (non-queued) input.
pub fn native(h: HWND, edge: u32, l: LPARAM) -> bool {
    if !(HTLEFT..=HTBOTTOMRIGHT).contains(&edge) || active().is_some() {
        return false;
    }
    unsafe {
        if IsZoomed(h) != 0 {
            return false;
        }
        ENTERED.set(false);
        NATIVE.set(Some(h));
        let k = GetWindowLongPtrW(h, GWLP_USERDATA) as usize;
        let glass = state(|s| std::mem::take(&mut s.glass[k]));
        if glass {
            // Live blur stalls DWM presentation even when the HWND already follows the cursor.
            set_blur(h, false);
            redraw(h);
            UpdateWindow(h);
        }
        DefWindowProcW(h, WM_SYSCOMMAND, (SC_SIZE + 1 + edge - HTLEFT) as usize, l);
        NATIVE.set(None);
        if glass {
            let restored = setup_window(h, k);
            state(|s| s.glass[k] = restored);
            redraw(h);
        }
        if ENTERED.get() {
            draw::drop_drag_surface();
            redraw(h);
            return true;
        }
    }
    false
}
pub fn active() -> Option<HWND> {
    NATIVE.get().or_else(|| DRAG.get().map(|d| d.h))
}
pub fn end(h: HWND) {
    if DRAG.get().is_some_and(|d| d.h == h) {
        DRAG.set(None);
        draw::drop_drag_surface();
        redraw(h);
        unsafe {
            if GetCapture() == h {
                ReleaseCapture();
            }
        }
    }
}
// Use the latest cursor sample for queued moves. In particular, a left/top
// drag shifts the client origin, so stale client coordinates cause jitter.
pub fn handle_input(msg: &MSG) -> bool {
    if !matches!(msg.message, WM_MOUSEMOVE | WM_LBUTTONUP) || active() != Some(msg.hwnd) {
        return false;
    }
    unsafe {
        let mut p = msg.pt;
        if msg.message == WM_MOUSEMOVE {
            GetCursorPos(&mut p);
        }
        apply(msg.hwnd, p);
        if msg.message == WM_LBUTTONUP {
            end(msg.hwnd);
        }
        // Leave WM_PAINT queued so a burst of movements can coalesce.
    }
    true
}
pub fn drag(h: HWND, l: LPARAM) -> bool {
    if DRAG.get().is_none_or(|d| d.h != h) {
        return false;
    }
    let mut p = point(l);
    unsafe {
        ClientToScreen(h, &mut p);
    }
    apply(h, p);
    true
}
fn apply(h: HWND, p: POINT) {
    let Some(mut d) = DRAG.get().filter(|d| d.h == h) else {
        return;
    };
    unsafe {
        let mut r = d.bounds;
        let dx = p.x - d.anchor.x;
        let dy = p.y - d.anchor.y;
        if matches!(d.edge, HTLEFT | HTTOPLEFT | HTBOTTOMLEFT) {
            r.left = (r.left + dx).min(r.right - d.min.x);
        }
        if matches!(d.edge, HTRIGHT | HTTOPRIGHT | HTBOTTOMRIGHT) {
            r.right = (r.right + dx).max(r.left + d.min.x);
        }
        if matches!(d.edge, HTTOP | HTTOPLEFT | HTTOPRIGHT) {
            r.top = (r.top + dy).min(r.bottom - d.min.y);
        }
        if matches!(d.edge, HTBOTTOM | HTBOTTOMLEFT | HTBOTTOMRIGHT) {
            r.bottom = (r.bottom + dy).max(r.top + d.min.y);
        }
        if (d.last.left, d.last.top, d.last.right, d.last.bottom)
            == (r.left, r.top, r.right, r.bottom)
        {
            return;
        }
        let old = d.last;
        d.last = r;
        DRAG.set(Some(d));
        if SetWindowPos(
            h,
            null_mut(),
            r.left,
            r.top,
            r.right - r.left,
            r.bottom - r.top,
            SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOCOPYBITS,
        ) == 0
            && active() == Some(h)
        {
            d.last = old;
            DRAG.set(Some(d));
        }
    }
}

#[test]
#[ignore = "interactive Windows desktop"]
fn native_popup() {
    unsafe extern "system" fn test_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        unsafe {
            if m == WM_ENTERSIZEMOVE {
                entered(h);
                PostMessageW(h, WM_KEYDOWN, VK_ESCAPE as usize, 0);
                PostMessageW(h, WM_LBUTTONUP, 0, 0);
            }
            DefWindowProcW(h, m, w, l)
        }
    }
    unsafe {
        let name = wide("WinRust.NativeResize.Test");
        let class = WNDCLASSW {
            lpfnWndProc: Some(test_proc),
            lpszClassName: name.as_ptr(),
            hInstance: GetModuleHandleW(null()),
            ..Default::default()
        };
        assert_ne!(RegisterClassW(&class), 0);
        let h = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            name.as_ptr(),
            name.as_ptr(),
            WS_POPUP | WS_MINIMIZEBOX | WS_MAXIMIZEBOX | WS_SYSMENU,
            50,
            50,
            520,
            380,
            null_mut(),
            null_mut(),
            class.hInstance,
            null(),
        );
        assert!(!h.is_null());
        let ok = native(h, HTBOTTOMRIGHT, (429 << 16) | 569);
        DestroyWindow(h);
        UnregisterClassW(name.as_ptr(), class.hInstance);
        assert!(ok);
    }
}
