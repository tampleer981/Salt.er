//! Draws the flyout's commands with Direct2D into the window.

use crate::backdrop::{Acrylic, Composition, Stage};
use crate::text::Fonts;
use salter_ui::{Color, Command, ImageSource, Paint, Point, Rect};
use std::collections::HashMap;
use windows::Win32::Foundation::{HMODULE, HWND};
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE, D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION, D3D11CreateDevice, ID3D11Device,
};
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::core::{Interface, Result};
use windows_numerics::{Matrix3x2, Vector2};

/// A decoded image: premultiplied BGRA pixels, row by row.
pub struct Pixels {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// Four bytes per pixel.
    pub data: Vec<u8>,
}

/// The window's drawing surface.
pub struct Renderer {
    dxgi: IDXGIDevice3,
    context: ID2D1DeviceContext,
    swap_chain: IDXGISwapChain1,
    brush: ID2D1SolidColorBrush,
    stage: Option<Stage>,
    round: ID2D1StrokeStyle,
    images: HashMap<String, ID2D1Bitmap1>,
    size: (u32, u32),
    /// Physical pixels per logical pixel.
    scale: f32,
    software: bool,
}

fn device(kind: D3D_DRIVER_TYPE) -> Result<ID3D11Device> {
    let mut device = None;
    unsafe {
        D3D11CreateDevice(
            None,
            kind,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            None,
            D3D11_SDK_VERSION,
            Some(&mut device),
            None,
            None,
        )?;
    }
    device.ok_or_else(|| windows::Win32::Foundation::E_FAIL.into())
}

impl Renderer {
    /// Creates the surface. Without `composition` the window shows it directly and has no acrylic.
    pub fn new(window: HWND, composition: Option<&Composition>, size: (u32, u32)) -> Result<Self> {
        let d3d = device(D3D_DRIVER_TYPE_HARDWARE).or_else(|_| device(D3D_DRIVER_TYPE_WARP))?;
        let dxgi: IDXGIDevice3 = d3d.cast()?;
        unsafe {
            let adapter: IDXGIAdapter1 = dxgi.GetAdapter()?.cast()?;
            let about = adapter.GetDesc1()?;
            // The Basic Render Driver stands in for a missing graphics card without always saying that it is one.
            let software = about.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0
                || (about.VendorId, about.DeviceId) == (0x1414, 0x8C);
            let name = String::from_utf16_lossy(&about.Description);
            log::info!("Drawing with {} (software: {software}).", name.trim_end_matches('\0'));
            let _ = dxgi.cast::<IDXGIDevice1>()?.SetMaximumFrameLatency(1);
            let dxgi_factory: IDXGIFactory2 = adapter.GetParent()?;
            let factory: ID2D1Factory1 = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let context = factory.CreateDevice(&dxgi)?.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
            context.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            context.SetUnitMode(D2D1_UNIT_MODE_PIXELS);

            let description = DXGI_SWAP_CHAIN_DESC1 {
                Width: size.0,
                Height: size.1,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                BufferCount: 2,
                Scaling: DXGI_SCALING_STRETCH,
                SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
                AlphaMode: if composition.is_some() { DXGI_ALPHA_MODE_PREMULTIPLIED } else { DXGI_ALPHA_MODE_IGNORE },
                ..Default::default()
            };
            let (swap_chain, stage) = match composition {
                Some(composition) => {
                    let chain = dxgi_factory.CreateSwapChainForComposition(&d3d, &description, None)?;
                    let stage = composition.attach(window, &chain)?;
                    (chain, Some(stage))
                }
                None => (dxgi_factory.CreateSwapChainForHwnd(&d3d, window, &description, None, None)?, None),
            };
            let brush = context.CreateSolidColorBrush(&D2D1_COLOR_F::default(), None)?;
            let round = D2D1_STROKE_STYLE_PROPERTIES {
                startCap: D2D1_CAP_STYLE_ROUND,
                endCap: D2D1_CAP_STYLE_ROUND,
                ..Default::default()
            };
            let round = factory.cast::<ID2D1Factory>()?.CreateStrokeStyle(&round, None)?;
            Ok(Self {
                dxgi,
                context,
                swap_chain,
                brush,
                stage,
                round,
                images: HashMap::new(),
                size,
                scale: 1.0,
                software,
            })
        }
    }

    /// The size in physical pixels.
    pub fn size(&self) -> (u32, u32) {
        self.size
    }

    /// Lets go of the window, so another renderer can take it.
    pub fn detach(&mut self) {
        self.stage = None;
        self.images.clear();
    }

