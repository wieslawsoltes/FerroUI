//! XAML-free `Windows.UI.Composition` `SwapChainPanel` surface for UWP / Xbox Series X.
//!
//! Direct3D 12 backends (`ferroui-progpu-rust` via `wgpu 31` and `ferroui-progpu` via
//! `wgpu-native`) expect a Windows surface handle of descriptor `"SwapChainPanel"` pointing to a
//! COM object implementing `ISwapChainPanelNative` (`{63aad0b8-7c24-40ff-85a8-640d944cc325}`), onto
//! which they call `SetSwapChain(IDXGISwapChain1*)` after creating a composition swap chain via
//! `IDXGIFactory2::CreateSwapChainForComposition`.
//!
//! Rather than pulling in the XAML framework (`Windows.UI.Xaml.Controls.SwapChainPanel`), this
//! module implements `ISwapChainPanelNative` directly over `Windows.UI.Composition`:
//! 1. Activates `Windows.UI.Composition.Compositor` via `RoActivateInstance`.
//! 2. Calls `Compositor.CreateTargetForCurrentView()` and mounts a full-window `SpriteVisual`.
//! 3. In `ISwapChainPanelNative::SetSwapChain`, wraps the DXGI swap chain via
//!    `ICompositorInterop::CreateCompositionSurfaceForSwapChain` -> `CompositionSurfaceBrush`
//!    (`CompositionStretch::Fill`) -> `SpriteVisual.Brush`.
//! 4. On teardown, closes `target`, `sprite`, and `compositor` via `IClosable::Close` in order
//!    and **never** calls `CompositionTarget.SetRoot(None)` (avoiding the Xbox Series X
//!    `dcomp.dll` null-pointer dereference crash).

/// Platform handle descriptor recognized by `ferroui-progpu-rust` and `ferroui-progpu`.
pub const SWAP_CHAIN_PANEL_DESCRIPTOR: &str = "SwapChainPanel";

#[cfg(windows)]
pub(crate) use imp::CompositionSwapChainPanelHost;

#[cfg(windows)]
mod imp {
    use super::SWAP_CHAIN_PANEL_DESCRIPTOR;
    use crate::core_window_surface::WindowMetrics;
    use crate::interop::win_rt::activate_instance;
    use crate::interop::{IClosable, ISwapChainPanelNative, ISwapChainPanelNativeImpl};
    use crate::uwp_log;
    use ferroui_base::PixelSize;
    use ferroui_microcom::{make_com, ComPtr, HResult, IUnknown, Interface};
    use ferroui_rendering_contracts::platform::surfaces::IPlatformRenderSurface;
    use ferroui_rendering_contracts::platform::{INativePlatformHandleSurface, IPlatformHandle};
    use ferroui_win32::win_rt::numerics::Vector2;
    use ferroui_win32::win_rt::{
        CompositionStretch, ICompositionBrush, ICompositionSurface, ICompositionSurfaceBrush,
        ICompositionTarget, ICompositor, ICompositorInterop, ISpriteVisual, IVisual,
    };
    use std::any::{Any, TypeId};
    use std::cell::RefCell;
    use std::rc::Rc;
    use std::sync::atomic::{AtomicIsize, Ordering};
    use std::sync::Arc;

    struct CompositionScene {
        compositor: ComPtr<ICompositor>,
        target: ComPtr<ICompositionTarget>,
        sprite: ComPtr<ISpriteVisual>,
        active_brush: Option<ComPtr<ICompositionSurfaceBrush>>,
        active_surface: Option<ComPtr<ICompositionSurface>>,
    }

    impl CompositionScene {
        fn new(width: f32, height: f32) -> Result<Self, HResult> {
            let compositor: ComPtr<ICompositor> =
                activate_instance("Windows.UI.Composition.Compositor")?;
            let raw_target = compositor.create_target_for_current_view()?;
            // SAFETY: `CreateTargetForCurrentView` returns an owning `CompositionTarget*`.
            let target_unknown =
                unsafe { ComPtr::<IUnknown>::from_raw(raw_target.cast()) }.ok_or(HResult::POINTER)?;
            let target = target_unknown.cast::<ICompositionTarget>()?;
            let sprite = compositor.create_sprite_visual()?.ok_or(HResult::POINTER)?;
            let visual = sprite.cast::<IVisual>()?;
            visual.set_size(Vector2 {
                x: width.max(1.0),
                y: height.max(1.0),
            })?;
            target.set_root(Some(&visual))?;
            Ok(Self {
                compositor,
                target,
                sprite,
                active_brush: None,
                active_surface: None,
            })
        }

