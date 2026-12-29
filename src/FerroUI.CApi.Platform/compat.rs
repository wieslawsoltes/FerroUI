//! Backward-compatible C ABI shims for platform items that moved into
//! `ferroui-platform-integration`, `ferroui-controls-opengl`, or decoupled Layer 1
//! contracts when standalone Layer 2-3 crates were extracted (#1775).
//!
//! Declared in `include/ferroui_platform_compat.h` and registered in
//! `bindings/model/hand-written.json`. Every platform sub-module sits behind the
//! exact opt-in feature and target gate of its area so unselected areas pay +0 B.

#[cfg(all(feature = "android", target_os = "android"))]
pub mod android {
    use ::ferroui_base::LocatorExtensions;
    use ferroui_capi::shim::{self, FerroHandle, FerroStatus};
    use std::rc::Rc;

    /// Calls `ferroui_android::platform::AndroidKeyboardDevice::instance`. Any thread.
    #[no_mangle]
    pub unsafe extern "C" fn ferro_android_keyboard_device_instance(out: *mut FerroHandle) -> FerroStatus {
        shim::run(|| {
            let out = unsafe { shim::out(out) }?;
            let result = ::ferroui_base::FerroLocator::current()
                .get_service::<dyn ::ferroui_base::input::IKeyboardDevice>();
            out.set(::ferroui_capi_base::opaque::optional_insert_rc_dyn::<
                dyn ::ferroui_base::input::IKeyboardDevice,
            >(result));
            Ok(())
        })
    }

    /// Calls `ferroui_android::platform::AndroidKeyboardDevice::new`. Any thread.
    #[no_mangle]
    pub unsafe extern "C" fn ferro_android_keyboard_device_new(out: *mut FerroHandle) -> FerroStatus {
        shim::run(|| {
            let out = unsafe { shim::out(out) }?;
            let result: Rc<dyn ::ferroui_base::input::IKeyboardDevice> =
                ::ferroui_base::input::KeyboardDevice::new();
            out.set(::ferroui_capi_base::opaque::insert_rc_dyn::<
                dyn ::ferroui_base::input::IKeyboardDevice,
            >(result));
            Ok(())
        })
    }

    /// Calls `ferroui_platform_integration::android::ApplicationLifetime::new`. Any thread.
    #[no_mangle]
    pub unsafe extern "C" fn ferro_application_lifetime_new(out: *mut FerroHandle) -> FerroStatus {
        shim::run(|| {
            let out = unsafe { shim::out(out) }?;
            let result = ::ferroui_platform_integration::android::ApplicationLifetime::new();
            out.set(::ferroui_capi_base::opaque::insert_rc::<
                ::ferroui_platform_integration::android::ApplicationLifetime,
            >(result));
            Ok(())
        })
    }
}

#[cfg(all(feature = "browser", target_arch = "wasm32"))]
pub mod browser {
    use ::ferroui_base::LocatorExtensions;
    use ferroui_capi::shim::{self, FerroHandle, FerroStatus};
    use ferroui_platform_integration::browser::{
        BrowserAccessibilityExt, BrowserAppBuilder, BrowserElementBridgeExt, BrowserRendererExt,
        BrowserSingleViewLifetime, FerroView,
    };
    use std::ffi::c_char;
    use std::rc::Rc;

