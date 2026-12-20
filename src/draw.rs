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
            t.FillGeometry(&path, &g.brush, None);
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
    pub fn glyph(&self, r: R, s: &str) {
        self.text(r, s, 17, WHITE, true)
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
            let result = GPU.with(|cell| -> Result<()> {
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
                    mouse: s.mouse[k],
                    hits: vec![],
                };
                ui::render(&mut c, k, s);
                if k == DOCK || k == TRAY {
                    s.bar.hits.insert(hwnd, c.hits);
                } else {
                    s.hits[k] = c.hits;
                }
                g.target.EndDraw(None, None)
            });
            if result.is_err() {
                shutdown();
                redraw(hwnd);
            }
        }
        EndPaint(hwnd, &ps);
    }
}