        fn close_active(&mut self) {
            if let Some(brush) = self.active_brush.take() {
                if let Ok(closable) = brush.cast::<IClosable>() {
                    let _ = closable.close();
                }
            }
            if let Some(surface) = self.active_surface.take() {
                if let Ok(closable) = surface.cast::<IClosable>() {
                    let _ = closable.close();
                }
            }
        }

        fn resize(&self, width: f32, height: f32) {
            if let Ok(visual) = self.sprite.cast::<IVisual>() {
                let _ = visual.set_size(Vector2 {
                    x: width.max(1.0),
                    y: height.max(1.0),
                });
            }
        }

        fn set_swap_chain(&mut self, swap_chain: Option<&IUnknown>) -> Result<(), HResult> {
            let Some(chain) = swap_chain else {
                let res = self.sprite.set_set_brush(None);
                self.close_active();
                return res;
            };
            let interop = self.compositor.cast::<ICompositorInterop>()?;
            let surface = interop
                .create_composition_surface_for_swap_chain(Some(chain))?
                .ok_or(HResult::POINTER)?;
            let brush = self
                .compositor
                .create_surface_brush_with_surface(Some(&surface))?
                .ok_or(HResult::POINTER)?;
            brush.set_stretch(CompositionStretch::Fill)?;
            let composition_brush = brush.cast::<ICompositionBrush>()?;
            self.sprite.set_set_brush(Some(&composition_brush))?;
            // Close the previously bound brush and swapchain surface after the new brush is live
            // so DXGI backbuffer references are released immediately on resize/reconfigure.
            self.close_active();
            self.active_brush = Some(brush);
            self.active_surface = Some(surface);
            Ok(())
        }
    }

    impl Drop for CompositionScene {
        fn drop(&mut self) {
            // Close active surface brush & surface first so DXGI references drop cleanly, then
            // close target (the view allows at most one target at a time), sprite, and compositor.
            // Never call `target.set_root(None)`: Xbox Series X `dcomp.dll` faults on a
            // null-pointer dereference when clearing a CompositionTarget root.
            self.close_active();
            for closable in [
                self.target.cast::<IClosable>(),
                self.sprite.cast::<IClosable>(),
                self.compositor.cast::<IClosable>(),
            ]
            .into_iter()
            .flatten()
            {
                let _ = closable.close();
            }
        }
    }

    struct CompositionPanelNative {
        scene: Rc<RefCell<Option<CompositionScene>>>,
    }

    impl ISwapChainPanelNativeImpl for CompositionPanelNative {
        fn set_swap_chain(&self, swap_chain: Option<&IUnknown>) -> Result<(), HResult> {
            let mut guard = self.scene.borrow_mut();
            let Some(scene) = guard.as_mut() else {
                return Err(HResult::FAIL);
            };
            if let Err(err) = scene.set_swap_chain(swap_chain) {
                uwp_log::error(&format!(
                    "ISwapChainPanelNative::SetSwapChain failed: {err}"
                ));
                return Err(err);
            }
            Ok(())
        }
    }

    /// Thread-safe handle wrapper handed to `SwapChainTopLevelImpl` and queried by ProGPU backends.
    pub(crate) struct CompositionSwapChainPanelSurface {
        panel_raw: Arc<AtomicIsize>,
        metrics: Arc<WindowMetrics>,
    }

    impl CompositionSwapChainPanelSurface {
        fn new(panel_raw: isize, metrics: Arc<WindowMetrics>) -> Arc<Self> {
            Arc::new(Self {
                panel_raw: Arc::new(AtomicIsize::new(panel_raw)),
                metrics,
            })
        }

        fn invalidate(&self) {
            self.panel_raw.store(0, Ordering::Release);
        }
    }

    struct NativePanelHandle {
        surface: Arc<CompositionSwapChainPanelSurface>,
    }

    impl IPlatformHandle for NativePanelHandle {
        fn handle(&self) -> isize {
            self.surface.panel_raw.load(Ordering::Acquire)
        }

        fn handle_descriptor(&self) -> Option<&str> {
            Some(SWAP_CHAIN_PANEL_DESCRIPTOR)
        }

        fn as_any(&self) -> &(dyn Any + 'static) {
            self
        }
    }