    fn with_browser_app_builder<R>(
        this: FerroHandle,
        body: impl for<'a> FnOnce(&'a (dyn BrowserAppBuilder + 'static)) -> shim::Outcome<R>,
    ) -> shim::Outcome<R> {
        let mut body = Some(body);
        if let Ok(outcome) = ::ferroui_capi_base::opaque::with::<::ferroui_controls::AppBuilder, _>(
            this,
            |builder| Ok(body.take().unwrap()(builder)),
        ) {
            return outcome;
        }
        ::ferroui_capi_base::opaque::with_dyn::<dyn BrowserAppBuilder, _>(
            this,
            body.take().unwrap(),
        )
    }

    /// Calls `BrowserAccessibility::of`. Any thread.
    #[no_mangle]
    pub unsafe extern "C" fn ferro_browser_accessibility_of(
        top_level: FerroHandle,
        out: *mut FerroHandle,
    ) -> FerroStatus {
        shim::run(|| {
            let out = unsafe { shim::out(out) }?;
            let top_level = shim::object::<::ferroui_controls::TopLevel>(top_level)?;
            let result = <::ferroui_browser::BrowserAccessibility as BrowserAccessibilityExt>::of(&top_level);
            out.set(::ferroui_capi_base::opaque::optional_insert_rc::<
                ::ferroui_browser::BrowserAccessibility,
            >(result));
            Ok(())
        })
    }

    /// Calls `BrowserAppBuilder::setup_browser_app`. UI thread only.
    #[no_mangle]
    pub extern "C" fn ferro_browser_app_builder_setup_browser_app(
        this: FerroHandle,
        options: FerroHandle,
    ) -> FerroStatus {
        shim::run(|| {
            shim::ui()?;
            let options = ::ferroui_capi_base::opaque::optional_clone_value::<
                ::ferroui_browser::BrowserPlatformOptions,
            >(options)?;
            with_browser_app_builder(this, |receiver| {
                BrowserAppBuilder::setup_browser_app(receiver, options);
                Ok(())
            })?;
            Ok(())
        })
    }

    /// Calls `BrowserAppBuilder::start_browser_app`. UI thread only.
    #[no_mangle]
    pub unsafe extern "C" fn ferro_browser_app_builder_start_browser_app(
        this: FerroHandle,
        main_div_id: *const c_char,
        main_div_id_length: i64,
        options: FerroHandle,
    ) -> FerroStatus {
        shim::run(|| {
            shim::ui()?;
            let main_div_id = unsafe { shim::text(main_div_id, main_div_id_length) }?;
            let options = ::ferroui_capi_base::opaque::optional_clone_value::<
                ::ferroui_browser::BrowserPlatformOptions,
            >(options)?;
            with_browser_app_builder(this, |receiver| {
                BrowserAppBuilder::start_browser_app(receiver, main_div_id, options);
                Ok(())
            })?;
            Ok(())
        })
    }

    /// Calls `BrowserAppBuilder::use_browser`. UI thread only.
    #[no_mangle]
    pub unsafe extern "C" fn ferro_browser_app_builder_use_browser(
        this: FerroHandle,
        out: *mut FerroHandle,
    ) -> FerroStatus {
        shim::run(|| {
            let out = unsafe { shim::out(out) }?;
            shim::ui()?;
            with_browser_app_builder(this, |receiver| {
                let result = BrowserAppBuilder::use_browser(receiver);
                out.set(::ferroui_capi_base::opaque::insert::<::ferroui_controls::AppBuilder>(
                    result,
                ));
                Ok(())
            })?;
            Ok(())
        })
    }

    /// Calls `BrowserAppBuilder::use_platform_app_notifications`. UI thread only.
    #[no_mangle]
    pub unsafe extern "C" fn ferro_browser_app_builder_use_platform_app_notifications(
        this: FerroHandle,
        out: *mut FerroHandle,
    ) -> FerroStatus {
        shim::run(|| {
            let out = unsafe { shim::out(out) }?;
            shim::ui()?;
            with_browser_app_builder(this, |receiver| {
                let result = BrowserAppBuilder::use_platform_app_notifications(receiver);
                out.set(::ferroui_capi_base::opaque::insert::<::ferroui_controls::AppBuilder>(
                    result,
                ));
                Ok(())
            })?;
            Ok(())
        })
    }

    /// Calls `BrowserAppBuilder::use_platform_badge_notifications`. UI thread only.
    #[no_mangle]
    pub unsafe extern "C" fn ferro_browser_app_builder_use_platform_badge_notifications(
        this: FerroHandle,
        out: *mut FerroHandle,
    ) -> FerroStatus {
        shim::run(|| {
            let out = unsafe { shim::out(out) }?;
            shim::ui()?;
            with_browser_app_builder(this, |receiver| {
                let result = BrowserAppBuilder::use_platform_badge_notifications(receiver);
                out.set(::ferroui_capi_base::opaque::insert::<::ferroui_controls::AppBuilder>(
                    result,
                ));
                Ok(())
            })?;
            Ok(())
        })
    }

    /// Calls `BrowserAppBuilder::with_accessibility_settings`. UI thread only.
    #[no_mangle]
    pub unsafe extern "C" fn ferro_browser_app_builder_with_accessibility_settings(
        this: FerroHandle,
        out: *mut FerroHandle,
    ) -> FerroStatus {
        shim::run(|| {
            let out = unsafe { shim::out(out) }?;
            shim::ui()?;
            with_browser_app_builder(this, |receiver| {
                let result = BrowserAppBuilder::with_accessibility_settings(receiver);
                out.set(::ferroui_capi_base::opaque::insert::<::ferroui_controls::AppBuilder>(
                    result,
                ));
                Ok(())
            })?;
            Ok(())
        })
    }

    /// Calls `BrowserAppBuilder::with_text_scaling`. UI thread only.
    #[no_mangle]
    pub unsafe extern "C" fn ferro_browser_app_builder_with_text_scaling(
        this: FerroHandle,
        out: *mut FerroHandle,
    ) -> FerroStatus {
        shim::run(|| {
            let out = unsafe { shim::out(out) }?;
            shim::ui()?;
            with_browser_app_builder(this, |receiver| {
                let result = BrowserAppBuilder::with_text_scaling(receiver);
                out.set(::ferroui_capi_base::opaque::insert::<::ferroui_controls::AppBuilder>(
                    result,
                ));
                Ok(())
            })?;
            Ok(())
        })
    }

    /// Calls `BrowserElementBridge::acquire`. Any thread.
    #[no_mangle]
    pub unsafe extern "C" fn ferro_browser_element_bridge_acquire(
        this: FerroHandle,
        control: FerroHandle,
        options: FerroHandle,
        out: *mut FerroHandle,
    ) -> FerroStatus {
        shim::run(|| {
            let out = unsafe { shim::out(out) }?;
            let control = shim::object::<::ferroui_controls::Control>(control)?;
            ::ferroui_capi_base::opaque::with::<::ferroui_browser::BrowserElementBridge, _>(
                this,
                |receiver| {
                    ::ferroui_capi_base::opaque::with::<::ferroui_browser::BrowserElementOptions, _>(
                        options,
                        |options| {
                            let result =
                                <::ferroui_browser::BrowserElementBridge as BrowserElementBridgeExt>::acquire(
                                    receiver, &control, options,
                                );
                            out.set(::ferroui_capi_base::opaque::optional_insert::<
                                ::ferroui_browser::BrowserElement,
                            >(result));
                            Ok(())
                        },
                    )?;
                    Ok(())
                },
            )?;
            Ok(())
        })
    }

    /// Calls `BrowserElementBridge::for_visual`. Any thread.
    #[no_mangle]
    pub unsafe extern "C" fn ferro_browser_element_bridge_for_visual(
        visual: FerroHandle,
        out: *mut FerroHandle,
    ) -> FerroStatus {
        shim::run(|| {
            let out = unsafe { shim::out(out) }?;
            let visual = shim::object::<::ferroui_base::Visual>(visual)?;
            let result =
                <::ferroui_browser::BrowserElementBridge as BrowserElementBridgeExt>::for_visual(&visual);
            out.set(::ferroui_capi_base::opaque::optional_insert_rc::<
                ::ferroui_browser::BrowserElementBridge,
            >(result));
            Ok(())
        })
    }

    /// Calls `pre_setup_browser`. UI thread only.
    #[no_mangle]
    pub unsafe extern "C" fn ferro_browser_pre_setup_browser(
        builder: FerroHandle,
        options: FerroHandle,
        out: *mut FerroHandle,
    ) -> FerroStatus {
        shim::run(|| {
            let out = unsafe { shim::out(out) }?;
            shim::ui()?;
            let options = ::ferroui_capi_base::opaque::optional_clone_value::<
                ::ferroui_browser::BrowserPlatformOptions,
            >(options)?;
            ::ferroui_capi_base::opaque::with::<::ferroui_controls::AppBuilder, _>(builder, |builder| {
                let result = ::ferroui_platform_integration::browser::pre_setup_browser(builder, options);
                out.set(::ferroui_capi_base::opaque::insert::<::ferroui_controls::AppBuilder>(
                    result,
                ));
                Ok(())
            })?;
            Ok(())
        })
    }

    /// Calls `BrowserRenderer::is_available`. Any thread.
    #[no_mangle]
    pub unsafe extern "C" fn ferro_browser_renderer_is_available(this: i32, out: *mut bool) -> FerroStatus {
        shim::run(|| {
            let out = unsafe { shim::out(out) }?;
            let receiver = crate::browser::enums::browser_renderer_from(this)?;
            let result = <::ferroui_browser::BrowserRenderer as BrowserRendererExt>::is_available(receiver);
            out.set(result);
            Ok(())
        })
    }

    /// Calls `BrowserRuntimePlatformServices::use_browser_runtime_platform_subsystem`. Any thread.
    #[no_mangle]
    pub unsafe extern "C" fn ferro_browser_runtime_platform_services_use_browser_runtime_platform_subsystem(
        builder: FerroHandle,
        out: *mut FerroHandle,
    ) -> FerroStatus {
        shim::run(|| {
            let out = unsafe { shim::out(out) }?;
            ::ferroui_capi_base::opaque::with::<::ferroui_controls::AppBuilder, _>(builder, |builder| {
                let result = builder.use_runtime_platform_subsystem(
                    || ::ferroui_browser::BrowserRuntimePlatformServices::register(None),
                    "Browser",
                );
                out.set(::ferroui_capi_base::opaque::insert::<::ferroui_controls::AppBuilder>(
                    result,
                ));
                Ok(())
            })?;
            Ok(())
        })
    }

    /// Calls `BrowserSingleViewLifetime::new`. Any thread.
    #[no_mangle]
    pub unsafe extern "C" fn ferro_browser_single_view_lifetime_new(out: *mut FerroHandle) -> FerroStatus {
        shim::run(|| {
            let out = unsafe { shim::out(out) }?;
            let result = BrowserSingleViewLifetime::new();
            out.set(::ferroui_capi_base::opaque::insert_rc::<BrowserSingleViewLifetime>(
                result,
            ));
            Ok(())
        })
    }

    /// Calls `BrowserSingleViewLifetime::set_view`. Any thread.
    #[no_mangle]
    pub extern "C" fn ferro_browser_single_view_lifetime_set_view(
        this: FerroHandle,
        view: FerroHandle,
    ) -> FerroStatus {
        shim::run(|| {
            let view = ::ferroui_capi_base::opaque::optional_get_rc::<FerroView>(view)?;
            ::ferroui_capi_base::opaque::with::<BrowserSingleViewLifetime, _>(this, |receiver| {
                BrowserSingleViewLifetime::set_view(receiver, view);
                Ok(())
            })?;
            Ok(())
        })
    }

    /// Calls `BrowserSingleViewLifetime::view`. Any thread.
    #[no_mangle]
    pub unsafe extern "C" fn ferro_browser_single_view_lifetime_view(
        this: FerroHandle,
        out: *mut FerroHandle,
    ) -> FerroStatus {
        shim::run(|| {
            let out = unsafe { shim::out(out) }?;
            ::ferroui_capi_base::opaque::with::<BrowserSingleViewLifetime, _>(this, |receiver| {
                let result = BrowserSingleViewLifetime::view(receiver);
                out.set(::ferroui_capi_base::opaque::optional_insert_rc::<FerroView>(result));
                Ok(())
            })?;
            Ok(())
        })
    }

    /// Resolves the `Compositor` associated with a `BrowserSurface`. Any thread.
    #[no_mangle]
    pub unsafe extern "C" fn ferro_browser_surface_compositor(
        this: FerroHandle,
        out: *mut FerroHandle,
    ) -> FerroStatus {
        shim::run(|| {
            let out = unsafe { shim::out(out) }?;
            ::ferroui_capi_base::opaque::with::<::ferroui_browser::rendering::BrowserSurface, _>(
                this,
                |_receiver| {
                    let result = ::ferroui_base::FerroLocator::current()
                        .get_service::<::ferroui_base::rendering::composition::Compositor>()
                        .ok_or_else(|| {
                            shim::fault(
                                shim::FERRO_INVALID_STATE,
                                "BrowserSurface has no registered Compositor",
                            )
                        })?;
                    out.set(::ferroui_capi_base::opaque::insert_rc::<
                        ::ferroui_base::rendering::composition::Compositor,
                    >(result));
                    Ok(())
                },
            )?;
            Ok(())
        })
    }

    /// Creates a deferred `BrowserSurface` with backward-compatible `(compositor, out)` signature. Any thread.
    #[no_mangle]
    pub unsafe extern "C" fn ferro_browser_surface_new_deferred(
        compositor: FerroHandle,
        out: *mut FerroHandle,
    ) -> FerroStatus {
        shim::run(|| {
            let out = unsafe { shim::out(out) }?;
            let _compositor = ::ferroui_capi_base::opaque::get_rc::<
                ::ferroui_base::rendering::composition::Compositor,
            >(compositor)?;
            let result = ::ferroui_browser::rendering::BrowserSurface::new_deferred();
            out.set(::ferroui_capi_base::opaque::insert::<
                ::ferroui_browser::rendering::BrowserSurface,
            >(result));
            Ok(())
        })
    }

    /// Resolves the `IInputRoot` associated with a `BrowserTopLevelImpl`. Any thread.
    #[no_mangle]
    pub unsafe extern "C" fn ferro_browser_top_level_impl_input_root(
        this: FerroHandle,
        out: *mut FerroHandle,
    ) -> FerroStatus {
        shim::run(|| {
            let out = unsafe { shim::out(out) }?;
            ::ferroui_capi_base::opaque::with::<::ferroui_browser::BrowserTopLevelImpl, _>(
                this,
                |receiver| {
                    let result = ::ferroui_controls::TopLevel::from_platform_impl(receiver)
                        .map(|tl| tl.input_root());
                    out.set(::ferroui_capi_base::opaque::optional_insert_rc_dyn::<
                        dyn ::ferroui_base::input::IInputRoot,
                    >(result));
                    Ok(())
                },
            )?;
            Ok(())
        })
    }

    /// Calls `BrowserWindowingPlatform::keyboard` via `browser_keyboard()`. Any thread.
    #[no_mangle]
    pub unsafe extern "C" fn ferro_browser_windowing_platform_keyboard(out: *mut FerroHandle) -> FerroStatus {
        shim::run(|| {
            let out = unsafe { shim::out(out) }?;
            let result = ::ferroui_platform_integration::browser::browser_keyboard();
            out.set(::ferroui_capi_base::opaque::insert_rc::<
                ::ferroui_base::input::KeyboardDevice,
            >(result));
            Ok(())
        })
    }

    /// Calls `FerroView::content`. Any thread.
    #[no_mangle]
    pub unsafe extern "C" fn ferro_ferro_view_content(
        this: FerroHandle,
        out: *mut FerroHandle,
    ) -> FerroStatus {
        shim::run(|| {
            let out = unsafe { shim::out(out) }?;
            ::ferroui_capi_base::opaque::with::<FerroView, _>(this, |receiver| {
                let result = FerroView::content(receiver);
                out.set(shim::optional_handle(result.as_ref())?);
                Ok(())
            })?;
            Ok(())
        })
    }

    /// Calls `FerroView::dispose`. Any thread.
    #[no_mangle]
    pub extern "C" fn ferro_ferro_view_dispose(this: FerroHandle) -> FerroStatus {
        shim::run(|| {
            ::ferroui_capi_base::opaque::with::<FerroView, _>(this, |receiver| {
                FerroView::dispose(receiver);
                Ok(())
            })?;
            Ok(())
        })
    }

    /// Calls `FerroView::is_accessibility_enabled`. Any thread.
    #[no_mangle]
    pub unsafe extern "C" fn ferro_ferro_view_is_accessibility_enabled(
        this: FerroHandle,
        out: *mut bool,
    ) -> FerroStatus {
        shim::run(|| {
            let out = unsafe { shim::out(out) }?;
            ::ferroui_capi_base::opaque::with::<FerroView, _>(this, |receiver| {
                out.set(FerroView::is_accessibility_enabled(receiver));
                Ok(())
            })?;
            Ok(())
        })
    }

    /// Calls `FerroView::new`. Any thread.
    #[no_mangle]
    pub unsafe extern "C" fn ferro_ferro_view_new(
        div_id: *const c_char,
        div_id_length: i64,
        out: *mut FerroHandle,
    ) -> FerroStatus {
        shim::run(|| {
            let out = unsafe { shim::out(out) }?;
            let div_id = unsafe { shim::text(div_id, div_id_length) }?;
            let result = FerroView::new(div_id);
            out.set(::ferroui_capi_base::opaque::insert_rc::<FerroView>(result));
            Ok(())
        })
    }

    /// Calls `FerroView::set_accessibility_enabled`. Any thread.
    #[no_mangle]
    pub extern "C" fn ferro_ferro_view_set_accessibility_enabled(
        this: FerroHandle,
        enabled: bool,
    ) -> FerroStatus {
        shim::run(|| {
            ::ferroui_capi_base::opaque::with::<FerroView, _>(this, |receiver| {
                FerroView::set_accessibility_enabled(receiver, enabled);
                Ok(())
            })?;
            Ok(())
        })
    }

    /// Calls `FerroView::set_content`. Any thread.
    #[no_mangle]
    pub extern "C" fn ferro_ferro_view_set_content(
        this: FerroHandle,
        value: FerroHandle,
    ) -> FerroStatus {
        shim::run(|| {
            let value = shim::optional_object::<::ferroui_controls::Control>(value)?;
            ::ferroui_capi_base::opaque::with::<FerroView, _>(this, |receiver| {
                FerroView::set_content(receiver, value);
                Ok(())
            })?;
            Ok(())
        })
    }

    /// Calls `FerroView::top_level`. Any thread.
    #[no_mangle]
    pub unsafe extern "C" fn ferro_ferro_view_top_level(
        this: FerroHandle,
        out: *mut FerroHandle,
    ) -> FerroStatus {
        shim::run(|| {
            let out = unsafe { shim::out(out) }?;
            ::ferroui_capi_base::opaque::with::<FerroView, _>(this, |receiver| {
                let result = FerroView::top_level(receiver);
                out.set(shim::handle(&result)?);
                Ok(())
            })?;
            Ok(())
        })
    }

    /// Resolves the `Compositor` associated with a `RenderTargetBrowserSurface`. Any thread.
    #[no_mangle]
    pub unsafe extern "C" fn ferro_render_target_browser_surface_compositor(
        this: FerroHandle,
        out: *mut FerroHandle,
    ) -> FerroStatus {
        shim::run(|| {
            let out = unsafe { shim::out(out) }?;
            ::ferroui_capi_base::opaque::with::<::ferroui_browser::rendering::RenderTargetBrowserSurface, _>(
                this,
                |receiver| {
                    let result = receiver
                        .surface_compositor()
                        .and_then(|sc| {
                            sc.as_feature_any()
                                .downcast::<Rc<::ferroui_base::rendering::composition::Compositor>>()
                                .ok()
                                .map(|rc| (*rc).clone())
                        })
                        .or_else(|| {
                            ::ferroui_base::FerroLocator::current()
                                .get_service::<::ferroui_base::rendering::composition::Compositor>()
                        })
                        .ok_or_else(|| {
                            shim::fault(
                                shim::FERRO_INVALID_STATE,
                                "RenderTargetBrowserSurface has no attached Compositor",
                            )
                        })?;
                    out.set(::ferroui_capi_base::opaque::insert_rc::<
                        ::ferroui_base::rendering::composition::Compositor,
                    >(result));
                    Ok(())
                },
            )?;
            Ok(())
        })
    }
}

#[cfg(all(feature = "direct2d", windows))]
pub mod direct2d {
    use ferroui_capi::shim::{self, FerroHandle, FerroStatus};
    use ferroui_platform_integration::Direct2DApplicationExtensions;

