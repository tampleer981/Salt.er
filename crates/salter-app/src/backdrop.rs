//! The window's composition: a thin acrylic backdrop below the drawn content.
//!
//! The acrylic is built like the one of WinUI: the blurred desktop behind the window, its brightness pulled towards
//! the tint and then tinted. The system's own acrylic material is far more opaque and its colour cannot be changed.

use crate::system;
use salter_ui::Color;
use std::cell::Cell;
use std::ffi::c_void;
use windows::Foundation::{IPropertyValue, PropertyValue};
use windows::Graphics::Effects::{
    IGraphicsEffect, IGraphicsEffect_Impl, IGraphicsEffectSource, IGraphicsEffectSource_Impl,
};
use windows::System::DispatcherQueueController;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::{
    CompositionBrush, CompositionCapabilities, CompositionEffectSourceParameter, Compositor, ContainerVisual,
    SpriteVisual,
};
use windows::Win32::Foundation::{E_BOUNDS, E_NOTIMPL, HWND};
use windows::Win32::Graphics::Direct2D::Common::{D2D1_BLEND_MODE, D2D1_BLEND_MODE_COLOR, D2D1_BLEND_MODE_LUMINOSITY};
use windows::Win32::Graphics::Direct2D::{CLSID_D2D1Blend, CLSID_D2D1Flood};
use windows::Win32::Graphics::Dxgi::IDXGISwapChain1;
use windows::Win32::System::WinRT::Composition::{ICompositorDesktopInterop, ICompositorInterop};
use windows::Win32::System::WinRT::Graphics::Direct2D::{
    GRAPHICS_EFFECT_PROPERTY_MAPPING, IGraphicsEffectD2D1Interop, IGraphicsEffectD2D1Interop_Impl,
};
use windows::Win32::System::WinRT::{DQTAT_COM_NONE, DQTYPE_THREAD_CURRENT, DispatcherQueueOptions};
use windows::core::{GUID, HRESULT, HSTRING, Interface, PCWSTR, Result, Type, h, implement, s, w};
use windows_numerics::Vector2;

/// The colours of the acrylic.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Acrylic {
    /// The tint.
    pub tint: Color,
    /// How strongly the desktop is tinted.
    pub tint_opacity: f32,
    /// How strongly the desktop's brightness follows the tint; what keeps text readable over any wallpaper.
    pub luminosity: f32,
}

impl Acrylic {
    /// A dark or light, clearly translucent glass.
    pub fn glass(dark: bool) -> Self {
        let color =
            |r: u8, g: u8, b: u8| Color { r: r as f32 / 255.0, g: g as f32 / 255.0, b: b as f32 / 255.0, a: 1.0 };
        if dark {
            Self { tint: color(0x10, 0x12, 0x16), tint_opacity: 0.20, luminosity: 0.58 }
        } else {
            Self { tint: color(0xF8, 0xF9, 0xFB), tint_opacity: 0.16, luminosity: 0.64 }
        }
    }
}

/// Creates visuals. Needs to exist before the window, which has no surface of its own when composition is used.
pub struct Composition {
    compositor: Compositor,
    /// Delivers the compositor's events on this thread.
    _queue: DispatcherQueueController,
}

impl Composition {
    /// Starts composition on this thread.
    pub fn new() -> Result<Self> {
        let options = DispatcherQueueOptions {
            dwSize: size_of::<DispatcherQueueOptions>() as u32,
            threadType: DQTYPE_THREAD_CURRENT,
            apartmentType: DQTAT_COM_NONE,
        };
        // Looked up rather than linked, so the app also starts where the library is missing.
        type Create = unsafe extern "system" fn(DispatcherQueueOptions, *mut *mut c_void) -> HRESULT;
        let create =
            system::function(w!("coremessaging.dll"), s!("CreateDispatcherQueueController")).ok_or(E_NOTIMPL)?;
        let queue = unsafe {
            let create: Create = std::mem::transmute(create);
            let mut queue = std::ptr::null_mut();
            create(options, &mut queue).ok()?;
            DispatcherQueueController::from_abi(queue)?
        };
        Ok(Self { compositor: Compositor::new()?, _queue: queue })
    }

    /// Whether the graphics card is quick enough for acrylic. Without one Windows blurs nothing at all and the
    /// backdrop would be black.
    pub fn is_fast(&self) -> bool {
        CompositionCapabilities::GetForCurrentView().and_then(|c| c.AreEffectsFast()).unwrap_or(true)
    }

    /// Shows a swap chain in a window, above an optional backdrop.
    pub fn attach(&self, window: HWND, swap_chain: &IDXGISwapChain1) -> Result<Stage> {
        let interop: ICompositorDesktopInterop = self.compositor.cast()?;
        let target = unsafe { interop.CreateDesktopWindowTarget(window, false)? };
        let root = self.compositor.CreateContainerVisual()?;
        root.SetRelativeSizeAdjustment(Vector2::one())?;
        let content = self.compositor.CreateSpriteVisual()?;
        content.SetRelativeSizeAdjustment(Vector2::one())?;
        let surfaces: ICompositorInterop = self.compositor.cast()?;
        let surface = unsafe { surfaces.CreateCompositionSurfaceForSwapChain(swap_chain)? };
        content.SetBrush(&self.compositor.CreateSurfaceBrushWithSurface(&surface)?)?;
        root.Children()?.InsertAtTop(&content)?;
        target.SetRoot(&root)?;
        Ok(Stage { compositor: self.compositor.clone(), _target: target, root, backdrop: None, shown: Cell::new(None) })
    }
}

