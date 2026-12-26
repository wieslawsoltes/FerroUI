//! Backward-compatible C ABI shims for `ferroui-base` methods whose signatures became generic
//! or moved to extension traits when Layer 0-1 contract crates were extracted (#1775).
//!
//! Declared in `include/ferroui_base_compat.h` and registered in `bindings/model/hand-written.json`.

use ferroui_capi::shim::{self, FerroHandle, FerroStatus};

/// Calls `ferroui_base::media::effects::EffectImage::new` on a `dyn IBitmap` handle. Any thread.
#[no_mangle]
pub unsafe extern "C" fn ferro_effect_image_new(bitmap: FerroHandle, out: *mut FerroHandle) -> FerroStatus {
    shim::run(|| {
        let out = unsafe { shim::out(out) }?;
        crate::opaque::with_dyn::<dyn ::ferroui_base::media::imaging::IBitmap, _>(bitmap, |bitmap| {
            let result = ::ferroui_base::media::effects::EffectImage::new(bitmap);
            out.set(crate::opaque::insert::<::ferroui_base::media::effects::EffectImage>(result));
            Ok(())
        })?;
        Ok(())
    })
}

/// Calls `ferroui_base::media::GlyphRunGeometryExt::build_geometry` on an opaque `GlyphRun` handle. Any thread.
#[no_mangle]
pub unsafe extern "C" fn ferro_glyph_run_build_geometry(this: FerroHandle, out: *mut FerroHandle) -> FerroStatus {
    shim::run(|| {
        let out = unsafe { shim::out(out) }?;
        crate::opaque::with::<::ferroui_base::media::GlyphRun, _>(this, |receiver| {
            let result = ::ferroui_base::media::GlyphRunGeometryExt::build_geometry(receiver);
            out.set(shim::handle(&result)?);
            Ok(())
        })?;
        Ok(())
    })
}

/// Calls `ferroui_base::media::GlyphRunGeometryExt::try_build_geometry` on an opaque `GlyphRun` handle. Any thread.
#[no_mangle]
pub unsafe extern "C" fn ferro_glyph_run_try_build_geometry(this: FerroHandle, out: *mut FerroHandle) -> FerroStatus {
    shim::run(|| {
        let out = unsafe { shim::out(out) }?;
        crate::opaque::with::<::ferroui_base::media::GlyphRun, _>(this, |receiver| {
            let result = ::ferroui_base::media::GlyphRunGeometryExt::try_build_geometry(receiver);
            out.set(shim::optional_handle(result.as_ref())?);
            Ok(())
        })?;
        Ok(())
    })
}

/// Calls `ferroui_base::media::ISceneBrush::scene_visual` on an opaque `dyn ISceneBrush` handle. UI thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_i_scene_brush_scene_visual(this: FerroHandle, out: *mut FerroHandle) -> FerroStatus {
    shim::run(|| {
        let out = unsafe { shim::out(out) }?;
        shim::ui()?;
        crate::opaque::with_dyn::<dyn ::ferroui_base::media::ISceneBrush, _>(this, |receiver| {
            let result = ::ferroui_base::media::SceneBrushExt::scene_visual(receiver);
            out.set(shim::optional_handle(result.as_ref())?);
            Ok(())
        })?;
        Ok(())
    })
}

/// Calls `ferroui_base::media::immutable::ImmutableConicGradientBrush::from_brush`. Any thread.
#[no_mangle]
pub unsafe extern "C" fn ferro_immutable_conic_gradient_brush_from_brush(
    source: FerroHandle,
    out: *mut FerroHandle,
) -> FerroStatus {
    shim::run(|| {
        let out = unsafe { shim::out(out) }?;
        let source = shim::object::<::ferroui_base::media::ConicGradientBrush>(source)?;
        let result = ::ferroui_base::media::immutable::ImmutableConicGradientBrush::from_brush(&*source);
        out.set(crate::opaque::insert::<::ferroui_base::media::immutable::ImmutableConicGradientBrush>(result));
        Ok(())
    })
}

/// Calls `ferroui_base::media::immutable::ImmutableGradientBrush::from_brush`. Any thread.
#[no_mangle]
pub unsafe extern "C" fn ferro_immutable_gradient_brush_from_brush(
    source: FerroHandle,
    out: *mut FerroHandle,
) -> FerroStatus {
    shim::run(|| {
        let out = unsafe { shim::out(out) }?;
        let source = shim::object::<::ferroui_base::media::GradientBrush>(source)?;
        let result = ::ferroui_base::media::immutable::ImmutableGradientBrush::from_brush(&*source);
        out.set(crate::opaque::insert::<::ferroui_base::media::immutable::ImmutableGradientBrush>(result));
        Ok(())
    })
}

