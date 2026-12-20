//! Collections of fonts of .NET: each is one of FerroUI, which matches the families and reads the files.

use crate::managed_media::{guarded, slice};
use ferroui_base::media::fonts::{FontCollectionBase, FontCollectionBaseImpl, FontCollectionKey, IFontCollection, IFontCollectionBase};
use ferroui_base::media::{FontFamily, GlyphTypeface};
use ferroui_base::utilities::{Locale, UriRef};
use ferroui_capi::{FerroHandle, FerroStatus, FERRO_BAD_HANDLE, FERRO_OK};
use ferroui_capi_base::{opaque, FerroBaseFontCollectionKey};
use std::ffi::c_void;
use std::rc::Rc;

/// Finds the typeface for a character in a collection of an application, by its weak handle: the code point, the style, the weight and the
/// stretch, the name of the family and the culture, both null for none. The handle of the typeface, 0 for none.
type Match = unsafe extern "C" fn(*mut c_void, i32, *const i32, *const u8, i64, *const u8, i64) -> u64;

struct ManagedFontCollection {
    base: FontCollectionBase,
    key: url::Url,
    /// The object of .NET that finds typefaces itself, where its class does.
    own: Option<(usize, Match)>,
}

impl FontCollectionBaseImpl for ManagedFontCollection {
    fn base(this: &Self) -> &FontCollectionBase {
        &this.base
    }

    fn key(this: &Self) -> url::Url {
        this.key.clone()
    }

    fn try_match_character_from_platform(
        this: &Self, codepoint: i32, key: FontCollectionKey, family_name: Option<&str>, culture: Option<&Locale>,
    ) -> Option<Rc<GlyphTypeface>> {
        let (own, find) = this.own?;
        let key = FerroBaseFontCollectionKey::from_rust(&key);
        let culture = culture.map(ToString::to_string);
        let text = |text: Option<&str>| text.map_or((std::ptr::null(), 0), |text| (text.as_ptr(), text.len() as i64));
        let ((family, family_length), (name, name_length)) = (text(family_name), text(culture.as_deref()));
        // SAFETY: .NET gave the function and the handle; the rest lives through the call.
        let found = unsafe { find(own as *mut c_void, codepoint, std::ptr::addr_of!(key).cast(), family, family_length, name, name_length) };
        opaque::get_rc::<GlyphTypeface>(found).ok()
    }
}

/// Makes a collection of fonts with a key (`fonts:App`). The handle of it as a collection that is asked, and in `filled` as one
/// fonts are added to; `0` for a key that is no address. `own` is the weak handle of an object whose class finds typefaces for
/// characters itself, with `find`, else null. UI thread only.
///
/// # Safety
/// `key` has `length` bytes, and `filled` is writable.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_font_collection(key: *const u8, length: i64, filled: *mut FerroHandle, own: *mut c_void, find: unsafe extern "C" fn(*mut c_void, i32, *const i32, *const u8, i64, *const u8, i64) -> u64) -> FerroHandle {
    // SAFETY: as the caller says.
    let key = std::str::from_utf8(unsafe { slice(key, length) }).ok().and_then(|key| UriRef::parse_absolute(key).ok());
    let Some(key) = key else {
        return 0;
    };
    guarded(0, || {
        let made = Rc::new(ManagedFontCollection { base: FontCollectionBase::new(), key, own: (!own.is_null()).then_some((own as usize, find)) });
        // SAFETY: as the caller says.
        unsafe { filled.write(opaque::insert_rc_dyn::<dyn IFontCollectionBase>(made.clone())) };
        opaque::insert_rc_dyn::<dyn IFontCollection>(made)
    })
}

/// Adds the font of a file to a collection. The handle of its typeface, or `0` where the file has none. UI thread only.
///
/// # Safety
/// `bytes` has `length` bytes.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_font_add(collection: FerroHandle, bytes: *const u8, length: i64) -> FerroHandle {
    // SAFETY: as the caller says.
    let mut file = unsafe { slice(bytes, length) };
    guarded(0, || {
        opaque::with_dyn::<dyn IFontCollectionBase, _>(collection, |collection| {
            let added = FontCollectionBase::try_add_glyph_typeface_from_stream(collection, &mut file);
            Ok(opaque::optional_insert_rc::<GlyphTypeface>(added))
        })
        .unwrap_or(0)
    })
}

/// Finds the typeface that is nearest to a key among some, each with the key it is known by (three numbers: its style, its weight and its
/// stretch) and its handle, 0 for none: its place, -1 for none. UI thread only.
///
/// # Safety
/// `keys` has three numbers for each of the `count` typefaces, and `wanted` three.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_font_nearest(keys: *const i32, typefaces: *const FerroHandle, count: i64, wanted: *const i32) -> i64 {
    // SAFETY: the caller's; a key is three numbers.
    let (keys, typefaces, wanted) = unsafe { (slice(keys.cast::<FerroBaseFontCollectionKey>(), count), slice(typefaces, count), &*wanted.cast::<FerroBaseFontCollectionKey>()) };
    let Ok(wanted) = wanted.into_rust() else { return -1 };
    let typefaces: Vec<_> = typefaces.iter().map(|typeface| opaque::get_rc::<GlyphTypeface>(*typeface).ok()).collect();
    let known = keys.iter().zip(&typefaces).filter_map(|(key, typeface)| Some((key.into_rust().ok()?, typeface.clone()))).collect();
    let found = guarded(None, || FontCollectionBase::try_get_nearest_match_in(&known, wanted));
    found.and_then(|found| typefaces.iter().position(|typeface| typeface.as_ref().is_some_and(|typeface| Rc::ptr_eq(typeface, &found)))).map_or(-1, |at| at as i64)
}

/// Names a family among those of a collection. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_font_family_add(collection: FerroHandle, family: FerroHandle) -> FerroStatus {
    let Ok(family) = opaque::clone_value::<FontFamily>(family) else {
        return FERRO_BAD_HANDLE;
    };
    let added = opaque::with_dyn::<dyn IFontCollectionBase, _>(collection, |collection| {
        collection.base().add_font_family(family);
        Ok(())
    });
    if added.is_ok() { FERRO_OK } else { FERRO_BAD_HANDLE }
}
