//! What an application of .NET gives with `AppBuilder.With`: the options the platforms, the renderers and the fonts of FerroUI read when they start.
//! The functions are in `given_options.rs`, which `scripts/generate_dotnet_bridge.py` writes from the table `options`.

use ferroui_base::media::{FontFallback, FontFamily};
use ferroui_base::FerroLocator;
use ferroui_capi::shim::{self, Outcome};
use ferroui_capi::{FerroHandle, FerroStatus};
use ferroui_capi_base::opaque;
use std::collections::HashMap;
use std::ffi::c_char;
use std::rc::Rc;
use std::time::Duration;

/// Has FerroUI start with options: `with` changes what they are where nobody gives any. UI thread only.
pub(crate) fn give<T: Default + 'static>(with: impl FnOnce(&mut T) -> Outcome<()>) -> FerroStatus {
    shim::run(|| {
        let mut options = T::default();
        with(&mut options)?;
        FerroLocator::current_mutable().bind_to_self(Rc::new(options));
        Ok(())
    })
}

/// What a truth value says that can be null: a negative number is none.
pub(crate) fn chosen(value: i32) -> Option<bool> {
    (value >= 0).then_some(value != 0)
}

/// The time of a `TimeSpan`, which counts 100 nanoseconds.
pub(crate) fn time(ticks: i64) -> Duration {
    Duration::from_nanos((ticks.max(0) as u64).saturating_mul(100))
}

/// The items at an address; none for null.
///
/// # Safety
/// `items` is null or has `count` items, which stay as they are for `'a`.
pub(crate) unsafe fn all<'a, T>(items: *const T, count: i32) -> Option<&'a [T]> {
    // SAFETY: the caller's.
    (!items.is_null()).then(|| unsafe { std::slice::from_raw_parts(items, count.max(0) as usize) })
}

/// A text; none for null.
///
/// # Safety
/// `text` is null or has `length` bytes of UTF-8.
pub(crate) unsafe fn text(text: *const c_char, length: i64) -> Outcome<Option<String>> {
    // SAFETY: the caller's.
    (!text.is_null())
        .then(|| unsafe { shim::text(text, length) }.map(str::to_owned))
        .transpose()
}

/// The lines of a text as texts of their own; none for null.
///
/// # Safety
/// As for [`text`].
#[allow(dead_code)] // For the platforms that have such options, as below.
pub(crate) unsafe fn texts(lines: *const c_char, length: i64) -> Outcome<Option<Vec<String>>> {
    // SAFETY: the caller's.
    Ok(unsafe { text(lines, length) }?.map(|lines| lines.lines().map(str::to_owned).collect()))
}

/// The versions of OpenGL, each four numbers: its type, the major and the minor number, and whether it is a compatibility profile.
#[cfg(feature = "opengl")]
#[allow(dead_code)]
pub(crate) fn versions(numbers: &[i32]) -> Vec<ferroui_opengl::GlVersion> {
    use ferroui_opengl::{GlProfileType, GlVersion};
    let version = |one: &[i32]| {
        let kind = if one[0] == GlProfileType::OpenGLES as i32 {
            GlProfileType::OpenGLES
        } else {
            GlProfileType::OpenGL
        };
        GlVersion::with_compatibility_profile(kind, one[1], one[2], one[3] != 0)
    };
    numbers.chunks_exact(4).map(version).collect()
}

fn family(handle: FerroHandle) -> Outcome<FontFamily> {
    opaque::clone_value(handle)
}

/// The fallbacks of the fonts, each the handle of its family and that of its range.
pub(crate) fn fallbacks(handles: &[FerroHandle]) -> Outcome<Vec<FontFallback>> {
    handles
        .chunks_exact(2)
        .map(|one| {
            Ok(FontFallback {
                font_family: family(one[0])?,
                unicode_range: opaque::clone_value(one[1])?,
            })
        })
        .collect()
}

/// The families that stand for names, which are lines in the order of the handles.
pub(crate) fn mappings(
    names: &str,
    families: &[FerroHandle],
) -> Outcome<HashMap<String, FontFamily>> {
    names
        .lines()
        .zip(families)
        .map(|(name, &handle)| Ok((name.to_owned(), family(handle)?)))
        .collect()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::given_options::*;
    use ferroui_base::media::{FontManagerOptions, UnicodeRange};
    use ferroui_base::rendering::composition::CompositionOptions;
    use ferroui_base::threading::DispatcherOptions;
    use ferroui_base::LocatorExtensions;
    use ferroui_capi::{ferro_init, FERRO_OK};

    /// On the UI thread, where the test of the library calls it.
    pub(crate) fn options_of_net_are_what_ferroui_starts_with() {
        let _scope = FerroLocator::enter_scope();
        assert_eq!(ferro_init(), FERRO_OK);
        let options = FerroLocator::current;

        assert_eq!(
            ferro_avalonia_composition_options(-1, 4, f64::NAN, 1),
            FERRO_OK
        );
        let given = options().get_service::<CompositionOptions>().unwrap();
        assert_eq!(
            *given,
            CompositionOptions {
                max_dirty_rects: Some(4),
                use_save_layer_root_clip: Some(true),
                ..Default::default()
            }
        );
        assert_eq!(ferro_avalonia_dispatcher_options(5_000_000), FERRO_OK);
        assert_eq!(
            options()
                .get_service::<DispatcherOptions>()
                .unwrap()
                .input_starvation_timeout,
            Duration::from_millis(500)
        );

        let family = FontFamily::new("Known");
        let range = UnicodeRange::parse("U+0370-03FF").unwrap();
        let handles = [
            opaque::insert(family.clone()),
            opaque::insert(range.clone()),
        ];
        let (name, names) = ("Own", "Named\nOther");
        // SAFETY: each address has as many items as the number after it says.
        let given = unsafe {
            let of = |text: &str| (text.as_ptr().cast::<c_char>(), text.len() as i64);
            let twice = [handles[0], handles[0]];
            ferro_avalonia_font_manager_options(
                of(name).0,
                of(name).1,
                handles.as_ptr(),
                2,
                twice.as_ptr(),
                2,
                of(names).0,
                of(names).1,
            )
        };
        assert_eq!(given, FERRO_OK);
        let given = options().get_service::<FontManagerOptions>().unwrap();
        assert_eq!(given.default_family_name.as_deref(), Some("Own"));
        assert_eq!(
            given.font_fallbacks,
            Some(vec![FontFallback {
                font_family: family.clone(),
                unicode_range: range
            }])
        );
        assert_eq!(
            given.font_family_mappings,
            Some(HashMap::from([
                ("Named".to_owned(), family.clone()),
                ("Other".to_owned(), family)
            ]))
        );

        // SAFETY: null is nothing.
        let nothing = unsafe {
            ferro_avalonia_font_manager_options(
                std::ptr::null(),
                0,
                std::ptr::null(),
                0,
                std::ptr::null(),
                0,
                std::ptr::null(),
                0,
            )
        };
        assert_eq!(nothing, FERRO_OK);
        let given = options().get_service::<FontManagerOptions>().unwrap();
        assert!(
            given.default_family_name.is_none()
                && given.font_fallbacks.is_none()
                && given.font_family_mappings.is_none()
        );
    }
}