/// Calls `ferroui_base::media::immutable::ImmutableLinearGradientBrush::from_brush`. Any thread.
#[no_mangle]
pub unsafe extern "C" fn ferro_immutable_linear_gradient_brush_from_brush(
    source: FerroHandle,
    out: *mut FerroHandle,
) -> FerroStatus {
    shim::run(|| {
        let out = unsafe { shim::out(out) }?;
        let source = shim::object::<::ferroui_base::media::LinearGradientBrush>(source)?;
        let result = ::ferroui_base::media::immutable::ImmutableLinearGradientBrush::from_brush(&*source);
        out.set(crate::opaque::insert::<::ferroui_base::media::immutable::ImmutableLinearGradientBrush>(result));
        Ok(())
    })
}

/// Calls `ferroui_base::media::immutable::ImmutableRadialGradientBrush::from_brush`. Any thread.
#[no_mangle]
pub unsafe extern "C" fn ferro_immutable_radial_gradient_brush_from_brush(
    source: FerroHandle,
    out: *mut FerroHandle,
) -> FerroStatus {
    shim::run(|| {
        let out = unsafe { shim::out(out) }?;
        let source = shim::object::<::ferroui_base::media::RadialGradientBrush>(source)?;
        let result = ::ferroui_base::media::immutable::ImmutableRadialGradientBrush::from_brush(&*source);
        out.set(crate::opaque::insert::<::ferroui_base::media::immutable::ImmutableRadialGradientBrush>(result));
        Ok(())
    })
}

/// Calls `ferroui_base::input::KeyGesture::matches` on an opaque `KeyGesture` handle. Any thread.
#[no_mangle]
pub unsafe extern "C" fn ferro_key_gesture_matches(
    this: FerroHandle,
    key_event: FerroHandle,
    out: *mut bool,
) -> FerroStatus {
    shim::run(|| {
        let out = unsafe { shim::out(out) }?;
        crate::opaque::with::<::ferroui_base::input::KeyGesture, _>(this, |receiver| {
            crate::opaque::optional_with::<::ferroui_base::input::KeyEventArgs, _>(key_event, |key_event| {
                let result = ::ferroui_base::input::KeyGesture::matches(receiver, key_event);
                out.set(result);
                Ok(())
            })?;
            Ok(())
        })?;
        Ok(())
    })
}

/// Calls `ferroui_base::input::KeyGesture::matches` on a by-value `FerroBaseKeyGesture`. Any thread.
#[no_mangle]
pub unsafe extern "C" fn ferro_key_gesture_matches_by_value(
    this: *const crate::FerroBaseKeyGesture,
    key_event: FerroHandle,
    out: *mut bool,
) -> FerroStatus {
    shim::run(|| {
        let out = unsafe { shim::out(out) }?;
        let receiver = unsafe { shim::value(this) }?.into_rust()?;
        crate::opaque::optional_with::<::ferroui_base::input::KeyEventArgs, _>(key_event, |key_event| {
            let result = ::ferroui_base::input::KeyGesture::matches(&receiver, key_event);
            out.set(result);
            Ok(())
        })?;
        Ok(())
    })
}

/// Calls `ferroui_base::media::RenderOptions::get_bitmap_interpolation_mode` on a `Visual`. Any thread.
#[no_mangle]
pub unsafe extern "C" fn ferro_render_options_get_bitmap_interpolation_mode(
    visual: FerroHandle,
    out: *mut i32,
) -> FerroStatus {
    shim::run(|| {
        let out = unsafe { shim::out(out) }?;
        let visual = shim::object::<::ferroui_base::Visual>(visual)?;
        let result = ::ferroui_base::media::RenderOptions::get_bitmap_interpolation_mode(&visual);
        out.set(crate::enums::bitmap_interpolation_mode_to(result));
        Ok(())
    })
}

/// Calls `ferroui_base::media::RenderOptions::set_bitmap_interpolation_mode` on a `Visual`. Any thread.
#[no_mangle]
pub extern "C" fn ferro_render_options_set_bitmap_interpolation_mode(visual: FerroHandle, value: i32) -> FerroStatus {
    shim::run(|| {
        let visual = shim::object::<::ferroui_base::Visual>(visual)?;
        ::ferroui_base::media::RenderOptions::set_bitmap_interpolation_mode(
            &visual,
            crate::enums::bitmap_interpolation_mode_from(value)?,
        );
        Ok(())
    })
}

