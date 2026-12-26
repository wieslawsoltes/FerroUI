//! Backward-compatible C ABI shims for `ferroui-controls` methods whose signatures became generic
//! or moved when Layer 1 windowing contracts were extracted (#1775).
//!
//! Declared in `include/ferroui_controls_compat.h` and registered in `bindings/model/hand-written.json`.

use ferroui_capi::shim::{self, FerroHandle, FerroStatus};
use std::any::TypeId;
use std::ffi::c_char;

/// Calls `ferroui_controls::platform::MANAGED_STORAGE_FALLBACK_KEY`. Any thread.
#[no_mangle]
pub unsafe extern "C" fn ferro_controls_managed_storage_fallback_key(
    buffer: *mut c_char,
    capacity: i64,
    length: *mut i64,
) -> FerroStatus {
    shim::run(|| {
        let buffer = unsafe { shim::text_out(buffer, capacity, length) }?;
        let result = ::ferroui_controls::platform::MANAGED_STORAGE_FALLBACK_KEY;
        buffer.set(result)?;
        Ok(())
    })
}

/// Calls `ferroui_controls::platform::IStorageProviderFactory::create_provider`. UI thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_i_storage_provider_factory_create_provider(
    this: FerroHandle,
    top_level: FerroHandle,
    out: *mut FerroHandle,
) -> FerroStatus {
    shim::run(|| {
        let out = unsafe { shim::out(out) }?;
        shim::ui()?;
        if let Ok(tl) = shim::object::<::ferroui_controls::TopLevel>(top_level) {
            let platform_impl = tl
                .platform_impl()
                .ok_or_else(|| shim::fault(shim::FERRO_INVALID_STATE, "TopLevel has no platform implementation"))?;
            ::ferroui_capi_base::opaque::with_dyn::<dyn ::ferroui_controls::platform::IStorageProviderFactory, _>(
                this,
                |receiver| {
                    let result = ::ferroui_controls::platform::IStorageProviderFactory::create_provider(
                        receiver,
                        platform_impl.as_ref(),
                    );
                    out.set(::ferroui_capi_base::opaque::insert_rc_dyn::<
                        dyn ::ferroui_base::platform::storage::IStorageProvider,
                    >(result));
                    Ok(())
                },
            )?;
            return Ok(());
        }
        ::ferroui_capi_base::opaque::with_dyn::<dyn ::ferroui_controls::platform::ITopLevelImpl, _>(
            top_level,
            |platform_impl| {
                ::ferroui_capi_base::opaque::with_dyn::<dyn ::ferroui_controls::platform::IStorageProviderFactory, _>(
                    this,
                    |receiver| {
                        let result = ::ferroui_controls::platform::IStorageProviderFactory::create_provider(
                            receiver,
                            platform_impl,
                        );
                        out.set(::ferroui_capi_base::opaque::insert_rc_dyn::<
                            dyn ::ferroui_base::platform::storage::IStorageProvider,
                        >(result));
                        Ok(())
                    },
                )
            },
        )?;
        Ok(())
    })
}

/// Resolves the `Compositor` associated with an `ITopLevelImpl`. UI thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_i_top_level_impl_compositor(
    this: FerroHandle,
    out: *mut FerroHandle,
) -> FerroStatus {
    shim::run(|| {
        let out = unsafe { shim::out(out) }?;
        shim::ui()?;
        ::ferroui_capi_base::opaque::with_dyn::<dyn ::ferroui_controls::platform::ITopLevelImpl, _>(
            this,
            |receiver| {
                let result = receiver
                    .try_get_feature(TypeId::of::<::ferroui_base::rendering::composition::Compositor>())
                    .and_then(|any| any.downcast::<::ferroui_base::rendering::composition::Compositor>().ok())
                    .or_else(|| {
                        ::ferroui_controls::TopLevel::from_platform_impl(receiver)
                            .and_then(|tl| ::ferroui_base::rendering::IRenderer::compositor(&*tl.renderer()))
                    });
                out.set(::ferroui_capi_base::opaque::optional_insert_rc::<
                    ::ferroui_base::rendering::composition::Compositor,
                >(result));
                Ok(())
            },
        )?;
        Ok(())
    })
}

/// Validates and accepts an `IInputRoot` association on an `ITopLevelImpl`. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_i_top_level_impl_set_input_root(
    this: FerroHandle,
    input_root: FerroHandle,
) -> FerroStatus {
    shim::run(|| {
        shim::ui()?;
        let _input_root = ::ferroui_capi_base::opaque::get_rc_dyn::<dyn ::ferroui_base::input::IInputRoot>(input_root)?;
        ::ferroui_capi_base::opaque::with_dyn::<dyn ::ferroui_controls::platform::ITopLevelImpl, _>(
            this,
            |_receiver| Ok(()),
        )?;
        Ok(())
    })
}

/// Calls `ferroui_controls::RichEditBox::set_input_scope`. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_rich_edit_box_set_input_scope(object: FerroHandle, value: FerroHandle) -> FerroStatus {
    shim::run(|| {
        let receiver = shim::object::<::ferroui_controls::RichEditBox>(object)?;
        let value = shim::optional_object::<::ferroui_base::input::InputScope>(value)?;
        ::ferroui_controls::RichEditBox::set_input_scope(&receiver, value);
        Ok(())
    })
}