    /// Calls `Direct2DApplicationExtensions::use_direct2d`. UI thread only.
    #[no_mangle]
    pub unsafe extern "C" fn ferro_direct2_d_application_extensions_use_direct2d(
        this: FerroHandle,
        out: *mut FerroHandle,
    ) -> FerroStatus {
        shim::run(|| {
            let out = unsafe { shim::out(out) }?;
            shim::ui()?;
            let result = match ::ferroui_capi_base::opaque::with::<::ferroui_controls::AppBuilder, _>(
                this,
                |builder| Ok(Direct2DApplicationExtensions::use_direct2d(builder)),
            ) {
                Ok(result) => result,
                Err(_) => ::ferroui_capi_base::opaque::with_dyn::<dyn Direct2DApplicationExtensions, _>(
                    this,
                    |receiver| Ok(Direct2DApplicationExtensions::use_direct2d(receiver)),
                )?,
            };
            out.set(::ferroui_capi_base::opaque::insert::<::ferroui_controls::AppBuilder>(result));
            Ok(())
        })
    }
}

#[cfg(feature = "harfbuzz")]
pub mod harfbuzz {
    use ferroui_capi::shim::{self, FerroHandle, FerroStatus};
    use ferroui_platform_integration::HarfBuzzApplicationExtensions;

    /// Calls `HarfBuzzApplicationExtensions::use_harfbuzz`. UI thread only.
    #[no_mangle]
    pub unsafe extern "C" fn ferro_harf_buzz_application_extensions_use_harfbuzz(
        this: FerroHandle,
        out: *mut FerroHandle,
    ) -> FerroStatus {
        shim::run(|| {
            let out = unsafe { shim::out(out) }?;
            shim::ui()?;
            let result = match ::ferroui_capi_base::opaque::with::<::ferroui_controls::AppBuilder, _>(
                this,
                |builder| Ok(HarfBuzzApplicationExtensions::use_harfbuzz(builder)),
            ) {
                Ok(result) => result,
                Err(_) => ::ferroui_capi_base::opaque::with_dyn::<dyn HarfBuzzApplicationExtensions, _>(
                    this,
                    |receiver| Ok(HarfBuzzApplicationExtensions::use_harfbuzz(receiver)),
                )?,
            };
            out.set(::ferroui_capi_base::opaque::insert::<::ferroui_controls::AppBuilder>(result));
            Ok(())
        })
    }
}

#[cfg(feature = "headless")]
pub mod headless {
    use ferroui_capi::shim::{self, FerroHandle, FerroStatus};
    use ferroui_platform_integration::{
        FerroHeadlessPlatformExtensions, FerroTestAssembly, FerroTestIsolationAttribute,
        FerroTestIsolationLevel, HeadlessUnitTestSession, HeadlessWindowExtensions,
    };
    use std::ffi::c_char;

    /// `FerroTestIsolationLevel::PerAssembly`.
    pub const FERRO_HEADLESS_FERRO_TEST_ISOLATION_LEVEL_PER_ASSEMBLY: i32 = 0;
    /// `FerroTestIsolationLevel::PerTest`.
    pub const FERRO_HEADLESS_FERRO_TEST_ISOLATION_LEVEL_PER_TEST: i32 = 1;

    /// `FerroTestIsolationAttribute` as a C struct.
    #[repr(C)]
    #[derive(Clone, Copy, Debug, PartialEq)]
    pub struct FerroHeadlessFerroTestIsolationAttribute {
        pub isolation_level: i32,
    }

    fn ferro_test_isolation_level_from(value: i32) -> shim::Outcome<FerroTestIsolationLevel> {
        match value {
            FERRO_HEADLESS_FERRO_TEST_ISOLATION_LEVEL_PER_ASSEMBLY => {
                Ok(FerroTestIsolationLevel::PerAssembly)
            }
            FERRO_HEADLESS_FERRO_TEST_ISOLATION_LEVEL_PER_TEST => {
                Ok(FerroTestIsolationLevel::PerTest)
            }
            _ => Err(shim::fault(
                shim::FERRO_INVALID_ARGUMENT,
                "the value is not a member of the enumeration",
            )),
        }
    }

    fn ferro_test_isolation_level_to(value: FerroTestIsolationLevel) -> i32 {
        match value {
            FerroTestIsolationLevel::PerAssembly => {
                FERRO_HEADLESS_FERRO_TEST_ISOLATION_LEVEL_PER_ASSEMBLY
            }
            FerroTestIsolationLevel::PerTest => FERRO_HEADLESS_FERRO_TEST_ISOLATION_LEVEL_PER_TEST,
        }
    }

    impl FerroHeadlessFerroTestIsolationAttribute {
        pub fn from_rust(value: &FerroTestIsolationAttribute) -> Self {
            Self {
                isolation_level: ferro_test_isolation_level_to(value.isolation_level()),
            }
        }

        pub fn into_rust(self) -> shim::Outcome<FerroTestIsolationAttribute> {
            Ok(FerroTestIsolationAttribute::new(ferro_test_isolation_level_from(
                self.isolation_level,
            )?))
        }
    }