    impl IPlatformRenderSurface for NativePanelHandle {
        fn try_get_surface_kind(&self, kind: TypeId) -> Option<Rc<dyn Any>> {
            self.surface.try_get_surface_kind(kind)
        }

        fn is_ready(&self) -> bool {
            self.handle() != 0
        }

        fn as_any(&self) -> &dyn Any {
            self
        }
    }

    impl INativePlatformHandleSurface for NativePanelHandle {
        fn size(&self) -> PixelSize {
            let (w, h) = self.surface.metrics.pixel_size();
            PixelSize::new(w, h)
        }

        fn scaling(&self) -> f64 {
            self.surface.metrics.scale()
        }
    }

    impl IPlatformHandle for CompositionSwapChainPanelSurface {
        fn handle(&self) -> isize {
            self.panel_raw.load(Ordering::Acquire)
        }

        fn handle_descriptor(&self) -> Option<&str> {
            Some(SWAP_CHAIN_PANEL_DESCRIPTOR)
        }

        fn as_any(&self) -> &(dyn Any + 'static) {
            self
        }
    }

    impl IPlatformRenderSurface for CompositionSwapChainPanelSurface {
        fn try_get_surface_kind(&self, kind: TypeId) -> Option<Rc<dyn Any>> {
            if kind != TypeId::of::<dyn INativePlatformHandleSurface>() {
                return None;
            }
            let handle: Rc<dyn INativePlatformHandleSurface> = Rc::new(NativePanelHandle {
                surface: Arc::new(Self {
                    panel_raw: self.panel_raw.clone(),
                    metrics: self.metrics.clone(),
                }),
            });
            Some(Rc::new(handle) as Rc<dyn Any>)
        }

        fn is_ready(&self) -> bool {
            self.panel_raw.load(Ordering::Acquire) != 0
        }

        fn as_any(&self) -> &dyn Any {
            self
        }
    }

    /// UI-thread owner of the `Windows.UI.Composition` visual tree and its `ISwapChainPanelNative`
    /// COM receiver. Must be disposed only after the renderer's swap chain has been dropped.
    pub(crate) struct CompositionSwapChainPanelHost {
        scene: Rc<RefCell<Option<CompositionScene>>>,
        _panel: ComPtr<ISwapChainPanelNative>,
        surface: Arc<CompositionSwapChainPanelSurface>,
    }

    impl CompositionSwapChainPanelHost {
        pub(crate) fn create(metrics: Arc<WindowMetrics>) -> Result<Self, HResult> {
            let (width, height) = metrics.size();
            let scene = CompositionScene::new(width as f32, height as f32)?;
            let scene = Rc::new(RefCell::new(Some(scene)));
            let panel: ComPtr<ISwapChainPanelNative> = make_com(CompositionPanelNative {
                scene: scene.clone(),
            });
            let panel_raw = panel.as_raw() as isize;
            let surface = CompositionSwapChainPanelSurface::new(panel_raw, metrics);
            uwp_log::info("created XAML-free Windows.UI.Composition SwapChainPanel surface");
            Ok(Self {
                scene,
                _panel: panel,
                surface,
            })
        }

        pub(crate) fn surface(&self) -> Arc<dyn IPlatformRenderSurface> {
            self.surface.clone()
        }

        pub(crate) fn resize(&self, width: f32, height: f32) {
            if let Some(scene) = self.scene.borrow().as_ref() {
                scene.resize(width, height);
            }
        }

        pub(crate) fn dispose(&self) {
            self.surface.invalidate();
            let _ = self.scene.borrow_mut().take();
        }
    }

    impl Drop for CompositionSwapChainPanelHost {
        fn drop(&mut self) {
            self.dispose();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::SWAP_CHAIN_PANEL_DESCRIPTOR;
    use crate::interop::{IClosable, ISwapChainPanelNative};
    use ferroui_microcom::{Guid, Interface};

    #[test]
    fn composition_panel_descriptor_and_iids_match_windows_sdk() {
        assert_eq!(SWAP_CHAIN_PANEL_DESCRIPTOR, "SwapChainPanel");
        assert_eq!(
            IClosable::IID,
            Guid::parse("30D5A829-7FA4-4026-83BB-D75BAE4EA99E").unwrap()
        );
        assert_eq!(
            ISwapChainPanelNative::IID,
            Guid::parse("63aad0b8-7c24-40ff-85a8-640d944cc325").unwrap()
        );
    }
}
