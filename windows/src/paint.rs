//! Everything the app draws: one Direct2D surface that Windows itself puts on screen, below any real text box in the window.

use windows::{
    Win32::{
        Foundation::{E_NOTIMPL, HMODULE, HWND},
        Graphics::{
            Direct2D::{Common::*, *},
            Direct3D::*,
            Direct3D11::*,
            DirectComposition::*,
            DirectWrite::*,
            Dxgi::{Common::*, *},
        },
    },
    core::*,
};
use crate::rules::path::Step;
use windows_numerics::{Matrix3x2, Vector2};

pub struct Paint {
    pub draw: ID2D1DeviceContext,
    pub write: IDWriteFactory,
    brush: ID2D1SolidColorBrush,
    chain: IDXGISwapChain1,
    // these keep the picture on screen for as long as they live
    _screen: Option<(IDCompositionDevice, IDCompositionTarget, IDCompositionVisual)>,
    /// The first of the wanted letters this PC has: Windows 10 lacks the newer ones.
    family: String,
    pub scale: f32,
    pub size: (f32, f32),
}

pub fn rgb(hex: u32) -> D2D1_COLOR_F {
    let part = |shift: u32| (hex >> shift & 255) as f32 / 255.0;
    D2D1_COLOR_F { r: part(16), g: part(8), b: part(0), a: 1.0 }
}

pub fn area(x: f32, y: f32, w: f32, h: f32) -> D2D_RECT_F {
    D2D_RECT_F { left: x, top: y, right: x + w, bottom: y + h }
}

/// A colour, and how much of it covers what is below.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Ink(pub u32, pub f32);
impl Ink {
    pub const WHITE: Ink = Ink(0xFFFFFF, 1.0);
    pub const BLACK: Ink = Ink(0, 1.0);
    /// The same colour, seen through more.
    pub fn a(self, part: f32) -> Ink { Ink(self.0, self.1 * part) }
    pub fn color(self) -> D2D1_COLOR_F { D2D1_COLOR_F { a: self.1, ..rgb(self.0) } }
}
impl From<u32> for Ink {
    fn from(hex: u32) -> Ink { Ink(hex, 1.0) }
}

fn first_font(write: &IDWriteFactory, wanted: &[&str]) -> String {
    let has = |name: &str| unsafe {
        let mut fonts = None;
        write.GetSystemFontCollection(&mut fonts, false).ok()?;
        let (mut at, mut there) = (0, windows::core::BOOL(0));
        fonts?.FindFamilyName(&HSTRING::from(name), &mut at, &mut there).ok()?;
        there.as_bool().then(|| name.to_string())
    };
    wanted.iter().find_map(|name| has(name)).unwrap_or_else(|| wanted[0].into())
}

/// How a text is set. `lines` 1 ends in dots where it does not fit; 0 goes on below.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Type { pub size: f32, pub weight: i32, pub space: f32, pub lines: u32, pub align: u8, pub rows: f32, pub even: bool }
pub const fn ty(size: f32, weight: i32) -> Type { Type { size, weight, space: 0.0, lines: 1, align: 0, rows: 1.35, even: false } }
impl Type {
    pub const fn space(self, space: f32) -> Type { Type { space, ..self } }
    pub const fn wrap(self) -> Type { Type { lines: 0, ..self } }
    pub const fn middle(self) -> Type { Type { align: 1, ..self } }
    pub const fn right(self) -> Type { Type { align: 2, ..self } }
    /// Every digit takes the same room, so that a running clock stays still.
    pub const fn even(self) -> Type { Type { even: true, ..self } }
    /// How tall a line is, as a part of the letters' size.
    pub const fn rows(self, rows: f32) -> Type { Type { rows, ..self } }
}