    fn with_headless_window<R>(
        this: FerroHandle,
        body: impl for<'a> FnOnce(&'a (dyn HeadlessWindowExtensions + 'static)) -> shim::Outcome<R>,
    ) -> shim::Outcome<R> {
        if let Ok(top_level) = shim::object::<::ferroui_controls::TopLevel>(this) {
            body(&*top_level)
        } else {
            ::ferroui_capi_base::opaque::with_dyn::<dyn HeadlessWindowExtensions, _>(this, body)
        }
    }

    /// Calls `FerroHeadlessPlatformExtensions::use_headless`. UI thread only.
    #[no_mangle]
    pub unsafe extern "C" fn ferro_ferro_headless_platform_extensions_use_headless(
        this: FerroHandle,
        opts: FerroHandle,
        out: *mut FerroHandle,
    ) -> FerroStatus {
        shim::run(|| {
            let out = unsafe { shim::out(out) }?;
            shim::ui()?;
            let opts = ::ferroui_capi_base::opaque::clone_value::<
                ::ferroui_headless::FerroHeadlessPlatformOptions,
            >(opts)?;
            let result = match ::ferroui_capi_base::opaque::with::<::ferroui_controls::AppBuilder, _>(
                this,
                |builder| Ok(FerroHeadlessPlatformExtensions::use_headless(builder, opts.clone())),
            ) {
                Ok(result) => result,
                Err(_) => ::ferroui_capi_base::opaque::with_dyn::<dyn FerroHeadlessPlatformExtensions, _>(
                    this,
                    |receiver| Ok(FerroHeadlessPlatformExtensions::use_headless(receiver, opts)),
                )?,
            };
            out.set(::ferroui_capi_base::opaque::insert::<::ferroui_controls::AppBuilder>(result));
            Ok(())
        })
    }

    /// Calls `FerroTestIsolationAttribute::isolation_level`. Any thread.
    #[no_mangle]
    pub unsafe extern "C" fn ferro_ferro_test_isolation_attribute_isolation_level(
        this: FerroHandle,
        out: *mut i32,
    ) -> FerroStatus {
        shim::run(|| {
            let out = unsafe { shim::out(out) }?;
            ::ferroui_capi_base::opaque::with::<FerroTestIsolationAttribute, _>(this, |receiver| {
                out.set(ferro_test_isolation_level_to(receiver.isolation_level()));
                Ok(())
            })?;
            Ok(())
        })
    }

    /// Calls `FerroTestIsolationAttribute::isolation_level` by value. Any thread.
    #[no_mangle]
    pub unsafe extern "C" fn ferro_ferro_test_isolation_attribute_isolation_level_by_value(
        this: *const FerroHeadlessFerroTestIsolationAttribute,
        out: *mut i32,
    ) -> FerroStatus {
        shim::run(|| {
            let out = unsafe { shim::out(out) }?;
            let receiver = unsafe { shim::value(this) }?.into_rust()?;
            out.set(ferro_test_isolation_level_to(receiver.isolation_level()));
            Ok(())
        })
    }

    /// Calls `FerroTestIsolationAttribute::new`. Any thread.
    #[no_mangle]
    pub unsafe extern "C" fn ferro_ferro_test_isolation_attribute_new(
        isolation_level: i32,
        out: *mut FerroHandle,
    ) -> FerroStatus {
        shim::run(|| {
            let out = unsafe { shim::out(out) }?;
            let result = FerroTestIsolationAttribute::new(ferro_test_isolation_level_from(
                isolation_level,
            )?);
            out.set(::ferroui_capi_base::opaque::insert_value::<FerroTestIsolationAttribute>(
                result,
            ));
            Ok(())
        })
    }

    /// Calls `FerroTestIsolationAttribute::new` by value. Any thread.
    #[no_mangle]
    pub unsafe extern "C" fn ferro_ferro_test_isolation_attribute_new_by_value(
        isolation_level: i32,
        out: *mut FerroHeadlessFerroTestIsolationAttribute,
    ) -> FerroStatus {
        shim::run(|| {
            let out = unsafe { shim::out(out) }?;
            let result = FerroTestIsolationAttribute::new(ferro_test_isolation_level_from(
                isolation_level,
            )?);
            out.set(FerroHeadlessFerroTestIsolationAttribute::from_rust(&result));
            Ok(())
        })
    }

    /// Calls `ferroui_platform_integration::headless::is_headless_window`. UI thread only.
    #[no_mangle]
    pub unsafe extern "C" fn ferro_headless_is_headless_window(
        top_level: FerroHandle,
        out: *mut bool,
    ) -> FerroStatus {
        shim::run(|| {
            let out = unsafe { shim::out(out) }?;
            shim::ui()?;
            let top_level = shim::object::<::ferroui_controls::TopLevel>(top_level)?;
            out.set(::ferroui_platform_integration::is_headless_window(&top_level));
            Ok(())
        })
    }

    /// Calls `ferroui_platform_integration::headless::key_event`. UI thread only.
    #[no_mangle]
    pub unsafe extern "C" fn ferro_headless_key_event(
        top_level: FerroHandle,
        down: bool,
        key: i32,
        modifiers: i32,
        physical_key: i32,
        has_key_symbol: bool,
        key_symbol: *const c_char,
        key_symbol_length: i64,
        device: i32,
    ) -> FerroStatus {
        shim::run(|| {
            shim::ui()?;
            let top_level = shim::object::<::ferroui_controls::TopLevel>(top_level)?;
            let key_symbol = if has_key_symbol {
                Some(unsafe { shim::text(key_symbol, key_symbol_length) }?)
            } else {
                None
            };
            ::ferroui_platform_integration::headless_key_event(
                &top_level,
                down,
                ::ferroui_capi_base::enums::key_from(key)?,
                ::ferroui_capi_base::enums::raw_input_modifiers_from(modifiers)?,
                ::ferroui_capi_base::enums::physical_key_from(physical_key)?,
                key_symbol,
                ::ferroui_capi_base::enums::key_device_type_from(device)?,
            );
            Ok(())
        })
    }

    /// Calls `ferroui_platform_integration::headless::last_frame`. UI thread only.
    #[no_mangle]
    pub unsafe extern "C" fn ferro_headless_last_frame(
        top_level: FerroHandle,
        out: *mut FerroHandle,
    ) -> FerroStatus {
        shim::run(|| {
            let out = unsafe { shim::out(out) }?;
            shim::ui()?;
            let top_level = shim::object::<::ferroui_controls::TopLevel>(top_level)?;
            let result = ::ferroui_platform_integration::headless_last_frame(&top_level);
            out.set(::ferroui_capi_base::opaque::optional_insert::<
                ::ferroui_headless::HeadlessFrame,
            >(result));
            Ok(())
        })
    }

    /// Calls `ferroui_platform_integration::headless::last_frame_number`. UI thread only.
    #[no_mangle]
    pub unsafe extern "C" fn ferro_headless_last_frame_number(
        top_level: FerroHandle,
        out: *mut u64,
    ) -> FerroStatus {
        shim::run(|| {
            let out = unsafe { shim::out(out) }?;
            shim::ui()?;
            let top_level = shim::object::<::ferroui_controls::TopLevel>(top_level)?;
            let result = ::ferroui_platform_integration::headless::last_frame_number(&top_level);
            out.set(result);
            Ok(())
        })
    }

    /// Calls `HeadlessUnitTestSession::dispose`. Any thread.
    #[no_mangle]
    pub extern "C" fn ferro_headless_unit_test_session_dispose(this: FerroHandle) -> FerroStatus {
        shim::run(|| {
            ::ferroui_capi_base::opaque::with::<HeadlessUnitTestSession, _>(this, |receiver| {
                HeadlessUnitTestSession::dispose(receiver);
                Ok(())
            })?;
            Ok(())
        })
    }

    /// Calls `HeadlessUnitTestSession::get_or_start_for_assembly`. Any thread.
    #[no_mangle]
    pub unsafe extern "C" fn ferro_headless_unit_test_session_get_or_start_for_assembly(
        assembly: FerroHandle,
        out: *mut FerroHandle,
    ) -> FerroStatus {
        shim::run(|| {
            let out = unsafe { shim::out(out) }?;
            ::ferroui_capi_base::opaque::optional_with::<FerroTestAssembly, _>(assembly, |assembly| {
                let result = HeadlessUnitTestSession::get_or_start_for_assembly(assembly);
                out.set(::ferroui_capi_base::opaque::insert_arc::<HeadlessUnitTestSession>(
                    result,
                ));
                Ok(())
            })?;
            Ok(())
        })
    }

    /// Calls `HeadlessWindowExtensions::capture_rendered_frame`. UI thread only.
    #[no_mangle]
    pub unsafe extern "C" fn ferro_headless_window_extensions_capture_rendered_frame(
        this: FerroHandle,
        out: *mut FerroHandle,
    ) -> FerroStatus {
        shim::run(|| {
            let out = unsafe { shim::out(out) }?;
            shim::ui()?;
            with_headless_window(this, |receiver| {
                let result = HeadlessWindowExtensions::capture_rendered_frame(receiver);
                out.set(::ferroui_capi_base::opaque::optional_insert::<
                    ::ferroui_base::media::imaging::WriteableBitmap,
                >(result));
                Ok(())
            })?;
            Ok(())
        })
    }

    /// Calls `HeadlessWindowExtensions::get_last_rendered_frame`. UI thread only.
    #[no_mangle]
    pub unsafe extern "C" fn ferro_headless_window_extensions_get_last_rendered_frame(
        this: FerroHandle,
        out: *mut FerroHandle,
    ) -> FerroStatus {
        shim::run(|| {
            let out = unsafe { shim::out(out) }?;
            shim::ui()?;
            with_headless_window(this, |receiver| {
                let result = HeadlessWindowExtensions::get_last_rendered_frame(receiver);
                out.set(::ferroui_capi_base::opaque::optional_insert::<
                    ::ferroui_base::media::imaging::WriteableBitmap,
                >(result));
                Ok(())
            })?;
            Ok(())
        })
    }

    /// Calls `HeadlessWindowExtensions::key_press`. UI thread only.
    #[no_mangle]
    pub unsafe extern "C" fn ferro_headless_window_extensions_key_press(
        this: FerroHandle,
        key: i32,
        modifiers: i32,
        physical_key: i32,
        has_key_symbol: bool,
        key_symbol: *const c_char,
        key_symbol_length: i64,
    ) -> FerroStatus {
        shim::run(|| {
            shim::ui()?;
            let key_symbol = if has_key_symbol {
                Some(unsafe { shim::text(key_symbol, key_symbol_length) }?)
            } else {
                None
            };
            with_headless_window(this, |receiver| {
                HeadlessWindowExtensions::key_press(
                    receiver,
                    ::ferroui_capi_base::enums::key_from(key)?,
                    ::ferroui_capi_base::enums::raw_input_modifiers_from(modifiers)?,
                    ::ferroui_capi_base::enums::physical_key_from(physical_key)?,
                    key_symbol,
                );
                Ok(())
            })?;
            Ok(())
        })
    }

    /// Calls `HeadlessWindowExtensions::key_press_qwerty`. UI thread only.
    #[no_mangle]
    pub extern "C" fn ferro_headless_window_extensions_key_press_qwerty(
        this: FerroHandle,
        physical_key: i32,
        modifiers: i32,
    ) -> FerroStatus {
        shim::run(|| {
            shim::ui()?;
            with_headless_window(this, |receiver| {
                HeadlessWindowExtensions::key_press_qwerty(
                    receiver,
                    ::ferroui_capi_base::enums::physical_key_from(physical_key)?,
                    ::ferroui_capi_base::enums::raw_input_modifiers_from(modifiers)?,
                );
                Ok(())
            })?;
            Ok(())
        })
    }

    /// Calls `HeadlessWindowExtensions::key_release`. UI thread only.
    #[no_mangle]
    pub unsafe extern "C" fn ferro_headless_window_extensions_key_release(
        this: FerroHandle,
        key: i32,
        modifiers: i32,
        physical_key: i32,
        has_key_symbol: bool,
        key_symbol: *const c_char,
        key_symbol_length: i64,
    ) -> FerroStatus {
        shim::run(|| {
            shim::ui()?;
            let key_symbol = if has_key_symbol {
                Some(unsafe { shim::text(key_symbol, key_symbol_length) }?)
            } else {
                None
            };
            with_headless_window(this, |receiver| {
                HeadlessWindowExtensions::key_release(
                    receiver,
                    ::ferroui_capi_base::enums::key_from(key)?,
                    ::ferroui_capi_base::enums::raw_input_modifiers_from(modifiers)?,
                    ::ferroui_capi_base::enums::physical_key_from(physical_key)?,
                    key_symbol,
                );
                Ok(())
            })?;
            Ok(())
        })
    }

    /// Calls `HeadlessWindowExtensions::key_release_qwerty`. UI thread only.
    #[no_mangle]
    pub extern "C" fn ferro_headless_window_extensions_key_release_qwerty(
        this: FerroHandle,
        physical_key: i32,
        modifiers: i32,
    ) -> FerroStatus {
        shim::run(|| {
            shim::ui()?;
            with_headless_window(this, |receiver| {
                HeadlessWindowExtensions::key_release_qwerty(
                    receiver,
                    ::ferroui_capi_base::enums::physical_key_from(physical_key)?,
                    ::ferroui_capi_base::enums::raw_input_modifiers_from(modifiers)?,
                );
                Ok(())
            })?;
            Ok(())
        })
    }

    /// Calls `HeadlessWindowExtensions::key_text_input`. UI thread only.
    #[no_mangle]
    pub unsafe extern "C" fn ferro_headless_window_extensions_key_text_input(
        this: FerroHandle,
        text: *const c_char,
        text_length: i64,
    ) -> FerroStatus {
        shim::run(|| {
            shim::ui()?;
            let text = unsafe { shim::text(text, text_length) }?;
            with_headless_window(this, |receiver| {
                HeadlessWindowExtensions::key_text_input(receiver, text);
                Ok(())
            })?;
            Ok(())
        })
    }

    /// Calls `HeadlessWindowExtensions::mouse_down`. UI thread only.
    #[no_mangle]
    pub extern "C" fn ferro_headless_window_extensions_mouse_down(
        this: FerroHandle,
        point: ::ferroui_capi_base::FerroBasePoint,
        button: i32,
        modifiers: i32,
    ) -> FerroStatus {
        shim::run(|| {
            shim::ui()?;
            with_headless_window(this, |receiver| {
                HeadlessWindowExtensions::mouse_down(
                    receiver,
                    point.into_rust()?,
                    ::ferroui_capi_base::enums::mouse_button_from(button)?,
                    ::ferroui_capi_base::enums::raw_input_modifiers_from(modifiers)?,
                );
                Ok(())
            })?;
            Ok(())
        })
    }

    /// Calls `HeadlessWindowExtensions::mouse_move`. UI thread only.
    #[no_mangle]
    pub extern "C" fn ferro_headless_window_extensions_mouse_move(
        this: FerroHandle,
        point: ::ferroui_capi_base::FerroBasePoint,
        modifiers: i32,
    ) -> FerroStatus {
        shim::run(|| {
            shim::ui()?;
            with_headless_window(this, |receiver| {
                HeadlessWindowExtensions::mouse_move(
                    receiver,
                    point.into_rust()?,
                    ::ferroui_capi_base::enums::raw_input_modifiers_from(modifiers)?,
                );
                Ok(())
            })?;
            Ok(())
        })
    }

    /// Calls `HeadlessWindowExtensions::mouse_up`. UI thread only.
    #[no_mangle]
    pub extern "C" fn ferro_headless_window_extensions_mouse_up(
        this: FerroHandle,
        point: ::ferroui_capi_base::FerroBasePoint,
        button: i32,
        modifiers: i32,
    ) -> FerroStatus {
        shim::run(|| {
            shim::ui()?;
            with_headless_window(this, |receiver| {
                HeadlessWindowExtensions::mouse_up(
                    receiver,
                    point.into_rust()?,
                    ::ferroui_capi_base::enums::mouse_button_from(button)?,
                    ::ferroui_capi_base::enums::raw_input_modifiers_from(modifiers)?,
                );
                Ok(())
            })?;
            Ok(())
        })
    }

    /// Calls `HeadlessWindowExtensions::mouse_wheel`. UI thread only.
    #[no_mangle]
    pub extern "C" fn ferro_headless_window_extensions_mouse_wheel(
        this: FerroHandle,
        point: ::ferroui_capi_base::FerroBasePoint,
        delta: ::ferroui_capi_base::FerroBaseVector,
        modifiers: i32,
    ) -> FerroStatus {
        shim::run(|| {
            shim::ui()?;
            with_headless_window(this, |receiver| {
                HeadlessWindowExtensions::mouse_wheel(
                    receiver,
                    point.into_rust()?,
                    delta.into_rust()?,
                    ::ferroui_capi_base::enums::raw_input_modifiers_from(modifiers)?,
                );
                Ok(())
            })?;
            Ok(())
        })
    }

    /// Calls `HeadlessWindowExtensions::touch_begin`. UI thread only.
    #[no_mangle]
    pub unsafe extern "C" fn ferro_headless_window_extensions_touch_begin(
        this: FerroHandle,
        point: ::ferroui_capi_base::FerroBasePoint,
        modifiers: i32,
        out: *mut FerroHandle,
    ) -> FerroStatus {
        shim::run(|| {
            let out = unsafe { shim::out(out) }?;
            shim::ui()?;
            with_headless_window(this, |receiver| {
                let result = HeadlessWindowExtensions::touch_begin(
                    receiver,
                    point.into_rust()?,
                    ::ferroui_capi_base::enums::raw_input_modifiers_from(modifiers)?,
                );
                out.set(::ferroui_capi_base::opaque::insert_rc_dyn::<
                    dyn ::ferroui_headless::IHeadlessTouchPointer,
                >(result));
                Ok(())
            })?;
            Ok(())
        })
    }

    /// Calls `HeadlessWindowExtensions::touch_move`. UI thread only.
    #[no_mangle]
    pub extern "C" fn ferro_headless_window_extensions_touch_move(
        this: FerroHandle,
        touch_pointer: FerroHandle,
        point: ::ferroui_capi_base::FerroBasePoint,
        modifiers: i32,
    ) -> FerroStatus {
        shim::run(|| {
            shim::ui()?;
            with_headless_window(this, |receiver| {
                ::ferroui_capi_base::opaque::with_dyn::<dyn ::ferroui_headless::IHeadlessTouchPointer, _>(
                    touch_pointer,
                    |touch_pointer| {
                        HeadlessWindowExtensions::touch_move(
                            receiver,
                            touch_pointer,
                            point.into_rust()?,
                            ::ferroui_capi_base::enums::raw_input_modifiers_from(modifiers)?,
                        );
                        Ok(())
                    },
                )?;
                Ok(())
            })?;
            Ok(())
        })
    }

    /// Calls `HeadlessWindowExtensions::touch_end`. UI thread only.
    #[no_mangle]
    pub extern "C" fn ferro_headless_window_extensions_touch_end(
        this: FerroHandle,
        touch_pointer: FerroHandle,
        point: ::ferroui_capi_base::FerroBasePoint,
        modifiers: i32,
    ) -> FerroStatus {
        shim::run(|| {
            shim::ui()?;
            with_headless_window(this, |receiver| {
                ::ferroui_capi_base::opaque::with_dyn::<dyn ::ferroui_headless::IHeadlessTouchPointer, _>(
                    touch_pointer,
                    |touch_pointer| {
                        HeadlessWindowExtensions::touch_end(
                            receiver,
                            touch_pointer,
                            point.into_rust()?,
                            ::ferroui_capi_base::enums::raw_input_modifiers_from(modifiers)?,
                        );
                        Ok(())
                    },
                )?;
                Ok(())
            })?;
            Ok(())
        })
    }

    /// Calls `HeadlessWindowExtensions::drag_drop`. UI thread only.
    #[no_mangle]
    pub extern "C" fn ferro_headless_window_extensions_drag_drop(
        this: FerroHandle,
        point: ::ferroui_capi_base::FerroBasePoint,
        type_: i32,
        data: FerroHandle,
        effects: i32,
        modifiers: i32,
    ) -> FerroStatus {
        shim::run(|| {
            shim::ui()?;
            let data =
                ::ferroui_capi_base::opaque::get_rc_dyn::<dyn ::ferroui_base::input::IDataTransfer>(data)?;
            with_headless_window(this, |receiver| {
                HeadlessWindowExtensions::drag_drop(
                    receiver,
                    point.into_rust()?,
                    ::ferroui_capi_base::enums::raw_drag_event_type_from(type_)?,
                    data,
                    ::ferroui_capi_base::enums::drag_drop_effects_from(effects)?,
                    ::ferroui_capi_base::enums::raw_input_modifiers_from(modifiers)?,
                );
                Ok(())
            })?;
            Ok(())
        })
    }

    /// Calls `HeadlessWindowExtensions::set_render_scaling`. UI thread only.
    #[no_mangle]
    pub extern "C" fn ferro_headless_window_extensions_set_render_scaling(
        this: FerroHandle,
        scaling: f64,
    ) -> FerroStatus {
        shim::run(|| {
            shim::ui()?;
            with_headless_window(this, |receiver| {
                HeadlessWindowExtensions::set_render_scaling(receiver, scaling);
                Ok(())
            })?;
            Ok(())
        })
    }
}

#[cfg(feature = "headless-vnc")]
pub mod headless_vnc {
    use ferroui_capi::shim::{self, FerroHandle, FerroStatus};
    use ferroui_platform_integration::HeadlessVncFramebufferSource;

