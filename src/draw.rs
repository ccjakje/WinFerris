use super::*;
use std::collections::HashMap;
use windows::{
    Win32::{
        Graphics::{
            Direct2D::{Common::*, *},
            DirectWrite::*,
            Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
            Imaging::*,
        },
        System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance},
    },
    core::{Result, w},
};
pub const WHITE: u32 = 0xf5f7fb;
pub const DIM: u32 = 0xcdcdce;
pub const LINE: u32 = 0x555557;
pub const BLUE: u32 = 0x55b8ff;
pub const HOVER: u32 = 0x414143;
#[derive(Clone, Copy)]
pub struct R(pub i32, pub i32, pub i32, pub i32);
impl R {
    pub fn contains(self, x: i32, y: i32) -> bool {
        x >= self.0 && x < self.0 + self.2 && y >= self.1 && y < self.1 + self.3
    }
    fn rect(self) -> D2D_RECT_F {
        D2D_RECT_F {
            left: self.0 as f32,
            top: self.1 as f32,
            right: (self.0 + self.2) as f32,
            bottom: (self.1 + self.3) as f32,
        }
    }
}
fn color(c: u32, a: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: (c >> 16) as f32 / 255.,
        g: ((c >> 8) & 255) as f32 / 255.,
        b: (c & 255) as f32 / 255.,
        a,
    }
}
#[derive(Eq, PartialEq, Hash)]
struct LayoutKey {
    label: String,
    size: i32,
    align: i32,
}
struct Renderer {
    layouts: RefCell<HashMap<LayoutKey, IDWriteTextLayout>>,
    factory: ID2D1Factory,
    target: ID2D1DCRenderTarget,
    write: IDWriteFactory,
    wic: IWICImagingFactory,
    brush: ID2D1SolidColorBrush,
    fonts: RefCell<HashMap<(bool, bool, i32), IDWriteTextFormat>>,
    icons: RefCell<HashMap<(String, i32), Option<ID2D1Bitmap>>>,
}
impl Renderer {
    fn new() -> Result<Self> {
        unsafe {
            let factory: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let target = factory.CreateDCRenderTarget(&D2D1_RENDER_TARGET_PROPERTIES {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.,
                dpiY: 96.,
                ..Default::default()
            })?;
            target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let write: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let wic = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
            let brush = target.CreateSolidColorBrush(&color(WHITE, 1.), None)?;
            Ok(Self {
                factory,
                target,
                write,
                wic,
                brush,
                fonts: Default::default(),
                layouts: Default::default(),
                icons: Default::default(),
            })
        }
    }
    fn font(&self, glyph: bool, center: bool, size: i32) -> Result<IDWriteTextFormat> {
        unsafe {
            let key = (glyph, center, size);
            if let Some(f) = self.fonts.borrow().get(&key) {
                return Ok(f.clone());
            }
            let font = self.write.CreateTextFormat(
                if glyph {
                    w!("Segoe Fluent Icons")
                } else {
                    w!("Segoe UI")
                },
                None,
                if size == 16 && !glyph {
                    DWRITE_FONT_WEIGHT_SEMI_BOLD
                } else {
                    DWRITE_FONT_WEIGHT_NORMAL
                },
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                size as f32,
                w!("en-US"),
            )?;
            font.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
            font.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            if center {
                font.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
            }
            if !glyph {
                let ellipsis = self.write.CreateEllipsisTrimmingSign(&font)?;
                font.SetTrimming(
                    &DWRITE_TRIMMING {
                        granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                        ..Default::default()
                    },
                    &ellipsis,
                )?;
            }
            self.fonts.borrow_mut().insert(key, font.clone());
            Ok(font)
        }
    }
    fn scaled(&self, src: &IWICBitmapSource, n: i32) -> Option<ID2D1Bitmap> {
        unsafe {
            let mut width = 0;
            let mut height = 0;
            src.GetSize(&mut width, &mut height).ok()?;
            if width > n as u32 && height > n as u32 {
                let scaler = self.wic.CreateBitmapScaler().ok()?;
                scaler
                    .Initialize(src, n as u32, n as u32, WICBitmapInterpolationModeFant)
                    .ok()?;
                return self.target.CreateBitmapFromWicBitmap(&scaler, None).ok();
            }
            self.target.CreateBitmapFromWicBitmap(src, None).ok()
        }
    }
    fn bitmap(&self, path: &str, n: i32) -> Option<ID2D1Bitmap> {
        unsafe {
            let small = n <= 16;
            let key = (path.to_owned(), n);
            if let Some(b) = self.icons.borrow().get(&key) {
                return b.clone();
            }
            let b = if let Some(file) = path.strip_prefix("asset:") {
                let decoder = self
                    .wic
                    .CreateDecoderFromFilename(
                        windows::core::PCWSTR(wide(file).as_ptr()),
                        None,
                        windows::Win32::Foundation::GENERIC_READ,
                        WICDecodeMetadataCacheOnLoad,
                    )
                    .ok()?;
                let src = decoder.GetFrame(0).ok()?;
                let src = WICConvertBitmapSource(&GUID_WICPixelFormat32bppPBGRA, &src).ok()?;
                self.scaled(&src, n)
            } else {
                let h = system::icon_handle(path, small);
                if h.is_null() {
                    None
                } else {
                    let source = self
                        .wic
                        .CreateBitmapFromHICON(windows::Win32::UI::WindowsAndMessaging::HICON(h));
                    DestroyIcon(h);
                    source
                        .ok()
                        .and_then(|src| {
                            WICConvertBitmapSource(&GUID_WICPixelFormat32bppPBGRA, &src).ok()
                        })
                        .and_then(|src| self.scaled(&src, n))
                }
            };
            let mut cache = self.icons.borrow_mut();
            if cache.len() >= 512 {
                cache.clear()
            }
            cache.insert(key, b.clone());
            b
        }
    }
}
thread_local! {static GPU:RefCell<Option<Renderer>>=const{RefCell::new(None)};}
pub struct Canvas<'a> {
    renderer: &'a Renderer,
    assets: &'a HashMap<String, String>,
    pub w: i32,
    pub h: i32,
    pub progress: f32,
    pub mouse: (i32, i32),
    pub hits: Vec<(R, Action)>,
}
impl Canvas<'_> {
    pub fn fill(&self, r: R, c: u32, rad: i32) {
        unsafe {
            if r.2 <= 0 || r.3 <= 0 {
                return;
            }
            let g = self.renderer;
            g.brush.SetColor(&color(
                match c {
                    0x222c3a | 0x212b39 | 0x273342 => 0x262628,
                    0x354151 | 0x303b49 | 0x303e50 => 0x363638,
                    _ => c,
                },
                match c {
                    0x19191b => 0.045,
                    0x202123 => 0.12,
                    0x1e1e21 => 0.03,
                    HOVER => 0.28 + 0.46 * self.progress,
                    LINE => 0.8,
                    0x222c3a | 0x212b39 => 0.64,
                    _ => 1.,
                },
            ));
            g.target.FillRoundedRectangle(
                &D2D1_ROUNDED_RECT {
                    rect: r.rect(),
                    radiusX: rad as f32,
                    radiusY: rad as f32,
                },
                &g.brush,
            );
        }
    }
    pub fn hit(&mut self, r: R, a: Action) {
        if r.contains(self.mouse.0, self.mouse.1) {
            self.fill(r, HOVER, 7)
        }
        self.hits.push((r, a))
    }
    pub fn text(&self, r: R, s: &str, size: i32, col: u32, center: bool) {
        unsafe {
            let glyph = s
                .chars()
                .next()
                .is_some_and(|c| ('\u{e000}'..='\u{f8ff}').contains(&c))
                && s.chars().count() == 1;
            let g = self.renderer;
            if let Ok(font) = g.font(glyph, center, size) {
                g.brush.SetColor(&color(col, 1.));
                if r.2 <= 0 || r.3 <= 0 || s.is_empty() {
                    return;
                }
                let key = LayoutKey {
                    label: s.to_owned(),
                    size,
                    align: font.GetTextAlignment().0,
                };
                let mut layouts = g.layouts.borrow_mut();
                if layouts.len() >= 1024 {
                    layouts.clear();
                }
                let layout = match layouts.entry(key) {
                    std::collections::hash_map::Entry::Occupied(e) => e.into_mut(),
                    std::collections::hash_map::Entry::Vacant(e) => {
                        let Ok(l) = g.write.CreateTextLayout(
                            &s.encode_utf16().collect::<Vec<_>>(),
                            &font,
                            r.2 as f32,
                            r.3 as f32,
                        ) else {
                            return;
                        };
                        e.insert(l)
                    }
                };
                if layout.GetMaxWidth() != r.2 as f32 {
                    let _ = layout.SetMaxWidth(r.2 as f32);
                }
                if layout.GetMaxHeight() != r.3 as f32 {
                    let _ = layout.SetMaxHeight(r.3 as f32);
                }
                g.target.DrawTextLayout(
                    windows_numerics::Vector2 {
                        X: r.0 as f32,
                        Y: r.1 as f32,
                    },
                    layout as &IDWriteTextLayout,
                    &g.brush,
                    D2D1_DRAW_TEXT_OPTIONS_CLIP,
                );
            }
        }
    }
    pub fn wrapped(&self, r: R, text: &str) {
        unsafe {
            let g = self.renderer;
            if let Ok(font) = g.font(false, false, 13)
                && let Ok(layout) = g.write.CreateTextLayout(
                    &text.encode_utf16().collect::<Vec<_>>(),
                    &font,
                    r.2 as f32,
                    r.3 as f32,
                )
            {
                let _ = layout.SetWordWrapping(DWRITE_WORD_WRAPPING_WRAP);
                let _ = layout.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_NEAR);
                g.brush.SetColor(&color(WHITE, 1.));
                g.target.DrawTextLayout(
                    windows_numerics::Vector2 {
                        X: r.0 as f32,
                        Y: r.1 as f32,
                    },
                    &layout,
                    &g.brush,
                    D2D1_DRAW_TEXT_OPTIONS_CLIP,
                );
            }
        }
    }
    pub fn chart(&self, r: R, data: &[Option<f64>], col: u32) {
        self.series(r, data, col, true)
    }
    pub fn series(&self, r: R, data: &[Option<f64>], col: u32, filled: bool) {
        use windows_numerics::Vector2;
        if r.2 <= 0 || r.3 <= 0 {
            return;
        }
        unsafe {
            let g = self.renderer;
            let t = &g.target;
            let Ok(path) = g.factory.CreatePathGeometry() else {
                return;
            };
            let Ok(sink) = path.Open() else { return };
            let bottom = (r.1 + r.3) as f32;
            let mut points = vec![];
            for i in 0usize..60 {
                let value = data
                    .get(i.wrapping_sub(60usize.saturating_sub(data.len())))
                    .copied()
                    .flatten()
                    .unwrap_or_default();
                points.push(Vector2 {
                    X: r.0 as f32 + (i as f32 * r.2 as f32 / 59.),
                    Y: bottom - (value.clamp(0., 100.) as f32 * r.3 as f32 / 100.),
                })
            }
            sink.BeginFigure(
                Vector2 {
                    X: r.0 as f32,
                    Y: bottom,
                },
                D2D1_FIGURE_BEGIN_FILLED,
            );
            for p in &points {
                sink.AddLine(*p)
            }
            sink.AddLine(Vector2 {
                X: (r.0 + r.2) as f32,
                Y: bottom,
            });
            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
            if sink.Close().is_err() {
                return;
            }
            g.brush.SetColor(&color(col, 0.64));
            if filled {
                t.FillGeometry(&path, &g.brush, None);
            }
            g.brush.SetColor(&color(col, 0.95));
            for pair in points.windows(2) {
                t.DrawLine(
                    pair[0],
                    pair[1],
                    &g.brush,
                    if r.2 > 80 { 1.5 } else { 0.8 },
                    None,
                )
            }
        }
    }
    pub fn right(&self, r: R, s: &str, size: i32, col: u32) {
        unsafe {
            let g = self.renderer;
            if let Ok(font) = g.font(false, false, size) {
                let _ = font.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_TRAILING);
                self.text(r, s, size, col, false);
                let _ = font.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING);
            }
        }
    }
    pub fn label(&self, r: R, s: &str) {
        self.text(r, s, 14, WHITE, false)
    }
    pub fn menu_icon(&self, r: R, glyph: &str) {
        self.text(r, glyph, 16, WHITE, true);
        let R(x, y, _, _) = r;
        let clip = match glyph {
            "\u{e8c6}" => R(x + 9, y + 19, 18, 8),
            "\u{e8c8}" => R(x + 14, y + 9, 13, 12),
            "\u{e8ac}" => R(x + 17, y + 9, 4, 18),
            "\u{e72d}" => R(x + 16, y + 9, 11, 11),
            _ => return,
        };
        unsafe {
            self.renderer
                .target
                .PushAxisAlignedClip(&clip.rect(), D2D1_ANTIALIAS_MODE_ALIASED);
            self.text(r, glyph, 16, 0x71c8f9, true);
            self.renderer.target.PopAxisAlignedClip();
        }
    }
    pub fn glyph(&self, r: R, s: &str) {
        self.text(r, s, 17, WHITE, true)
    }
    pub fn shell_bitmap(&self, bitmap: HBITMAP, x: i32, y: i32) -> bool {
        if (bitmap as usize) <= 12 || bitmap as isize == -1 {
            return false;
        }
        unsafe {
            let g = self.renderer;
            let Ok(source) = g.wic.CreateBitmapFromHBITMAP(
                windows::Win32::Graphics::Gdi::HBITMAP(bitmap),
                windows::Win32::Graphics::Gdi::HPALETTE::default(),
                WICBitmapUsePremultipliedAlpha,
            ) else {
                return false;
            };
            let Ok(src) = WICConvertBitmapSource(&GUID_WICPixelFormat32bppPBGRA, &source) else {
                return false;
            };
            let Some(b) = g.scaled(&src, 16) else {
                return false;
            };
            g.target.DrawBitmap(
                &b,
                Some(&R(x, y, 16, 16).rect()),
                1.,
                D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                None,
            );
            true
        }
    }
    pub fn icon(&self, x: i32, y: i32, n: i32, path: &str) {
        let original = path;
        let path = self
            .assets
            .get(&path.to_lowercase())
            .map_or(path, String::as_str);
        unsafe {
            let g = self.renderer;
            if let Some(b) = g
                .bitmap(path, n)
                .or_else(|| g.bitmap(original, n))
                .or_else(|| g.bitmap("stock:2", n))
            {
                g.target.DrawBitmap(
                    &b,
                    Some(&R(x, y, n, n).rect()),
                    1.,
                    D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                    None,
                );
            }
        }
    }
}
pub fn label_width(text: &str) -> i32 {
    GPU.with(|cell| unsafe {
        let mut slot = cell.borrow_mut();
        if slot.is_none() {
            *slot = Renderer::new().ok();
        }
        let g = slot.as_ref()?;
        let font = g.font(false, false, 12).ok()?;
        let layout = g
            .write
            .CreateTextLayout(&text.encode_utf16().collect::<Vec<_>>(), &font, 4096., 32.)
            .ok()?;
        let mut metrics = DWRITE_TEXT_METRICS::default();
        layout.GetMetrics(&mut metrics).ok()?;
        Some(metrics.width.ceil() as i32)
    })
    .unwrap_or(110)
}
pub fn clear_tray() {
    GPU.with(|cell| {
        if let Ok(slot) = cell.try_borrow()
            && let Some(g) = slot.as_ref()
        {
            g.icons
                .borrow_mut()
                .retain(|(key, _), _| !key.starts_with("tray:"));
        }
    });
}
pub fn shutdown() {
    GPU.with(|g| g.replace(None));
}