impl Paint {
    pub fn new(window: HWND, (w, h): (u32, u32), scale: f32) -> Result<Self> {
        unsafe {
            let mut device = None;
            // a PC without a usable graphics card gets Windows' own software one
            for kind in [D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP] {
                if D3D11CreateDevice(None, kind, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION, Some(&mut device), None, None).is_ok() {
                    break;
                }
            }
            let device: IDXGIDevice = device.ok_or_else(Error::from_thread)?.cast()?;
            // one picture waits for the screen at most: they come evenly, and the page follows the mouse closer
            if let Ok(device) = device.cast::<IDXGIDevice1>() { let _ = device.SetMaximumFrameLatency(1); }
            let factory: IDXGIFactory2 = device.GetAdapter()?.GetParent()?;
            let desc = DXGI_SWAP_CHAIN_DESC1 {
                Width: w.max(1),
                Height: h.max(1),
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                BufferCount: 2,
                SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
                AlphaMode: DXGI_ALPHA_MODE_IGNORE,
                ..Default::default()
            };
            let composed = || -> Result<_> {
                let screen: IDCompositionDevice = DCompositionCreateDevice(&device)?;
                let chain = factory.CreateSwapChainForComposition(&device, &desc, None)?;
                let target = screen.CreateTargetForHwnd(window, false)?;
                let visual = screen.CreateVisual()?;
                visual.SetContent(&chain)?;
                target.SetRoot(&visual)?;
                screen.Commit()?;
                Ok((chain, Some((screen, target, visual))))
            };
            // where Windows can't put the picture together itself (Wine, for one) it goes straight into the window
            let (chain, screen) = match composed() {
                Ok(both) => both,
                Err(_) => (factory.CreateSwapChainForHwnd(&device, window, &DXGI_SWAP_CHAIN_DESC1 { AlphaMode: DXGI_ALPHA_MODE_UNSPECIFIED, ..desc }, None, None)?, None),
            };

            let draw = D2D1CreateDevice(&device, None)?.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
            let brush = draw.CreateSolidColorBrush(&rgb(0), None)?;
            let write: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let family = first_font(&write, &["Segoe UI", "Inter"]);
            let mut paint = Self { draw, write, brush, chain, _screen: screen, family, scale, size: (0.0, 0.0) };
            paint.attach(w, h)?;
            Ok(paint)
        }
    }