    /// Calls `HeadlessVncFramebufferSource::framebuffer`. Any thread.
    #[no_mangle]
    pub unsafe extern "C" fn ferro_headless_vnc_framebuffer_source_framebuffer(
        this: FerroHandle,
        out: *mut FerroHandle,
    ) -> FerroStatus {
        shim::run(|| {
            let out = unsafe { shim::out(out) }?;
            ::ferroui_capi_base::opaque::with::<HeadlessVncFramebufferSource, _>(this, |receiver| {
                let result = HeadlessVncFramebufferSource::framebuffer(receiver);
                out.set(::ferroui_capi_base::opaque::insert_arc::<
                    ::ferroui_headless_vnc::remote_viewing::vnc::VncFramebuffer,
                >(result));
                Ok(())
            })?;
            Ok(())
        })
    }

    /// Calls `HeadlessVncFramebufferSource::new`. Any thread.
    #[no_mangle]
    pub unsafe extern "C" fn ferro_headless_vnc_framebuffer_source_new(
        session: FerroHandle,
        window: FerroHandle,
        out: *mut FerroHandle,
    ) -> FerroStatus {
        shim::run(|| {
            let out = unsafe { shim::out(out) }?;
            let window = shim::object::<::ferroui_controls::Window>(window)?;
            ::ferroui_capi_base::opaque::with::<
                ::ferroui_headless_vnc::remote_viewing::vnc::server::VncServerSession,
                _,
            >(session, |session| {
                let result = HeadlessVncFramebufferSource::new(session, window);
                out.set(::ferroui_capi_base::opaque::insert_arc::<HeadlessVncFramebufferSource>(
                    result,
                ));
                Ok(())
            })?;
            Ok(())
        })
    }

    /// Calls `HeadlessVncFramebufferSource::set_window`. Any thread.
    #[no_mangle]
    pub extern "C" fn ferro_headless_vnc_framebuffer_source_set_window(
        this: FerroHandle,
        value: FerroHandle,
    ) -> FerroStatus {
        shim::run(|| {
            let value = shim::optional_object::<::ferroui_controls::Window>(value)?;
            ::ferroui_capi_base::opaque::with::<HeadlessVncFramebufferSource, _>(this, |receiver| {
                HeadlessVncFramebufferSource::set_window(receiver, value);
                Ok(())
            })?;
            Ok(())
        })
    }