/// Calls `ferroui_base::media::RenderOptions::get_bitmap_blending_mode` on a `Visual`. Any thread.
#[no_mangle]
pub unsafe extern "C" fn ferro_render_options_get_bitmap_blending_mode(
    visual: FerroHandle,
    out: *mut i32,
) -> FerroStatus {
    shim::run(|| {
        let out = unsafe { shim::out(out) }?;
        let visual = shim::object::<::ferroui_base::Visual>(visual)?;
        let result = ::ferroui_base::media::RenderOptions::get_bitmap_blending_mode(&visual);
        out.set(crate::enums::bitmap_blending_mode_to(result));
        Ok(())
    })
}

/// Calls `ferroui_base::media::RenderOptions::set_bitmap_blending_mode` on a `Visual`. Any thread.
#[no_mangle]
pub extern "C" fn ferro_render_options_set_bitmap_blending_mode(visual: FerroHandle, value: i32) -> FerroStatus {
    shim::run(|| {
        let visual = shim::object::<::ferroui_base::Visual>(visual)?;
        ::ferroui_base::media::RenderOptions::set_bitmap_blending_mode(
            &visual,
            crate::enums::bitmap_blending_mode_from(value)?,
        );
        Ok(())
    })
}

/// Calls `ferroui_base::media::RenderOptions::get_edge_mode` on a `Visual`. Any thread.
#[no_mangle]
pub unsafe extern "C" fn ferro_render_options_get_edge_mode(visual: FerroHandle, out: *mut i32) -> FerroStatus {
    shim::run(|| {
        let out = unsafe { shim::out(out) }?;
        let visual = shim::object::<::ferroui_base::Visual>(visual)?;
        let result = ::ferroui_base::media::RenderOptions::get_edge_mode(&visual);
        out.set(crate::enums::edge_mode_to(result));
        Ok(())
    })
}

/// Calls `ferroui_base::media::RenderOptions::set_edge_mode` on a `Visual`. Any thread.
#[no_mangle]
pub extern "C" fn ferro_render_options_set_edge_mode(visual: FerroHandle, value: i32) -> FerroStatus {
    shim::run(|| {
        let visual = shim::object::<::ferroui_base::Visual>(visual)?;
        ::ferroui_base::media::RenderOptions::set_edge_mode(&visual, crate::enums::edge_mode_from(value)?);
        Ok(())
    })
}

/// Calls `ferroui_base::media::RenderOptions::get_text_rendering_mode` on a `Visual`. Any thread.
#[no_mangle]
pub unsafe extern "C" fn ferro_render_options_get_text_rendering_mode(
    visual: FerroHandle,
    out: *mut i32,
) -> FerroStatus {
    shim::run(|| {
        let out = unsafe { shim::out(out) }?;
        let visual = shim::object::<::ferroui_base::Visual>(visual)?;
        let result = ::ferroui_base::media::RenderOptions::get_text_rendering_mode(&visual);
        out.set(crate::enums::text_rendering_mode_to(result));
        Ok(())
    })
}

/// Calls `ferroui_base::media::RenderOptions::set_text_rendering_mode` on a `Visual`. Any thread.
#[no_mangle]
pub extern "C" fn ferro_render_options_set_text_rendering_mode(visual: FerroHandle, value: i32) -> FerroStatus {
    shim::run(|| {
        let visual = shim::object::<::ferroui_base::Visual>(visual)?;
        ::ferroui_base::media::RenderOptions::set_text_rendering_mode(
            &visual,
            crate::enums::text_rendering_mode_from(value)?,
        );
        Ok(())
    })
}

/// Calls `ferroui_base::media::RenderOptions::get_requires_full_opacity_handling` on a `Visual`. Any thread.
#[no_mangle]
pub unsafe extern "C" fn ferro_render_options_get_requires_full_opacity_handling(
    visual: FerroHandle,
    out: *mut bool,
    present: *mut bool,
) -> FerroStatus {
    shim::run(|| {
        let out = unsafe { shim::out(out) }?;
        let present = unsafe { shim::out(present) }?;
        let visual = shim::object::<::ferroui_base::Visual>(visual)?;
        let result = ::ferroui_base::media::RenderOptions::get_requires_full_opacity_handling(&visual);
        match result {
            Some(result) => {
                present.set(true);
                out.set(result);
            }
            None => present.set(false),
        }
        Ok(())
    })
}

/// Calls `ferroui_base::media::RenderOptions::set_requires_full_opacity_handling` on a `Visual`. Any thread.
#[no_mangle]
pub extern "C" fn ferro_render_options_set_requires_full_opacity_handling(
    visual: FerroHandle,
    has_value: bool,
    value: bool,
) -> FerroStatus {
    shim::run(|| {
        let visual = shim::object::<::ferroui_base::Visual>(visual)?;
        ::ferroui_base::media::RenderOptions::set_requires_full_opacity_handling(
            &visual,
            has_value.then_some(value),
        );
        Ok(())
    })
}