// Cache a device-resolution surface for the duration of a drag.
struct DragSurface {
    dc: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
    w: i32,
    h: i32,
    cols: i32,
    manager_side: Option<i32>,
}
impl Drop for DragSurface {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            DeleteObject(self.bitmap);
            DeleteDC(self.dc);
        }
    }
}
impl DragSurface {
    fn new(w: i32, h: i32, cols: i32, manager_side: Option<i32>) -> Option<Self> {
        if i64::from(w) * i64::from(h) > 12_000_000 {
            return None;
        }
        unsafe {
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w,
                    biHeight: -h,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB,
                    ..Default::default()
                },
                ..Default::default()
            };
            let dc = CreateCompatibleDC(null_mut());
            if dc.is_null() {
                return None;
            }
            let mut bits = null_mut();
            let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            if bitmap.is_null() {
                DeleteDC(dc);
                return None;
            }
            let old = SelectObject(dc, bitmap);
            if old.is_null() {
                DeleteObject(bitmap);
                DeleteDC(dc);
                return None;
            }
            Some(Self {
                dc,
                bitmap,
                old,
                w,
                h,
                cols,
                manager_side,
            })
        }
    }
    fn present(&self, dst: HDC, w: i32, h: i32) -> bool {
        unsafe {
            let blit = |x, y, width, height, sx| {
                BitBlt(dst, x, y, width, height, self.dc, sx, y, SRCCOPY) != 0
            };
            if let Some(side) = self.manager_side {
                // Preserve both alignments without scaling text. The search box stays
                // centered, command buttons and numeric columns follow the right edge.
                let middle = (self.w / 3).min(600) + 46;
                let x = (w - middle) / 2;
                let right = x + middle;
                if !(blit(0, 0, x, 41, 0)
                    && blit(x, 0, middle, 41, (self.w - middle) / 2)
                    && blit(right, 0, w - right, 41, self.w - (w - right))
                    && blit(0, 41, side, h - 85, 0)
                    && BitBlt(dst, 0, h - 44, side, 44, self.dc, 0, self.h - 44, SRCCOPY) != 0
                    && blit(side, 41, w - side - 400, 50, side)
                    && blit(w - 400, 41, 400, 50, self.w - 400))
                {
                    return false;
                }
                let mut left = side;
                let mut src = side;
                let mut fraction = 0;
                for (i, (_, weight, _)) in manager::PROCESS_COLUMNS.iter().enumerate() {
                    fraction += weight;
                    let end = side + (w - side) * fraction / 1000;
                    let src_end = side + (self.w - side) * fraction / 1000;
                    // Include the following divider in the same transfer.
                    let start = left + i32::from(left != side);
                    let width = end - start + i32::from(fraction != 1000);
                    let sx = if (2..7).contains(&i) {
                        src_end - width + 1
                    } else {
                        src + i32::from(left != side)
                    };
                    let ok = blit(start, 91, width, h - 91, sx);
                    if !ok {
                        return false;
                    }
                    left = end;
                    src = src_end;
                }
                return true;
            }
            blit(0, 0, w - 129, 32, 0)
                && blit(w - 129, 0, 129, 32, self.w - 129)
                && blit(0, 32, w - 267, 46, 0)
                && blit(w - 267, 32, 267, 46, self.w - 267)
                && blit(0, 78, w, h - 78, 0)
        }
    }
}
thread_local! {static SURFACE_CACHE:RefCell<Option<DragSurface>>=const{RefCell::new(None)};}
pub fn drop_drag_surface() {
    SURFACE_CACHE.with_borrow_mut(|cache| *cache = None);
}
pub fn prepare_drag(k: usize, w: i32, h: i32, s: &mut State) -> bool {
    if w < 520 || h < 380 {
        return false;
    }
    let manager_side = if k == MANAGER {
        if s.manager.page != 0 || w < 800 {
            return false;
        }
        Some(if s.manager.collapsed || w < 920 {
            49
        } else {
            242
        })
    } else {
        None
    };
    let cols = if k == FILES && s.dir.is_empty() {
        ((w - 173) / 268).max(1).min(s.drives.len() as i32)
    } else {
        0
    };
    SURFACE_CACHE.with_borrow_mut(|cache| {
        if cache.as_ref().is_none_or(|b| {
            b.w < w
                || b.h < h
                || b.cols != cols
                || b.manager_side != manager_side
                || (k == MANAGER && b.w - w > 512)
        }) {
            *cache = None;
            let width = if k == MANAGER {
                let max = if !s.manager.collapsed && w < 920 {
                    919
                } else {
                    i32::MAX
                };
                (w + 128).min(max)
            } else if cols > 0 && cols < s.drives.len() as i32 {
                173 + (cols + 1) * 268 - 1
            } else {
                (w + 383) & !255
            };
            let Some(b) = DragSurface::new(width, (h + 255) & !127, cols, manager_side) else {
                return false;
            };
            if unsafe { render(s.win[k], b.dc, k, s, b.w, b.h, true) }.is_err() {
                return false;
            }
            *cache = Some(b);
        }
        true
    })
}
pub unsafe fn paint(hwnd: HWND, k: usize, s: &mut State) {
    unsafe {
        let mut ps = PAINTSTRUCT::default();
        let dc = BeginPaint(hwnd, &mut ps);
        let mut rect = RECT::default();
        GetClientRect(hwnd, &mut rect);
        let (w, h) = (rect.right, rect.bottom);
        if w > 0
            && h > 0
            && ps.rcPaint.right > ps.rcPaint.left
            && ps.rcPaint.bottom > ps.rcPaint.top
        {
            let cached = if matches!(k, FILES | MANAGER) && resize::active() == Some(hwnd) {
                prepare_drag(k, w, h, s)
                    && SURFACE_CACHE
                        .with_borrow(|slot| slot.as_ref().is_some_and(|b| b.present(dc, w, h)))
            } else {
                if matches!(k, FILES | MANAGER) && resize::active().is_none() {
                    drop_drag_surface();
                }
                false
            };
            let result = if cached {
                Ok(())
            } else {
                render(hwnd, dc, k, s, w, h, false)
            };
            if result.is_err() {
                shutdown();
                redraw(hwnd);
            }
        }
        EndPaint(hwnd, &ps);
    }
}