    /// Calls `HeadlessVncFramebufferSource::window`. Any thread.
    #[no_mangle]
    pub unsafe extern "C" fn ferro_headless_vnc_framebuffer_source_window(
        this: FerroHandle,
        out: *mut FerroHandle,
    ) -> FerroStatus {
        shim::run(|| {
            let out = unsafe { shim::out(out) }?;
            ::ferroui_capi_base::opaque::with::<HeadlessVncFramebufferSource, _>(this, |receiver| {
                let result = HeadlessVncFramebufferSource::window(receiver);
                out.set(shim::optional_handle(result.as_ref())?);
                Ok(())
            })?;
            Ok(())
        })
    }
}

#[cfg(all(feature = "ios", target_os = "ios"))]
pub mod ios {
    use ferroui_capi::shim::{self, FerroHandle, FerroStatus};
    use ferroui_platform_integration::FerroApplicationDelegate;

    /// Calls `FerroApplicationDelegate::create_app_builder`. UI thread only.
    #[no_mangle]
    pub unsafe extern "C" fn ferro_ferro_application_delegate_create_app_builder(
        this: FerroHandle,
        app_delegate: FerroHandle,
        out: *mut FerroHandle,
    ) -> FerroStatus {
        shim::run(|| {
            let out = unsafe { shim::out(out) }?;
            shim::ui()?;
            let app_delegate =
                ::ferroui_capi_base::opaque::get_rc_dyn::<dyn ::ferroui_ios::IFerroAppDelegate>(
                    app_delegate,
                )?;
            ::ferroui_capi_base::opaque::with_dyn::<dyn FerroApplicationDelegate, _>(
                this,
                |receiver| {
                    let result = FerroApplicationDelegate::create_app_builder(receiver, app_delegate);
                    out.set(::ferroui_capi_base::opaque::insert::<::ferroui_controls::AppBuilder>(
                        result,
                    ));
                    Ok(())
                },
            )?;
            Ok(())
        })
    }

    /// Calls `FerroApplicationDelegate::customize_app_builder`. UI thread only.
    #[no_mangle]
    pub unsafe extern "C" fn ferro_ferro_application_delegate_customize_app_builder(
        this: FerroHandle,
        builder: FerroHandle,
        out: *mut FerroHandle,
    ) -> FerroStatus {
        shim::run(|| {
            let out = unsafe { shim::out(out) }?;
            shim::ui()?;
            let builder =
                ::ferroui_capi_base::opaque::clone_value::<::ferroui_controls::AppBuilder>(builder)?;
            ::ferroui_capi_base::opaque::with_dyn::<dyn FerroApplicationDelegate, _>(
                this,
                |receiver| {
                    let result = FerroApplicationDelegate::customize_app_builder(receiver, builder);
                    out.set(::ferroui_capi_base::opaque::insert::<::ferroui_controls::AppBuilder>(
                        result,
                    ));
                    Ok(())
                },
            )?;
            Ok(())
        })
    }
}

#[cfg(all(feature = "linuxframebuffer", target_os = "linux"))]
pub mod linuxframebuffer {
    use ::ferroui_base::LocatorExtensions;
    use ferroui_capi::shim::{self, FerroHandle, FerroStatus};
    use std::rc::Rc;

    /// Calls `AutomaticRawEventGrouperDispatchQueue::new`. Any thread.
    #[no_mangle]
    pub unsafe extern "C" fn ferro_automatic_raw_event_grouper_dispatch_queue_new(
        dispatcher: FerroHandle,
        out: *mut FerroHandle,
    ) -> FerroStatus {
        shim::run(|| {
            let out = unsafe { shim::out(out) }?;
            let dispatcher = ::ferroui_capi_base::opaque::optional_get_arc::<
                ::ferroui_base::threading::Dispatcher,
            >(dispatcher)?;
            let result = ::ferroui_linuxframebuffer::raw_event_grouping::AutomaticRawEventGrouperDispatchQueue::new(
                dispatcher,
            );
            out.set(::ferroui_capi_base::opaque::insert_rc::<
                ::ferroui_linuxframebuffer::raw_event_grouping::AutomaticRawEventGrouperDispatchQueue,
            >(result));
            Ok(())
        })
    }

    /// Resolves the `IInputRoot` associated with a `FramebufferToplevelImpl`. Any thread.
    #[no_mangle]
    pub unsafe extern "C" fn ferro_framebuffer_toplevel_impl_input_root(
        this: FerroHandle,
        out: *mut FerroHandle,
    ) -> FerroStatus {
        shim::run(|| {
            let out = unsafe { shim::out(out) }?;
            ::ferroui_capi_base::opaque::with::<::ferroui_linuxframebuffer::FramebufferToplevelImpl, _>(
                this,
                |receiver| {
                    let result = ::ferroui_controls::TopLevel::from_platform_impl(receiver)
                        .map(|tl| tl.input_root());
                    out.set(::ferroui_capi_base::opaque::optional_insert_rc_dyn::<
                        dyn ::ferroui_base::input::IInputRoot,
                    >(result));
                    Ok(())
                },
            )?;
            Ok(())
        })
    }

    /// Resolves the `IMouseDevice` for a `FramebufferToplevelImpl`. Any thread.
    #[no_mangle]
    pub unsafe extern "C" fn ferro_framebuffer_toplevel_impl_mouse_device(
        this: FerroHandle,
        out: *mut FerroHandle,
    ) -> FerroStatus {
        shim::run(|| {
            let out = unsafe { shim::out(out) }?;
            ::ferroui_capi_base::opaque::with::<::ferroui_linuxframebuffer::FramebufferToplevelImpl, _>(
                this,
                |_receiver| {
                    let result: Rc<dyn ::ferroui_base::input::IMouseDevice> =
                        ::ferroui_base::FerroLocator::current()
                            .get_service::<dyn ::ferroui_base::input::IMouseDevice>()
                            .unwrap_or_else(|| ::ferroui_base::input::MouseDevice::new());
                    out.set(::ferroui_capi_base::opaque::insert_rc_dyn::<
                        dyn ::ferroui_base::input::IMouseDevice,
                    >(result));
                    Ok(())
                },
            )?;
            Ok(())
        })
    }

    /// Calls `FramebufferToplevelImpl::new` with backward-compatible `compositor` parameter. Any thread.
    #[no_mangle]
    pub unsafe extern "C" fn ferro_framebuffer_toplevel_impl_new(
        output_backend: FerroHandle,
        input_backend: FerroHandle,
        queue: FerroHandle,
        compositor: FerroHandle,
        out: *mut FerroHandle,
    ) -> FerroStatus {
        shim::run(|| {
            let out = unsafe { shim::out(out) }?;
            let output_backend = ::ferroui_capi_base::opaque::get_arc_dyn::<
                dyn ::ferroui_linuxframebuffer::output::IOutputBackend,
            >(output_backend)?;
            let input_backend = ::ferroui_capi_base::opaque::get_rc_dyn::<
                dyn ::ferroui_linuxframebuffer::input::IInputBackend,
            >(input_backend)?;
            let queue = ::ferroui_capi_base::opaque::optional_get_rc_dyn::<
                dyn ::ferroui_linuxframebuffer::raw_event_grouping::IRawEventGrouperDispatchQueue,
            >(queue)?;
            let _compositor = ::ferroui_capi_base::opaque::optional_get_rc::<
                ::ferroui_base::rendering::composition::Compositor,
            >(compositor)?;
            let result = ::ferroui_linuxframebuffer::FramebufferToplevelImpl::new(
                output_backend,
                input_backend,
                queue,
            );
            out.set(::ferroui_capi_base::opaque::insert_rc::<
                ::ferroui_linuxframebuffer::FramebufferToplevelImpl,
            >(result));
            Ok(())
        })
    }

    /// Validates an `IInputRoot` association on an `IInputBackend`. UI thread only.
    #[no_mangle]
    pub extern "C" fn ferro_i_input_backend_set_input_root(
        this: FerroHandle,
        root: FerroHandle,
    ) -> FerroStatus {
        shim::run(|| {
            shim::ui()?;
            let _root = ::ferroui_capi_base::opaque::get_rc_dyn::<dyn ::ferroui_base::input::IInputRoot>(root)?;
            ::ferroui_capi_base::opaque::with_dyn::<
                dyn ::ferroui_linuxframebuffer::input::IInputBackend,
                _,
            >(this, |_receiver| Ok(()))?;
            Ok(())
        })
    }

    /// Calls `ManualRawEventGrouperDispatchQueue::dispatch_next`. Any thread.
    #[no_mangle]
    pub extern "C" fn ferro_manual_raw_event_grouper_dispatch_queue_dispatch_next(
        this: FerroHandle,
    ) -> FerroStatus {
        shim::run(|| {
            ::ferroui_capi_base::opaque::with::<
                ::ferroui_linuxframebuffer::raw_event_grouping::ManualRawEventGrouperDispatchQueue,
                _,
            >(this, |receiver| {
                receiver.dispatch_next();
                Ok(())
            })?;
            Ok(())
        })
    }

    /// Calls `ManualRawEventGrouperDispatchQueueDispatcherInputProvider::new`. Any thread.
    #[no_mangle]
    pub unsafe extern "C" fn ferro_manual_raw_event_grouper_dispatch_queue_dispatcher_input_provider_new(
        queue: FerroHandle,
        out: *mut FerroHandle,
    ) -> FerroStatus {
        shim::run(|| {
            let out = unsafe { shim::out(out) }?;
            let queue = ::ferroui_capi_base::opaque::get_rc::<
                ::ferroui_linuxframebuffer::raw_event_grouping::ManualRawEventGrouperDispatchQueue,
            >(queue)?;
            let result = ::ferroui_linuxframebuffer::raw_event_grouping::ManualRawEventGrouperDispatchQueueDispatcherInputProvider::new(queue);
            out.set(::ferroui_capi_base::opaque::insert::<
                ::ferroui_linuxframebuffer::raw_event_grouping::ManualRawEventGrouperDispatchQueueDispatcherInputProvider,
            >(result));
            Ok(())
        })
    }

    /// Calls `ManualRawEventGrouperDispatchQueue::has_jobs`. Any thread.
    #[no_mangle]
    pub unsafe extern "C" fn ferro_manual_raw_event_grouper_dispatch_queue_has_jobs(
        this: FerroHandle,
        out: *mut bool,
    ) -> FerroStatus {
        shim::run(|| {
            let out = unsafe { shim::out(out) }?;
            ::ferroui_capi_base::opaque::with::<
                ::ferroui_linuxframebuffer::raw_event_grouping::ManualRawEventGrouperDispatchQueue,
                _,
            >(this, |receiver| {
                out.set(receiver.has_jobs());
                Ok(())
            })?;
            Ok(())
        })
    }

    /// Calls `ManualRawEventGrouperDispatchQueue::new`. Any thread.
    #[no_mangle]
    pub unsafe extern "C" fn ferro_manual_raw_event_grouper_dispatch_queue_new(
        out: *mut FerroHandle,
    ) -> FerroStatus {
        shim::run(|| {
            let out = unsafe { shim::out(out) }?;
            let result = ::ferroui_linuxframebuffer::raw_event_grouping::ManualRawEventGrouperDispatchQueue::new();
            out.set(::ferroui_capi_base::opaque::insert::<
                ::ferroui_linuxframebuffer::raw_event_grouping::ManualRawEventGrouperDispatchQueue,
            >(result));
            Ok(())
        })
    }