    /// Whether the graphics are computed by the processor, where acrylic would be too slow.
    pub fn is_software(&self) -> bool {
        self.software
    }

    /// Whether the window can have an acrylic backdrop at all.
    pub fn has_composition(&self) -> bool {
        self.stage.is_some()
    }

    /// Shows, changes or removes the acrylic.
    pub fn set_backdrop(&mut self, acrylic: Option<Acrylic>) -> Result<()> {
        self.stage.as_mut().map_or(Ok(()), |stage| stage.set_backdrop(acrylic))
    }

    /// Changes the size, in physical pixels, and the scale.
    pub fn resize(&mut self, size: (u32, u32), scale: f32) -> Result<()> {
        self.scale = scale;
        if self.size != size {
            unsafe {
                self.swap_chain.ResizeBuffers(0, size.0, size.1, DXGI_FORMAT_UNKNOWN, DXGI_SWAP_CHAIN_FLAG(0))?;
            }
            self.size = size;
        }
        Ok(())
    }

    /// Adds a decoded image.
    pub fn add_image(&mut self, url: String, pixels: &Pixels) -> Result<()> {
        let properties =
            D2D1_BITMAP_PROPERTIES1 { pixelFormat: PREMULTIPLIED, dpiX: 96.0, dpiY: 96.0, ..Default::default() };
        let size = D2D_SIZE_U { width: pixels.width, height: pixels.height };
        let data = Some(pixels.data.as_ptr().cast());
        let bitmap = unsafe { self.context.CreateBitmap(size, data, pixels.width * 4, &properties)? };
        self.images.insert(url, bitmap);
        Ok(())
    }

    /// Releases the images for which `keep` returns false.
    pub fn retain_images(&mut self, keep: impl Fn(&str) -> bool) {
        self.images.retain(|url, _| keep(url));
    }

    /// Gives back memory the driver keeps for later frames.
    pub fn trim(&self) {
        unsafe { self.dxgi.Trim() };
    }

    /// Draws a frame and shows it with the next refresh of the screen.
    pub fn draw(&mut self, commands: &[Command], fonts: &Fonts) -> Result<()> {
        unsafe {
            let target = {
                let surface: IDXGISurface = self.swap_chain.GetBuffer(0)?;
                let properties = D2D1_BITMAP_PROPERTIES1 {
                    pixelFormat: if self.stage.is_some() { PREMULTIPLIED } else { OPAQUE },
                    dpiX: 96.0,
                    dpiY: 96.0,
                    bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
                    ..Default::default()
                };
                self.context.CreateBitmapFromDxgiSurface(&surface, Some(&properties))?
            };
            // Flip-model buffers alternate, so every frame gets the next one.
            self.context.SetTarget(&target);
            self.context.BeginDraw();
            self.context.Clear(None);
            let result = commands.iter().try_for_each(|command| self.run(command, fonts));
            self.context.EndDraw(None, None)?;
            result?;
            self.context.SetTarget(None);
            self.swap_chain.Present(1, DXGI_PRESENT(0)).ok()
        }
    }

    /// Rounds a rectangle to physical pixels, so edges stay sharp at every scale.
    fn snap(&self, r: Rect) -> D2D_RECT_F {
        let round = |v: f32| (v * self.scale).round();
        D2D_RECT_F { left: round(r.x), top: round(r.y), right: round(r.right()), bottom: round(r.bottom()) }
    }