/// Calls `ferroui_base::media::TextOptions::get_text_options` on a `Visual`. Any thread.
#[no_mangle]
pub unsafe extern "C" fn ferro_text_options_get_text_options(
    visual: FerroHandle,
    out: *mut crate::FerroBaseTextOptions,
) -> FerroStatus {
    shim::run(|| {
        let out = unsafe { shim::out(out) }?;
        let visual = shim::object::<::ferroui_base::Visual>(visual)?;
        let result = ::ferroui_base::media::TextOptions::get_text_options(&visual);
        out.set(crate::FerroBaseTextOptions::from_rust(&result));
        Ok(())
    })
}

/// Calls `ferroui_base::media::TextOptions::set_text_options` on a `Visual`. Any thread.
#[no_mangle]
pub extern "C" fn ferro_text_options_set_text_options(
    visual: FerroHandle,
    value: crate::FerroBaseTextOptions,
) -> FerroStatus {
    shim::run(|| {
        let visual = shim::object::<::ferroui_base::Visual>(visual)?;
        ::ferroui_base::media::TextOptions::set_text_options(&visual, value.into_rust()?);
        Ok(())
    })
}

/// Calls `ferroui_base::media::TextOptions::get_text_rendering_mode` on a `Visual`. Any thread.
#[no_mangle]
pub unsafe extern "C" fn ferro_text_options_get_text_rendering_mode(
    visual: FerroHandle,
    out: *mut i32,
) -> FerroStatus {
    shim::run(|| {
        let out = unsafe { shim::out(out) }?;
        let visual = shim::object::<::ferroui_base::Visual>(visual)?;
        let result = ::ferroui_base::media::TextOptions::get_text_rendering_mode(&visual);
        out.set(crate::enums::text_rendering_mode_to(result));
        Ok(())
    })
}

/// Calls `ferroui_base::media::TextOptions::set_text_rendering_mode` on a `Visual`. Any thread.
#[no_mangle]
pub extern "C" fn ferro_text_options_set_text_rendering_mode(visual: FerroHandle, value: i32) -> FerroStatus {
    shim::run(|| {
        let visual = shim::object::<::ferroui_base::Visual>(visual)?;
        ::ferroui_base::media::TextOptions::set_text_rendering_mode(
            &visual,
            crate::enums::text_rendering_mode_from(value)?,
        );
        Ok(())
    })
}

/// Calls `ferroui_base::media::TextOptions::get_text_hinting_mode` on a `Visual`. Any thread.
#[no_mangle]
pub unsafe extern "C" fn ferro_text_options_get_text_hinting_mode(
    visual: FerroHandle,
    out: *mut i32,
) -> FerroStatus {
    shim::run(|| {
        let out = unsafe { shim::out(out) }?;
        let visual = shim::object::<::ferroui_base::Visual>(visual)?;
        let result = ::ferroui_base::media::TextOptions::get_text_hinting_mode(&visual);
        out.set(crate::enums::text_hinting_mode_to(result));
        Ok(())
    })
}

/// Calls `ferroui_base::media::TextOptions::set_text_hinting_mode` on a `Visual`. Any thread.
#[no_mangle]
pub extern "C" fn ferro_text_options_set_text_hinting_mode(visual: FerroHandle, value: i32) -> FerroStatus {
    shim::run(|| {
        let visual = shim::object::<::ferroui_base::Visual>(visual)?;
        ::ferroui_base::media::TextOptions::set_text_hinting_mode(
            &visual,
            crate::enums::text_hinting_mode_from(value)?,
        );
        Ok(())
    })
}

/// Calls `ferroui_base::media::TextOptions::get_baseline_pixel_alignment` on a `Visual`. Any thread.
#[no_mangle]
pub unsafe extern "C" fn ferro_text_options_get_baseline_pixel_alignment(
    visual: FerroHandle,
    out: *mut i32,
) -> FerroStatus {
    shim::run(|| {
        let out = unsafe { shim::out(out) }?;
        let visual = shim::object::<::ferroui_base::Visual>(visual)?;
        let result = ::ferroui_base::media::TextOptions::get_baseline_pixel_alignment(&visual);
        out.set(crate::enums::baseline_pixel_alignment_to(result));
        Ok(())
    })
}

/// Calls `ferroui_base::media::TextOptions::set_baseline_pixel_alignment` on a `Visual`. Any thread.
#[no_mangle]
pub extern "C" fn ferro_text_options_set_baseline_pixel_alignment(visual: FerroHandle, value: i32) -> FerroStatus {
    shim::run(|| {
        let visual = shim::object::<::ferroui_base::Visual>(visual)?;
        ::ferroui_base::media::TextOptions::set_baseline_pixel_alignment(
            &visual,
            crate::enums::baseline_pixel_alignment_from(value)?,
        );
        Ok(())
    })
}