/// The visuals of the window.
pub struct Stage {
    compositor: Compositor,
    _target: DesktopWindowTarget,
    root: ContainerVisual,
    backdrop: Option<SpriteVisual>,
    shown: Cell<Option<Acrylic>>,
}

impl Stage {
    /// Shows, changes or removes the acrylic.
    pub fn set_backdrop(&mut self, acrylic: Option<Acrylic>) -> Result<()> {
        if self.shown.get() == acrylic {
            return Ok(());
        }
        let children = self.root.Children()?;
        if let Some(old) = self.backdrop.take() {
            children.Remove(&old)?;
        }
        self.shown.set(None);
        if let Some(acrylic) = acrylic {
            let visual = self.compositor.CreateSpriteVisual()?;
            visual.SetRelativeSizeAdjustment(Vector2::one())?;
            visual.SetBrush(&self.brush(acrylic)?)?;
            children.InsertAtBottom(&visual)?;
            self.backdrop = Some(visual);
            self.shown.set(Some(acrylic));
        }
        Ok(())
    }

    fn brush(&self, acrylic: Acrylic) -> Result<CompositionBrush> {
        // The names of the two blend modes are swapped in Direct2D, as WinUI's acrylic also notes: "color" keeps the
        // colours of the desktop and takes the brightness of the tint, "luminosity" does the opposite.
        let desktop = CompositionEffectSourceParameter::Create(h!("desktop"))?.cast()?;
        let dimmed =
            Effect::blend(D2D1_BLEND_MODE_COLOR, desktop, Effect::flood(acrylic.tint.fade(acrylic.luminosity)));
        let tinted =
            Effect::blend(D2D1_BLEND_MODE_LUMINOSITY, dimmed, Effect::flood(acrylic.tint.fade(acrylic.tint_opacity)));
        let effect: IGraphicsEffect = tinted.cast()?;
        let brush = self.compositor.CreateEffectFactory(&effect)?.CreateBrush()?;
        brush.SetSourceParameter(h!("desktop"), &self.compositor.CreateHostBackdropBrush()?)?;
        brush.cast()
    }
}

/// A Direct2D effect described for the compositor.
#[implement(IGraphicsEffect, IGraphicsEffectSource, IGraphicsEffectD2D1Interop)]
struct Effect {
    id: GUID,
    property: Property,
    /// What the effect reads, background first.
    sources: Vec<IGraphicsEffectSource>,
}

/// The one property each of the effects used here has.
enum Property {
    Color([f32; 4]),
    Mode(D2D1_BLEND_MODE),
}

impl Effect {
    /// Fills everything with a colour.
    fn flood(c: Color) -> IGraphicsEffectSource {
        Self { id: CLSID_D2D1Flood, property: Property::Color([c.r, c.g, c.b, c.a]), sources: Vec::new() }.into()
    }

    fn blend(
        mode: D2D1_BLEND_MODE,
        below: IGraphicsEffectSource,
        above: IGraphicsEffectSource,
    ) -> IGraphicsEffectSource {
        Self { id: CLSID_D2D1Blend, property: Property::Mode(mode), sources: vec![below, above] }.into()
    }
}

impl IGraphicsEffectSource_Impl for Effect_Impl {}

impl IGraphicsEffect_Impl for Effect_Impl {
    fn Name(&self) -> Result<HSTRING> {
        Ok(HSTRING::new())
    }

    fn SetName(&self, _: &HSTRING) -> Result<()> {
        Ok(())
    }
}

impl IGraphicsEffectD2D1Interop_Impl for Effect_Impl {
    fn GetEffectId(&self) -> Result<GUID> {
        Ok(self.id)
    }

    fn GetNamedPropertyMapping(&self, _: &PCWSTR, _: *mut u32, _: *mut GRAPHICS_EFFECT_PROPERTY_MAPPING) -> Result<()> {
        // Nothing is animated by name.
        Err(E_NOTIMPL.into())
    }

    fn GetPropertyCount(&self) -> Result<u32> {
        Ok(1)
    }

    fn GetProperty(&self, index: u32) -> Result<IPropertyValue> {
        match (index, &self.property) {
            (0, Property::Color(color)) => PropertyValue::CreateSingleArray(color)?.cast(),
            (0, Property::Mode(mode)) => PropertyValue::CreateUInt32(mode.0 as u32)?.cast(),
            _ => Err(E_BOUNDS.into()),
        }
    }

    fn GetSource(&self, index: u32) -> Result<IGraphicsEffectSource> {
        self.sources.get(index as usize).cloned().ok_or_else(|| E_BOUNDS.into())
    }

    fn GetSourceCount(&self) -> Result<u32> {
        Ok(self.sources.len() as u32)
    }
}
