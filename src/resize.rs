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
pub fn active() -> Option<HWND> {
    DRAG.get().map(|d| d.h)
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
        // WM_PAINT has lower priority than mouse input. Present the new size
        // before waiting for more input, even during a continuous drag.
        UpdateWindow(msg.hwnd);
    }
    true
}
pub fn drag(h: HWND, l: LPARAM) -> bool {
    if active() != Some(h) {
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