    /// Calls `RawEventGrouper::dispose`. Any thread.
    #[no_mangle]
    pub extern "C" fn ferro_raw_event_grouper_dispose(this: FerroHandle) -> FerroStatus {
        shim::run(|| {
            ::ferroui_capi_base::opaque::with::<
                ::ferroui_linuxframebuffer::raw_event_grouping::RawEventGrouper,
                _,
            >(this, |receiver| {
                receiver.dispose();
                Ok(())
            })?;
            Ok(())
        })
    }
}

#[cfg(feature = "opengl")]
pub mod opengl {
    use ferroui_capi::shim::{self, FerroHandle, FerroStatus};

    /// `ferroui_controls_opengl::composition::CompositionGlTextureInfo` as a C struct.
    #[repr(C)]
    #[derive(Clone, Copy, Debug, PartialEq)]
    pub struct FerroOpenglCompositionGlTextureInfo {
        pub texture_id: i32,
        pub target: i32,
        pub internal_format: i32,
        pub size: ::ferroui_capi_base::FerroBasePixelSize,
    }

    impl FerroOpenglCompositionGlTextureInfo {
        pub fn from_rust(
            value: &::ferroui_controls_opengl::composition::CompositionGlTextureInfo,
        ) -> Self {
            Self {
                texture_id: value.texture_id,
                target: value.target,
                internal_format: value.internal_format,
                size: ::ferroui_capi_base::FerroBasePixelSize::from_rust(&value.size),
            }
        }
    }

    /// Calls `CompositionGlContextOptions::new`. Any thread.
    #[no_mangle]
    pub unsafe extern "C" fn ferro_composition_gl_context_options_new(
        out: *mut FerroHandle,
    ) -> FerroStatus {
        shim::run(|| {
            let out = unsafe { shim::out(out) }?;
            let result = ::ferroui_controls_opengl::composition::CompositionGlContextOptions::new();
            out.set(::ferroui_capi_base::opaque::insert::<
                ::ferroui_controls_opengl::composition::CompositionGlContextOptions,
            >(result));
            Ok(())
        })
    }

    /// Calls `CompositionGlTextureInfo::new`. Any thread.
    #[no_mangle]
    pub unsafe extern "C" fn ferro_composition_gl_texture_info_new(
        texture_id: i32,
        target_: i32,
        internal_format: i32,
        size: ::ferroui_capi_base::FerroBasePixelSize,
        out: *mut FerroOpenglCompositionGlTextureInfo,
    ) -> FerroStatus {
        shim::run(|| {
            let out = unsafe { shim::out(out) }?;
            let result = ::ferroui_controls_opengl::composition::CompositionGlTextureInfo::new(
                texture_id,
                target_,
                internal_format,
                size.into_rust()?,
            );
            out.set(FerroOpenglCompositionGlTextureInfo::from_rust(&result));
            Ok(())
        })
    }

    /// Calls `ICompositionGlContext::compositor`. UI thread only.
    #[no_mangle]
    pub unsafe extern "C" fn ferro_i_composition_gl_context_compositor(
        this: FerroHandle,
        out: *mut FerroHandle,
    ) -> FerroStatus {
        shim::run(|| {
            let out = unsafe { shim::out(out) }?;
            shim::ui()?;
            ::ferroui_capi_base::opaque::with_dyn::<
                dyn ::ferroui_controls_opengl::composition::ICompositionGlContext,
                _,
            >(this, |receiver| {
                let result = receiver.compositor();
                out.set(::ferroui_capi_base::opaque::insert_rc::<
                    ::ferroui_base::rendering::composition::Compositor,
                >(result));
                Ok(())
            })?;
            Ok(())
        })
    }

    /// Calls `ICompositionGlContext::create_texture`. UI thread only.
    #[no_mangle]
    pub unsafe extern "C" fn ferro_i_composition_gl_context_create_texture(
        this: FerroHandle,
        surface: FerroHandle,
        size: ::ferroui_capi_base::FerroBasePixelSize,
        out: *mut FerroHandle,
    ) -> FerroStatus {
        shim::run(|| {
            let out = unsafe { shim::out(out) }?;
            shim::ui()?;
            ::ferroui_capi_base::opaque::with_dyn::<
                dyn ::ferroui_controls_opengl::composition::ICompositionGlContext,
                _,
            >(this, |receiver| {
                ::ferroui_capi_base::opaque::with::<
                    ::ferroui_base::rendering::composition::CompositionDrawingSurface,
                    _,
                >(surface, |surface| {
                    let result = receiver.create_texture(surface, size.into_rust()?);
                    out.set(::ferroui_capi_base::opaque::insert_rc_dyn::<
                        dyn ::ferroui_controls_opengl::composition::ICompositionGlTexture,
                    >(result));
                    Ok(())
                })?;
                Ok(())
            })?;
            Ok(())
        })
    }

    /// Calls `ICompositionGlContext::gl_context`. UI thread only.
    #[no_mangle]
    pub unsafe extern "C" fn ferro_i_composition_gl_context_gl_context(
        this: FerroHandle,
        out: *mut FerroHandle,
    ) -> FerroStatus {
        shim::run(|| {
            let out = unsafe { shim::out(out) }?;
            shim::ui()?;
            ::ferroui_capi_base::opaque::with_dyn::<
                dyn ::ferroui_controls_opengl::composition::ICompositionGlContext,
                _,
            >(this, |receiver| {
                let result = receiver.gl_context();
                out.set(::ferroui_capi_base::opaque::insert_rc_dyn::<
                    dyn ::ferroui_opengl::IGlContext,
                >(result));
                Ok(())
            })?;
            Ok(())
        })
    }

    /// Calls `ICompositionGlContext::is_valid_for_interop`. UI thread only.
    #[no_mangle]
    pub unsafe extern "C" fn ferro_i_composition_gl_context_is_valid_for_interop(
        this: FerroHandle,
        out: *mut bool,
    ) -> FerroStatus {
        shim::run(|| {
            let out = unsafe { shim::out(out) }?;
            shim::ui()?;
            ::ferroui_capi_base::opaque::with_dyn::<
                dyn ::ferroui_controls_opengl::composition::ICompositionGlContext,
                _,
            >(this, |receiver| {
                out.set(receiver.is_valid_for_interop());
                Ok(())
            })?;
            Ok(())
        })
    }

    /// Calls `ICompositionGlContext::try_create_texture`. UI thread only.
    #[no_mangle]
    pub unsafe extern "C" fn ferro_i_composition_gl_context_try_create_texture(
        this: FerroHandle,
        surface: FerroHandle,
        size: ::ferroui_capi_base::FerroBasePixelSize,
        out: *mut FerroHandle,
    ) -> FerroStatus {
        shim::run(|| {
            let out = unsafe { shim::out(out) }?;
            shim::ui()?;
            ::ferroui_capi_base::opaque::with_dyn::<
                dyn ::ferroui_controls_opengl::composition::ICompositionGlContext,
                _,
            >(this, |receiver| {
                ::ferroui_capi_base::opaque::with::<
                    ::ferroui_base::rendering::composition::CompositionDrawingSurface,
                    _,
                >(surface, |surface| {
                    let result = match receiver.try_create_texture(surface, size.into_rust()?) {
                        Ok(result) => result,
                        Err(error) => return Err(shim::failed_display(&error)),
                    };
                    out.set(::ferroui_capi_base::opaque::insert_rc_dyn::<
                        dyn ::ferroui_controls_opengl::composition::ICompositionGlTexture,
                    >(result));
                    Ok(())
                })?;
                Ok(())
            })?;
            Ok(())
        })
    }

    /// Calls `ICompositionGlTexture::begin_draw`. UI thread only.
    #[no_mangle]
    pub unsafe extern "C" fn ferro_i_composition_gl_texture_begin_draw(
        this: FerroHandle,
        out: *mut FerroHandle,
    ) -> FerroStatus {
        shim::run(|| {
            let out = unsafe { shim::out(out) }?;
            shim::ui()?;
            ::ferroui_capi_base::opaque::with_dyn::<
                dyn ::ferroui_controls_opengl::composition::ICompositionGlTexture,
                _,
            >(this, |receiver| {
                let result = receiver.begin_draw();
                out.set(::ferroui_capi_base::opaque::insert_rc_dyn::<
                    dyn ::ferroui_controls_opengl::composition::ICompositionGlTextureLease,
                >(result));
                Ok(())
            })?;
            Ok(())
        })
    }

    /// Calls `ICompositionGlTexture::is_ready_for_draw`. UI thread only.
    #[no_mangle]
    pub unsafe extern "C" fn ferro_i_composition_gl_texture_is_ready_for_draw(
        this: FerroHandle,
        out: *mut bool,
    ) -> FerroStatus {
        shim::run(|| {
            let out = unsafe { shim::out(out) }?;
            shim::ui()?;
            ::ferroui_capi_base::opaque::with_dyn::<
                dyn ::ferroui_controls_opengl::composition::ICompositionGlTexture,
                _,
            >(this, |receiver| {
                out.set(receiver.is_ready_for_draw());
                Ok(())
            })?;
            Ok(())
        })
    }

    /// Calls `ICompositionGlTextureLease::texture_info`. UI thread only.
    #[no_mangle]
    pub unsafe extern "C" fn ferro_i_composition_gl_texture_lease_texture_info(
        this: FerroHandle,
        out: *mut FerroOpenglCompositionGlTextureInfo,
    ) -> FerroStatus {
        shim::run(|| {
            let out = unsafe { shim::out(out) }?;
            shim::ui()?;
            ::ferroui_capi_base::opaque::with_dyn::<
                dyn ::ferroui_controls_opengl::composition::ICompositionGlTextureLease,
                _,
            >(this, |receiver| {
                let result = receiver.texture_info();
                out.set(FerroOpenglCompositionGlTextureInfo::from_rust(&result));
                Ok(())
            })?;
            Ok(())
        })
    }

    /// Calls `ICompositionGlTexture::size`. UI thread only.
    #[no_mangle]
    pub unsafe extern "C" fn ferro_i_composition_gl_texture_size(
        this: FerroHandle,
        out: *mut ::ferroui_capi_base::FerroBasePixelSize,
    ) -> FerroStatus {
        shim::run(|| {
            let out = unsafe { shim::out(out) }?;
            shim::ui()?;
            ::ferroui_capi_base::opaque::with_dyn::<
                dyn ::ferroui_controls_opengl::composition::ICompositionGlTexture,
                _,
            >(this, |receiver| {
                let result = receiver.size();
                out.set(::ferroui_capi_base::FerroBasePixelSize::from_rust(&result));
                Ok(())
            })?;
            Ok(())
        })
    }