unsafe fn render(
    hwnd: HWND,
    dc: HDC,
    k: usize,
    s: &mut State,
    w: i32,
    h: i32,
    snapshot: bool,
) -> Result<()> {
    unsafe {
        GPU.with(|cell| -> Result<()> {
            let mut slot = cell.borrow_mut();
            if slot.is_none() {
                *slot = Some(Renderer::new()?);
            }
            let g = slot.as_ref().unwrap();
            let bounds = windows::Win32::Foundation::RECT {
                right: w,
                bottom: h,
                ..Default::default()
            };
            g.target
                .BindDC(windows::Win32::Graphics::Gdi::HDC(dc), &bounds)?;
            g.target.BeginDraw();
            let progress = s.motion[k].map_or(1., |t| {
                1. - (1. - (t.elapsed().as_secs_f32() / 0.145).min(1.)).powi(3)
            });
            let opacity = if !s.glass[k] {
                1.
            } else {
                s.bar.alpha() as f32 / 100.
            };
            g.target.Clear(Some(&color(0x202022, opacity)));
            let mut c = Canvas {
                progress,
                renderer: g,
                assets: &s.icons,
                w,
                h,
                mouse: if snapshot { (-1, -1) } else { s.mouse[k] },
                hits: vec![],
            };
            ui::render(&mut c, k, s);
            if snapshot {
                return g.target.EndDraw(None, None);
            }
            if k == DOCK || k == TRAY {
                s.bar.hits.insert(hwnd, c.hits);
            } else {
                s.hits[k] = c.hits;
            }
            g.target.EndDraw(None, None)
        })
    }
}