    fn paint(&self, paint: &Paint) -> Result<ID2D1Brush> {
        match paint {
            Paint::Solid(c) => {
                unsafe { self.brush.SetColor(&color(*c)) };
                self.brush.cast()
            }
            Paint::Vertical { top, bottom, stops } => {
                let stops: Vec<D2D1_GRADIENT_STOP> =
                    stops.iter().map(|(at, c)| D2D1_GRADIENT_STOP { position: *at, color: color(*c) }).collect();
                let line = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                    startPoint: Vector2 { X: 0.0, Y: top * self.scale },
                    endPoint: Vector2 { X: 0.0, Y: bottom * self.scale },
                };
                unsafe {
                    let target: &ID2D1RenderTarget = &self.context;
                    let stops = target.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)?;
                    target.CreateLinearGradientBrush(&line, None, &stops)?.cast()
                }
            }
        }
    }

    fn run(&self, command: &Command, fonts: &Fonts) -> Result<()> {
        let (context, scale) = (&self.context, self.scale);
        unsafe {
            match command {
                Command::Fill { rect, radius, paint } => {
                    let (rect, brush) = (self.snap(*rect), self.paint(paint)?);
                    if *radius > 0.0 {
                        context.FillRoundedRectangle(&rounded(rect, radius * scale), &brush);
                    } else {
                        context.FillRectangle(&rect, &brush);
                    }
                }
                Command::Stroke { rect, radius, width, color: c } => {
                    let width = (width * scale).round().max(1.0);
                    let r = self.snap(*rect);
                    // Lines are centred on their path; half a width further in they cover whole pixels.
                    let half = width / 2.0;
                    let path = D2D_RECT_F {
                        left: r.left + half,
                        top: r.top + half,
                        right: r.right - half,
                        bottom: r.bottom - half,
                    };
                    let radius = if *radius > 0.0 { (radius * scale - half).max(0.0) } else { 0.0 };
                    self.brush.SetColor(&color(*c));
                    context.DrawRoundedRectangle(&rounded(path, radius), &self.brush, width, None);
                }
                Command::Image { url, rect, radius, opacity } => {
                    let Some(bitmap) = self.images.get(url) else { return Ok(()) };
                    let r = self.snap(*rect);
                    let size = bitmap.GetPixelSize();
                    // The image is decoded to the exact size; anything else is only seen while the scale changes.
                    let zoom = ((r.right - r.left) / size.width as f32).max((r.bottom - r.top) / size.height as f32);
                    let transform = Matrix3x2 { M11: zoom, M12: 0.0, M21: 0.0, M22: zoom, M31: r.left, M32: r.top };
                    let properties = D2D1_BRUSH_PROPERTIES { opacity: *opacity, transform };
                    let brush = context.CreateBitmapBrush(bitmap, None, Some(&properties))?;
                    context.FillRoundedRectangle(&rounded(r, radius * scale), &brush);
                }
                Command::Text { text, style, rect, color: c, align, wrap } => {
                    let r = self.snap(*rect);
                    // A pixel more than measured, so rounding never cuts the last letter off.
                    let (width, height) = (r.right - r.left + 1.0, r.bottom - r.top);
                    let layout = fonts.layout(text, *style, width, height, *align, *wrap)?;
                    self.brush.SetColor(&color(*c));
                    let origin = Vector2 { X: r.left, Y: r.top };
                    context.DrawTextLayout(origin, &layout, &self.brush, D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT);
                }
                Command::Arc { center, radius, width, start, sweep, color: c } => {
                    self.arc(*center, *radius, *width, *start, *sweep, *c)?;
                }
                Command::PushClip(rect) => context.PushAxisAlignedClip(&self.snap(*rect), D2D1_ANTIALIAS_MODE_ALIASED),
                Command::PopClip => context.PopAxisAlignedClip(),
            }
        }
        Ok(())
    }

    fn arc(&self, center: Point, radius: f32, width: f32, start: f32, sweep: f32, c: Color) -> Result<()> {
        let at = |turn: f32| {
            let (sin, cos) = (turn * std::f32::consts::TAU).sin_cos();
            Vector2 { X: (center.x + radius * sin) * self.scale, Y: (center.y - radius * cos) * self.scale }
        };
        unsafe {
            let path = self.context.GetFactory()?.CreatePathGeometry()?;
            let sink = path.Open()?;
            sink.BeginFigure(at(start), D2D1_FIGURE_BEGIN_HOLLOW);
            sink.AddArc(&D2D1_ARC_SEGMENT {
                point: at(start + sweep),
                size: D2D_SIZE_F { width: radius * self.scale, height: radius * self.scale },
                rotationAngle: 0.0,
                sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                arcSize: if sweep > 0.5 { D2D1_ARC_SIZE_LARGE } else { D2D1_ARC_SIZE_SMALL },
            });
            sink.EndFigure(D2D1_FIGURE_END_OPEN);
            sink.Close()?;
            self.brush.SetColor(&color(c));
            self.context.DrawGeometry(&path, &self.brush, width * self.scale, &self.round);
        }
        Ok(())
    }
}

impl ImageSource for Renderer {
    fn is_loaded(&self, url: &str) -> bool {
        self.images.contains_key(url)
    }
}

const PREMULTIPLIED: D2D1_PIXEL_FORMAT =
    D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED };
const OPAQUE: D2D1_PIXEL_FORMAT =
    D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_IGNORE };

fn color(c: Color) -> D2D1_COLOR_F {
    D2D1_COLOR_F { r: c.r, g: c.g, b: c.b, a: c.a }
}

fn rounded(rect: D2D_RECT_F, radius: f32) -> D2D1_ROUNDED_RECT {
    D2D1_ROUNDED_RECT { rect, radiusX: radius, radiusY: radius }
}