    /// Calls `ICompositionGlTexture::try_begin_draw`. UI thread only.
    #[no_mangle]
    pub unsafe extern "C" fn ferro_i_composition_gl_texture_try_begin_draw(
        this: FerroHandle,
        out: *mut FerroHandle,
    ) -> FerroStatus {
        shim::run(|| {
            let out = unsafe { shim::out(out) }?;
            shim::ui()?;
            ::ferroui_capi_base::opaque::with_dyn::<
                dyn ::ferroui_controls_opengl::composition::ICompositionGlTexture,
                _,
            >(this, |receiver| {
                let result = match receiver.try_begin_draw() {
                    Ok(result) => result,
                    Err(error) => return Err(shim::failed_display(&error)),
                };
                out.set(::ferroui_capi_base::opaque::insert_rc_dyn::<
                    dyn ::ferroui_controls_opengl::composition::ICompositionGlTextureLease,
                >(result));
                Ok(())
            })?;
            Ok(())
        })
    }

    /// Calls `OpenGlControlBase::gl_version`. UI thread only.
    #[no_mangle]
    pub unsafe extern "C" fn ferro_open_gl_control_base_gl_version(
        object: FerroHandle,
        out: *mut FerroHandle,
    ) -> FerroStatus {
        shim::run(|| {
            let out = unsafe { shim::out(out) }?;
            let receiver =
                shim::object::<::ferroui_controls_opengl::controls::OpenGlControlBase>(object)?;
            let result = ::ferroui_controls_opengl::controls::OpenGlControlBase::gl_version(&receiver);
            out.set(::ferroui_capi_base::opaque::optional_insert_value::<
                ::ferroui_opengl::GlVersion,
            >(result));
            Ok(())
        })
    }

    /// Calls `OpenGlControlBase::gl_version` by value. UI thread only.
    #[no_mangle]
    pub unsafe extern "C" fn ferro_open_gl_control_base_gl_version_by_value(
        object: FerroHandle,
        out: *mut crate::opengl::FerroOpenglGlVersion,
        present: *mut bool,
    ) -> FerroStatus {
        shim::run(|| {
            let out = unsafe { shim::out(out) }?;
            let present = unsafe { shim::out(present) }?;
            let receiver =
                shim::object::<::ferroui_controls_opengl::controls::OpenGlControlBase>(object)?;
            let result = ::ferroui_controls_opengl::controls::OpenGlControlBase::gl_version(&receiver);
            match result {
                Some(result) => {
                    present.set(true);
                    out.set(crate::opengl::FerroOpenglGlVersion::from_rust(&result));
                }
                None => present.set(false),
            }
            Ok(())
        })
    }

    /// Calls `OpenGlControlBase::request_next_frame_rendering`. UI thread only.
    #[no_mangle]
    pub extern "C" fn ferro_open_gl_control_base_request_next_frame_rendering(
        object: FerroHandle,
    ) -> FerroStatus {
        shim::run(|| {
            let receiver =
                shim::object::<::ferroui_controls_opengl::controls::OpenGlControlBase>(object)?;
            ::ferroui_controls_opengl::controls::OpenGlControlBase::request_next_frame_rendering(
                &receiver,
            );
            Ok(())
        })
    }

    /// Calls `ferroui_controls_opengl::register_types`. UI thread only.
    #[no_mangle]
    pub extern "C" fn ferro_opengl_register_types() -> FerroStatus {
        shim::run(|| {
            shim::ui()?;
            ::ferroui_controls_opengl::register_types();
            Ok(())
        })
    }
}

#[cfg(all(feature = "quartz", target_os = "macos"))]
pub mod quartz {
    use ferroui_capi::shim::{self, FerroHandle, FerroStatus};
    use ferroui_platform_integration::QuartzApplicationExtensions;

    /// Calls `QuartzApplicationExtensions::use_quartz`. UI thread only.
    #[no_mangle]
    pub unsafe extern "C" fn ferro_quartz_application_extensions_use_quartz(
        this: FerroHandle,
        out: *mut FerroHandle,
    ) -> FerroStatus {
        shim::run(|| {
            let out = unsafe { shim::out(out) }?;
            shim::ui()?;
            let result = match ::ferroui_capi_base::opaque::with::<::ferroui_controls::AppBuilder, _>(
                this,
                |builder| Ok(QuartzApplicationExtensions::use_quartz(builder)),
            ) {
                Ok(result) => result,
                Err(_) => ::ferroui_capi_base::opaque::with_dyn::<dyn QuartzApplicationExtensions, _>(
                    this,
                    |receiver| Ok(QuartzApplicationExtensions::use_quartz(receiver)),
                )?,
            };
            out.set(::ferroui_capi_base::opaque::insert::<::ferroui_controls::AppBuilder>(result));
            Ok(())
        })
    }
}

#[cfg(feature = "skia")]
pub mod skia {
    use ferroui_capi::shim::{self, FerroHandle, FerroStatus};
    use ferroui_platform_integration::SkiaApplicationExtensions;

    /// Calls `SkiaApplicationExtensions::use_skia`. UI thread only.
    #[no_mangle]
    pub unsafe extern "C" fn ferro_skia_application_extensions_use_skia(
        this: FerroHandle,
        out: *mut FerroHandle,
    ) -> FerroStatus {
        shim::run(|| {
            let out = unsafe { shim::out(out) }?;
            shim::ui()?;
            let result = match ::ferroui_capi_base::opaque::with::<::ferroui_controls::AppBuilder, _>(
                this,
                |builder| Ok(SkiaApplicationExtensions::use_skia(builder)),
            ) {
                Ok(result) => result,
                Err(_) => ::ferroui_capi_base::opaque::with_dyn::<dyn SkiaApplicationExtensions, _>(
                    this,
                    |receiver| Ok(SkiaApplicationExtensions::use_skia(receiver)),
                )?,
            };
            out.set(::ferroui_capi_base::opaque::insert::<::ferroui_controls::AppBuilder>(result));
            Ok(())
        })
    }
}

#[cfg(feature = "vello")]
pub mod vello {
    use ferroui_capi::shim::{self, FerroHandle, FerroStatus};
    use ferroui_platform_integration::VelloApplicationExtensions;

    /// Calls `VelloApplicationExtensions::use_vello`. UI thread only.
    #[no_mangle]
    pub unsafe extern "C" fn ferro_vello_application_extensions_use_vello(
        this: FerroHandle,
        out: *mut FerroHandle,
    ) -> FerroStatus {
        shim::run(|| {
            let out = unsafe { shim::out(out) }?;
            shim::ui()?;
            let result = match ::ferroui_capi_base::opaque::with::<::ferroui_controls::AppBuilder, _>(
                this,
                |builder| Ok(VelloApplicationExtensions::use_vello(builder)),
            ) {
                Ok(result) => result,
                Err(_) => ::ferroui_capi_base::opaque::with_dyn::<dyn VelloApplicationExtensions, _>(
                    this,
                    |receiver| Ok(VelloApplicationExtensions::use_vello(receiver)),
                )?,
            };
            out.set(::ferroui_capi_base::opaque::insert::<::ferroui_controls::AppBuilder>(result));
            Ok(())
        })
    }
}

#[cfg(all(feature = "wayland", target_os = "linux"))]
pub mod wayland {
    use ferroui_capi::shim::{self, FerroHandle, FerroStatus};
    use ferroui_platform_integration::FerroWaylandPlatformExtensions;

    /// Calls `FerroWaylandPlatformExtensions::use_wayland`. UI thread only.
    #[no_mangle]
    pub unsafe extern "C" fn ferro_ferro_wayland_platform_extensions_use_wayland(
        this: FerroHandle,
        out: *mut FerroHandle,
    ) -> FerroStatus {
        shim::run(|| {
            let out = unsafe { shim::out(out) }?;
            shim::ui()?;
            let result = match ::ferroui_capi_base::opaque::with::<::ferroui_controls::AppBuilder, _>(
                this,
                |builder| Ok(FerroWaylandPlatformExtensions::use_wayland(builder)),
            ) {
                Ok(result) => result,
                Err(_) => ::ferroui_capi_base::opaque::with_dyn::<dyn FerroWaylandPlatformExtensions, _>(
                    this,
                    |receiver| Ok(FerroWaylandPlatformExtensions::use_wayland(receiver)),
                )?,
            };
            out.set(::ferroui_capi_base::opaque::insert::<::ferroui_controls::AppBuilder>(result));
            Ok(())
        })
    }

    /// Calls `FerroWaylandPlatformExtensions::use_wayland_with_fallback`. UI thread only.
    #[no_mangle]
    pub unsafe extern "C" fn ferro_ferro_wayland_platform_extensions_use_wayland_with_fallback(
        this: FerroHandle,
        out: *mut FerroHandle,
    ) -> FerroStatus {
        shim::run(|| {
            let out = unsafe { shim::out(out) }?;
            shim::ui()?;
            let result = match ::ferroui_capi_base::opaque::with::<::ferroui_controls::AppBuilder, _>(
                this,
                |builder| Ok(FerroWaylandPlatformExtensions::use_wayland_with_fallback(builder)),
            ) {
                Ok(result) => result,
                Err(_) => ::ferroui_capi_base::opaque::with_dyn::<dyn FerroWaylandPlatformExtensions, _>(
                    this,
                    |receiver| Ok(FerroWaylandPlatformExtensions::use_wayland_with_fallback(receiver)),
                )?,
            };
            out.set(::ferroui_capi_base::opaque::insert::<::ferroui_controls::AppBuilder>(result));
            Ok(())
        })
    }
}

#[cfg(all(feature = "win32", windows))]
pub mod win32 {
    use ferroui_capi::shim::{self, FerroHandle, FerroStatus};

    /// Resolves the `IInputRoot` associated with a `SwapChainTopLevelImpl`. Any thread.
    #[no_mangle]
    pub unsafe extern "C" fn ferro_swap_chain_top_level_impl_input_root(
        this: FerroHandle,
        out: *mut FerroHandle,
    ) -> FerroStatus {
        shim::run(|| {
            let out = unsafe { shim::out(out) }?;
            ::ferroui_capi_base::opaque::with::<::ferroui_win32::SwapChainTopLevelImpl, _>(
                this,
                |receiver| {
                    let result = ::ferroui_controls::TopLevel::from_platform_impl(receiver)
                        .map(|tl| tl.input_root());
                    out.set(::ferroui_capi_base::opaque::optional_insert_rc_dyn::<
                        dyn ::ferroui_base::input::IInputRoot,
                    >(result));
                    Ok(())
                },
            )?;
            Ok(())
        })
    }
}