    fn attach(&mut self, w: u32, h: u32) -> Result<()> {
        unsafe {
            let surface: IDXGISurface = self.chain.GetBuffer(0)?;
            let dpi = 96.0 * self.scale;
            let options = D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_IGNORE },
                dpiX: dpi,
                dpiY: dpi,
                bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
                ..Default::default()
            };
            let bitmap = self.draw.CreateBitmapFromDxgiSurface(&surface, Some(&options))?;
            self.draw.SetTarget(&bitmap);
            self.draw.SetDpi(dpi, dpi);
        }
        self.size = (w as f32 / self.scale, h as f32 / self.scale);
        Ok(())
    }

    /// [w] and [h] in pixels. Everything else here is in units that are the same size on every screen.
    pub fn resize(&mut self, w: u32, h: u32, scale: f32) -> Result<()> {
        self.scale = scale;
        unsafe {
            self.draw.SetTarget(None);
            self.chain.ResizeBuffers(0, w.max(1), h.max(1), DXGI_FORMAT_UNKNOWN, DXGI_SWAP_CHAIN_FLAG(0))?;
        }
        self.attach(w.max(1), h.max(1))
    }

    pub fn begin(&self, back: Ink) {
        unsafe {
            self.draw.BeginDraw();
            self.draw.Clear(Some(&back.color()));
        }
    }
    /// An error means the same as in [Paint::frame].
    pub fn end(&self) -> Result<()> { unsafe { self.draw.EndDraw(None, None).and_then(|_| self.chain.Present(1, DXGI_PRESENT(0)).ok()) } }

    /// An error here means the graphics card went away (sleep, driver update): the caller makes a new [Paint].
    pub fn frame(&self, back: u32, scene: impl FnOnce(&Self)) -> Result<()> {
        unsafe {
            self.draw.BeginDraw();
            self.draw.Clear(Some(&rgb(back)));
            scene(self);
            self.draw.EndDraw(None, None)?;
            self.chain.Present(1, DXGI_PRESENT(0)).ok()
        }
    }

    pub fn fill(&self, r: D2D_RECT_F, round: f32, color: u32) {
        unsafe {
            self.brush.SetColor(&rgb(color));
            self.draw.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: r, radiusX: round, radiusY: round }, &self.brush);
        }
    }

    pub fn font(&self, size: f32, weight: i32) -> Result<IDWriteTextFormat> {
        unsafe {
            let font = self.write.CreateTextFormat(w!("Segoe UI Variable Text"), None, DWRITE_FONT_WEIGHT(weight), DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size, w!("en-us"))?;
            font.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            let dots = self.write.CreateEllipsisTrimmingSign(&font)?;
            font.SetTrimming(&DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, ..Default::default() }, &dots)?;
            Ok(font)
        }
    }

    pub fn lay_out(&self, text: &str, font: &IDWriteTextFormat, width: f32) -> Result<IDWriteTextLayout> {
        let text: Vec<u16> = text.encode_utf16().collect();
        unsafe { self.write.CreateTextLayout(&text, font, width, 10_000.0) }
    }

    pub fn text(&self, text: &IDWriteTextLayout, x: f32, y: f32, color: u32) {
        unsafe {
            self.brush.SetColor(&rgb(color));
            self.draw.DrawTextLayout(Vector2 { X: x, Y: y }, text, &self.brush, D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT);
        }
    }

    // ---- what the native app draws with ----

    pub fn family(&self) -> &str { &self.family }
    pub fn find_family(&self, wanted: &[&str]) -> String { first_font(&self.write, wanted) }
    pub fn use_family(&mut self, name: &str) { self.family = name.into(); }
    pub fn set_family(&mut self, wanted: &[&str]) { self.family = first_font(&self.write, wanted); }

    fn ink(&self, ink: Ink) -> &ID2D1SolidColorBrush {
        unsafe { self.brush.SetColor(&ink.color()) };
        &self.brush
    }
    pub fn round(&self, rect: D2D_RECT_F, corner: f32, ink: Ink) { self.round_with(rect, corner, self.ink(ink)); }
    fn round_with(&self, rect: D2D_RECT_F, corner: f32, brush: &ID2D1Brush) {
        unsafe {
            if corner <= 0.0 { return self.draw.FillRectangle(&rect, brush); }
            self.draw.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect, radiusX: corner, radiusY: corner }, brush);
        }
    }
    /// A line of [wide] just inside the edge.
    pub fn border(&self, r: D2D_RECT_F, corner: f32, wide: f32, ink: Ink) {
        let half = wide / 2.0;
        let rect = D2D_RECT_F { left: r.left + half, top: r.top + half, right: r.right - half, bottom: r.bottom - half };
        let corner = (corner - half).max(0.0);
        unsafe { self.draw.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect, radiusX: corner, radiusY: corner }, self.ink(ink), wide, None) };
    }
    /// The same with gaps in it.
    pub fn dashed(&self, r: D2D_RECT_F, corner: f32, wide: f32, ink: Ink) {
        let half = wide / 2.0;
        let rect = D2D_RECT_F { left: r.left + half, top: r.top + half, right: r.right - half, bottom: r.bottom - half };
        let look = D2D1_STROKE_STYLE_PROPERTIES { dashStyle: D2D1_DASH_STYLE_CUSTOM, miterLimit: 4.0, ..Default::default() };
        unsafe {
            let style = self.draw.GetFactory().and_then(|f| f.CreateStrokeStyle(&look, Some(&[3.0, 3.0]))).ok();
            self.draw.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect, radiusX: corner, radiusY: corner }, self.ink(ink), wide, style.as_ref());
        }
    }
    pub fn clip(&self, rect: D2D_RECT_F) { unsafe { self.draw.PushAxisAlignedClip(&rect, D2D1_ANTIALIAS_MODE_ALIASED) } }
    pub fn unclip(&self) { unsafe { self.draw.PopAxisAlignedClip() } }

    fn stops(&self, stops: &[(f32, Ink)]) -> Result<ID2D1GradientStopCollection> {
        let stops: Vec<_> = stops.iter().map(|(position, ink)| D2D1_GRADIENT_STOP { position: *position, color: ink.color() }).collect();
        let target: ID2D1RenderTarget = self.draw.cast()?;
        unsafe { target.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP) }
    }
    pub fn slope(&self, from: (f32, f32), to: (f32, f32), stops: &[(f32, Ink)]) -> Result<ID2D1LinearGradientBrush> {
        let points = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: Vector2 { X: from.0, Y: from.1 }, endPoint: Vector2 { X: to.0, Y: to.1 } };
        unsafe { self.draw.CreateLinearGradientBrush(&points, None, &self.stops(stops)?) }
    }
    pub fn sloped(&self, rect: D2D_RECT_F, corner: f32, from: (f32, f32), to: (f32, f32), stops: &[(f32, Ink)]) {
        if let Ok(brush) = self.slope(from, to, stops) { self.round_with(rect, corner, &brush); }
    }
    pub fn glow(&self, rect: D2D_RECT_F, middle: (f32, f32), wide: f32, stops: &[(f32, Ink)]) {
        let shape = D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES { center: Vector2 { X: middle.0, Y: middle.1 }, gradientOriginOffset: Vector2::default(), radiusX: wide, radiusY: wide };
        let made = self.stops(stops).and_then(|stops| unsafe { self.draw.CreateRadialGradientBrush(&shape, None, &stops) });
        if let Ok(brush) = made { self.round_with(rect, 0.0, &brush); }
    }

    /// [pixels] are blue, green, red, alpha, with the colours already multiplied by the alpha.
    pub fn picture(&self, w: u32, h: u32, pixels: &[u8]) -> Result<ID2D1Bitmap1> {
        assert!(pixels.len() >= w as usize * h as usize * 4);
        let options = D2D1_BITMAP_PROPERTIES1 { pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED }, dpiX: 96.0, dpiY: 96.0, ..Default::default() };
        unsafe { self.draw.CreateBitmap(D2D_SIZE_U { width: w, height: h }, Some(pixels.as_ptr() as _), w * 4, &options) }
    }
    /// New pixels for a picture of the same size. False when it has another.
    pub fn refresh(&self, picture: &ID2D1Bitmap1, w: u32, h: u32, pixels: &[u8]) -> bool {
        assert!(pixels.len() >= w as usize * h as usize * 4);
        let size = unsafe { picture.GetPixelSize() };
        (size.width, size.height) == (w, h) && unsafe { picture.CopyFromMemory(None, pixels.as_ptr() as _, w * 4) }.is_ok()
    }
    /// Fills the area with the picture; what does not fit is cut off at both sides.
    pub fn image(&self, picture: &ID2D1Bitmap1, r: D2D_RECT_F, corner: f32, alpha: f32) {
        unsafe {
            let size = picture.GetSize();
            let (w, h) = (r.right - r.left, r.bottom - r.top);
            let zoom = (w / size.width).max(h / size.height);
            let Ok(brush) = self.draw.CreateBitmapBrush(picture, None, None) else { return };
            brush.SetInterpolationMode(D2D1_BITMAP_INTERPOLATION_MODE_LINEAR);
            brush.SetOpacity(alpha);
            brush.SetTransform(&Matrix3x2 { M11: zoom, M12: 0.0, M21: 0.0, M22: zoom, M31: r.left + (w - size.width * zoom) / 2.0, M32: r.top + (h - size.height * zoom) / 2.0 });
            self.round_with(r, corner, &brush);
        }
    }
    /// Pulls the whole picture over the area.
    pub fn stretch(&self, picture: &ID2D1Bitmap1, r: D2D_RECT_F, alpha: f32) {
        unsafe { self.draw.DrawBitmap(picture, Some(&r), alpha, D2D1_INTERPOLATION_MODE_LINEAR, None, None) };
    }

    /// What has been drawn so far, blurred by about [spread]. It is half as large as the window in each direction.
    fn haze(&self, spread: f32) -> Result<ID2D1Bitmap1> {
        unsafe {
            let _ = self.draw.Flush(None, None);
            let screen: ID2D1Bitmap1 = self.draw.GetTarget()?.cast()?;
            let size = screen.GetPixelSize();
            let format = D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_IGNORE };
            let make = |w: u32, h: u32, options| self.draw.CreateBitmap(D2D_SIZE_U { width: w.max(1), height: h.max(1) }, None, 0, &D2D1_BITMAP_PROPERTIES1 { pixelFormat: format, dpiX: 96.0, dpiY: 96.0, bitmapOptions: options, ..Default::default() });
            // what is on screen so far, copied by the graphics card itself
            let from: ID3D11Texture2D = self.chain.GetBuffer(0)?;
            let device = from.GetDevice()?;
            let mut desc = D3D11_TEXTURE2D_DESC::default();
            from.GetDesc(&mut desc);
            (desc.BindFlags, desc.MiscFlags) = (D3D11_BIND_SHADER_RESOURCE.0 as u32, 0);
            let mut copy = None;
            device.CreateTexture2D(&desc, None, Some(&mut copy))?;
            let copy = copy.ok_or_else(Error::from_thread)?;
            device.GetImmediateContext()?.CopyResource(&copy, &from);
            let seen = self.draw.CreateBitmapFromDxgiSurface(&copy.cast::<IDXGISurface>()?, Some(&D2D1_BITMAP_PROPERTIES1 { pixelFormat: format, dpiX: 96.0, dpiY: 96.0, bitmapOptions: D2D1_BITMAP_OPTIONS_NONE, ..Default::default() }))?;
            // halved again and again, then doubled back: far cheaper than a real blur and looks the same
            let steps = (spread * self.scale * 1.4).log2().ceil().clamp(1.0, 6.0) as u32;
            self.draw.SetDpi(96.0, 96.0);
            let done = || -> Result<ID2D1Bitmap1> {
                let mut sizes = vec![(size.width, size.height)];
                let mut now = seen;
                for _ in 0..steps { let (w, h) = *sizes.last().unwrap(); let next = (w.div_ceil(2), h.div_ceil(2)); now = self.redrawn(&now, make(next.0, next.1, D2D1_BITMAP_OPTIONS_TARGET)?); sizes.push(next); }
                for (w, h) in sizes[1..steps as usize].iter().rev() { now = self.redrawn(&now, make(*w, *h, D2D1_BITMAP_OPTIONS_TARGET)?); }
                Ok(now)
            };
            let hazy = done();
            self.draw.SetTarget(&screen);
            self.draw.SetDpi(96.0 * self.scale, 96.0 * self.scale);
            hazy
        }
    }
    fn redrawn(&self, from: &ID2D1Bitmap1, to: ID2D1Bitmap1) -> ID2D1Bitmap1 {
        unsafe {
            self.draw.SetTarget(&to);
            let size = to.GetSize();
            self.draw.DrawBitmap(from, Some(&D2D_RECT_F { left: 0.0, top: 0.0, right: size.width, bottom: size.height }), 1.0, D2D1_INTERPOLATION_MODE_LINEAR, None, None);
        }
        to
    }
    /// What is drawn from here on goes into a picture of its own, until [Paint::back].
    pub fn aside(&self, w: u32, h: u32) -> Result<ID2D1Bitmap1> {
        unsafe {
            let screen: ID2D1Bitmap1 = self.draw.GetTarget()?.cast()?;
            let format = D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_IGNORE };
            let page = self.draw.CreateBitmap(D2D_SIZE_U { width: w, height: h }, None, 0, &D2D1_BITMAP_PROPERTIES1 { pixelFormat: format, dpiX: 96.0, dpiY: 96.0, bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET, ..Default::default() })?;
            self.draw.SetTarget(&page);
            self.draw.SetDpi(96.0, 96.0);
            self.draw.Clear(Some(&rgb(0)));
            Ok(screen)
        }
    }
    /// Back to the window. Gives the picture: blue, green, red and 255 for every pixel.
    pub fn back(&self, screen: ID2D1Bitmap1) -> Result<Vec<u8>> {
        unsafe {
            let drawn = self.draw.Flush(None, None);
            let page: Result<ID2D1Bitmap1> = self.draw.GetTarget().and_then(|t| t.cast());
            self.draw.SetTarget(&screen);
            self.draw.SetDpi(96.0 * self.scale, 96.0 * self.scale);
            // Wine knows no Flush, and the copy below waits for the drawing anyway
            if let Err(why) = drawn && why.code() != E_NOTIMPL { return Err(why); }
            let page = page?;
            let size = page.GetPixelSize();
            let format = D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_IGNORE };
            let copy = self.draw.CreateBitmap(size, None, 0, &D2D1_BITMAP_PROPERTIES1 { pixelFormat: format, dpiX: 96.0, dpiY: 96.0, bitmapOptions: D2D1_BITMAP_OPTIONS_CPU_READ | D2D1_BITMAP_OPTIONS_CANNOT_DRAW, ..Default::default() })?;
            copy.CopyFromBitmap(None, &page, None)?;
            let map = copy.Map(D2D1_MAP_OPTIONS_READ)?;
            let mut out = Vec::with_capacity((size.width * size.height * 4) as usize);
            for y in 0..size.height { out.extend_from_slice(std::slice::from_raw_parts(map.bits.add((y * map.pitch) as usize), size.width as usize * 4)); }
            copy.Unmap()?;
            for p in out.chunks_exact_mut(4) { p[3] = 255; }
            Ok(out)
        }
    }
    /// How far below its top the first line of the text stands.
    pub fn baseline(&self, text: &IDWriteTextLayout) -> f32 {
        let (mut lines, mut n) = ([DWRITE_LINE_METRICS::default(); 1], 0);
        let _ = unsafe { text.GetLineMetrics(Some(&mut lines), &mut n) };
        lines[0].baseline
    }
    /// Blurs what lies under the area, like frosted glass.
    pub fn frost(&self, r: D2D_RECT_F, corner: f32, spread: f32) {
        let Ok(hazy) = self.haze(spread) else { return };
        unsafe {
            let Ok(brush) = self.draw.CreateBitmapBrush(&hazy, None, None) else { return };
            brush.SetInterpolationMode(D2D1_BITMAP_INTERPOLATION_MODE_LINEAR);
            let size = hazy.GetSize();
            brush.SetTransform(&Matrix3x2 { M11: self.size.0 / size.width, M12: 0.0, M21: 0.0, M22: self.size.1 / size.height, M31: 0.0, M32: 0.0 });
            self.round_with(r, corner, &brush);
        }
    }

    pub fn shape(&self, steps: &[Step], even: bool) -> Result<ID2D1PathGeometry> {
        let point = |x: f64, y: f64| Vector2 { X: x as f32, Y: y as f32 };
        unsafe {
            let shape: ID2D1PathGeometry = self.draw.GetFactory()?.CreatePathGeometry()?;
            let sink = shape.Open()?;
            sink.SetFillMode(if even { D2D1_FILL_MODE_ALTERNATE } else { D2D1_FILL_MODE_WINDING });
            let (mut open, mut start) = (false, (0.0, 0.0));
            for step in steps {
                if !open && !matches!(step, Step::Move(..) | Step::Close) { sink.BeginFigure(point(start.0, start.1), D2D1_FIGURE_BEGIN_FILLED); open = true; }
                match *step {
                    Step::Move(x, y) => {
                        if open { sink.EndFigure(D2D1_FIGURE_END_OPEN); }
                        sink.BeginFigure(point(x, y), D2D1_FIGURE_BEGIN_FILLED);
                        (open, start) = (true, (x, y));
                    }
                    Step::Line(x, y) => sink.AddLine(point(x, y)),
                    Step::Curve([a, b, c, d, e, f]) => sink.AddBezier(&D2D1_BEZIER_SEGMENT { point1: point(a, b), point2: point(c, d), point3: point(e, f) }),
                    Step::Close => if open { sink.EndFigure(D2D1_FIGURE_END_CLOSED); open = false; },
                }
            }
            if open { sink.EndFigure(D2D1_FIGURE_END_OPEN); }
            sink.Close()?;
            Ok(shape)
        }
    }
    pub fn pen(&self, round: bool, joined: bool) -> Result<ID2D1StrokeStyle> {
        let cap = if round { D2D1_CAP_STYLE_ROUND } else { D2D1_CAP_STYLE_FLAT };
        let look = D2D1_STROKE_STYLE_PROPERTIES { startCap: cap, endCap: cap, dashCap: cap, lineJoin: if joined { D2D1_LINE_JOIN_ROUND } else { D2D1_LINE_JOIN_MITER }, miterLimit: 4.0, ..Default::default() };
        unsafe { self.draw.GetFactory()?.CreateStrokeStyle(&look, None) }
    }
    /// Draws a shape of [of] units wide into a square of [size].
    pub fn stroke(&self, shape: &ID2D1PathGeometry, (x, y, size, of): (f32, f32, f32, f32), turn: Option<[f32; 6]>, fill: bool, stroke: f32, pen: Option<&ID2D1StrokeStyle>, ink: Ink) {
        let zoom = size / of;
        let own = turn.unwrap_or([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
        unsafe {
            self.draw.SetTransform(&Matrix3x2 { M11: own[0] * zoom, M12: own[1] * zoom, M21: own[2] * zoom, M22: own[3] * zoom, M31: own[4] * zoom + x, M32: own[5] * zoom + y });
            let brush = self.ink(ink);
            if fill { self.draw.FillGeometry(shape, brush, None); }
            if stroke > 0.0 { self.draw.DrawGeometry(shape, brush, stroke, pen); }
            self.draw.SetTransform(&Matrix3x2::identity());
        }
    }

    /// Fills a shape of 24 units with a picture that covers all of it.
    pub fn poured(&self, shape: &ID2D1PathGeometry, (x, y, size): (f32, f32, f32), turn: [f32; 6], picture: &ID2D1Bitmap1) {
        let zoom = size / 24.0;
        unsafe {
            let of = picture.GetSize();
            let fit = 24.0 / of.width.min(of.height);
            let Ok(brush) = self.draw.CreateBitmapBrush(picture, None, None) else { return };
            brush.SetTransform(&Matrix3x2 { M11: fit, M12: 0.0, M21: 0.0, M22: fit, M31: (24.0 - of.width * fit) / 2.0, M32: (24.0 - of.height * fit) / 2.0 });
            self.draw.SetTransform(&Matrix3x2 { M11: turn[0] * zoom, M12: turn[1] * zoom, M21: turn[2] * zoom, M22: turn[3] * zoom, M31: turn[4] * zoom + x, M32: turn[5] * zoom + y });
            self.draw.FillGeometry(shape, &brush, None);
            self.draw.SetTransform(&Matrix3x2::identity());
        }
    }

    /// The text, set to fit [width], with how wide and tall it came out.
    pub fn set(&self, text: &str, t: Type, width: f32) -> Result<(IDWriteTextLayout, (f32, f32))> {
        unsafe {
            let format = self.write.CreateTextFormat(&HSTRING::from(&*self.family), None, DWRITE_FONT_WEIGHT(t.weight), DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, t.size, w!("en-us"))?;
            if t.lines == 1 {
                format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
                let dots = self.write.CreateEllipsisTrimmingSign(&format)?;
                format.SetTrimming(&DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, ..Default::default() }, &dots)?;
            }
            format.SetTextAlignment([DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_TRAILING][t.align.min(2) as usize])?;
            let wide: Vec<u16> = if t.lines == 1 { text.replace(['\r', '\n'], " ") } else { text.into() }.encode_utf16().collect();
            let layout = self.write.CreateTextLayout(&wide, &format, width.max(1.0), 100_000.0)?;
            if t.space != 0.0 && let Ok(more) = layout.cast::<IDWriteTextLayout1>() {
                let _ = more.SetCharacterSpacing(0.0, t.space, 0.0, DWRITE_TEXT_RANGE { startPosition: 0, length: wide.len() as u32 });
            }
            if t.even && let Ok(ways) = self.write.CreateTypography() {
                ways.AddFontFeature(DWRITE_FONT_FEATURE { nameTag: DWRITE_FONT_FEATURE_TAG_TABULAR_FIGURES, parameter: 1 })?;
                layout.SetTypography(&ways, DWRITE_TEXT_RANGE { startPosition: 0, length: wide.len() as u32 })?;
            }
            let mut size = DWRITE_TEXT_METRICS::default();
            layout.GetMetrics(&mut size)?;
            // lines as tall as a browser makes them, with the letters where it puts them
            let (mut first, mut n) = ([DWRITE_LINE_METRICS::default(); 256], 0);
            if layout.GetLineMetrics(Some(&mut first), &mut n).is_ok() && n > 0 {
                let (line, rise, fall) = (t.size * t.rows, first[0].baseline.round(), (first[0].height - first[0].baseline).round());
                layout.SetLineSpacing(DWRITE_LINE_SPACING_METHOD_UNIFORM, line, ((line - rise - fall) / 2.0).floor() + rise)?;
                layout.GetMetrics(&mut size)?;
            }
            Ok((layout, (size.widthIncludingTrailingWhitespace, size.height)))
        }
    }
    pub fn put(&self, text: &IDWriteTextLayout, x: f32, y: f32, ink: Ink) { self.put_with(text, x, y, self.ink(ink)); }
    pub fn put_with(&self, text: &IDWriteTextLayout, x: f32, y: f32, brush: &ID2D1Brush) {
        unsafe { self.draw.DrawTextLayout(Vector2 { X: x, Y: y }, text, brush, D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT) };
    }
    /// Everything drawn from here on is this much larger around a point; 1 ends it.
    pub fn grow(&self, by: f32, (x, y): (f32, f32)) { unsafe { self.draw.SetTransform(&Matrix3x2 { M11: by, M12: 0.0, M21: 0.0, M22: by, M31: x * (1.0 - by), M32: y * (1.0 - by) }) } }
    /// How wide and tall each line of the text is, and how far along all of them, laid end to end, the letter [at] stands.
    pub fn unrolled(&self, text: &IDWriteTextLayout, at: f32) -> (Vec<(f32, f32)>, f32) {
        let (mut lines, mut widths, mut n) = (vec![DWRITE_LINE_METRICS::default(); 64], vec![DWRITE_CLUSTER_METRICS::default(); 1024], 0);
        unsafe {
            if text.GetLineMetrics(Some(&mut lines), &mut n).is_err() { lines.resize(n as usize, Default::default()); let _ = text.GetLineMetrics(Some(&mut lines), &mut n); }
            lines.truncate(n as usize);
            if text.GetClusterMetrics(Some(&mut widths), &mut n).is_err() { widths.resize(n as usize, Default::default()); let _ = text.GetClusterMetrics(Some(&mut widths), &mut n); }
            widths.truncate(n as usize);
        }
        let (mut all, mut edge, mut unit, mut next) = (vec![], 0.0, 0.0, 0);
        for line in &lines {
            let end = unit + line.length as f32;
            let mut wide = 0.0;
            while next < widths.len() && unit < end {
                let one = widths[next];
                let long = f32::from(one.length);
                // the space a line breaks at takes no room
                let room = if unit >= end - line.trailingWhitespaceLength as f32 { 0.0 } else { one.width };
                edge += room * ((at - unit) / long).clamp(0.0, 1.0);
                wide += room;
                unit += long;
                next += 1;
            }
            all.push((wide, line.height));
        }
        (all, edge)
    }
    /// Where a letter of the text starts: left, top, and how tall its line is. The place counts as Windows counts letters.
    pub fn letter(&self, text: &IDWriteTextLayout, at: u32) -> (f32, f32, f32) {
        // added up from the letters' own widths, which every Windows reports the same way
        let (mut lines, mut widths, mut n) = (vec![DWRITE_LINE_METRICS::default(); 64], vec![DWRITE_CLUSTER_METRICS::default(); 1024], 0);
        unsafe {
            if text.GetLineMetrics(Some(&mut lines), &mut n).is_err() { lines.resize(n as usize, Default::default()); let _ = text.GetLineMetrics(Some(&mut lines), &mut n); }
            lines.truncate(n as usize);
            if text.GetClusterMetrics(Some(&mut widths), &mut n).is_err() { widths.resize(n as usize, Default::default()); let _ = text.GetClusterMetrics(Some(&mut widths), &mut n); }
            widths.truncate(n as usize);
        }
        let (mut y, mut first) = (0.0, 0);
        for (n, line) in lines.iter().enumerate() {
            if at < first + line.length || n + 1 == lines.len() {
                let (mut x, mut unit) = (0.0, 0);
                for one in &widths { if unit >= at { break; } if unit >= first { x += one.width; } unit += u32::from(one.length); }
                return (x, y, line.height);
            }
            first += line.length;
            y += line.height;
        }
        (0.0, 0.0, 0.0)
    }
}
