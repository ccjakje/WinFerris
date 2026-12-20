// Keep a borderless DWM surface. Capture starts on the non-client edge
// and subsequent moves arrive in the changing client coordinate system.
use super::*;
use std::cell::Cell;
#[derive(Clone, Copy)]
struct Drag {
    h: HWND,
    edge: u32,
    anchor: POINT,
    bounds: RECT,
    min: POINT,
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
        }));
        true
    }
}
pub fn end(h: HWND) {
    if DRAG.get().is_some_and(|d| d.h == h) {
        DRAG.set(None);
        unsafe {
            if GetCapture() == h {
                ReleaseCapture();
            }
        }
    }
}
pub fn drag(h: HWND, l: LPARAM) -> bool {
    let Some(d) = DRAG.get().filter(|d| d.h == h) else {
        return false;
    };
    unsafe {
        let mut p = point(l);
        ClientToScreen(h, &mut p);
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
        SetWindowPos(
            h,
            null_mut(),
            r.left,
            r.top,
            r.right - r.left,
            r.bottom - r.top,
            SWP_NOZORDER | SWP_NOACTIVATE,
        );
        cursor(d.edge);
        true
    }
}
