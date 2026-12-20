//! Collections of fonts of .NET: each is one of FerroUI, which matches the families and reads the files.

use crate::managed_media::{guarded, slice};
use ferroui_base::media::fonts::{FontCollectionBase, FontCollectionBaseImpl, IFontCollection, IFontCollectionBase};
use ferroui_base::media::{FontFamily, GlyphTypeface};
use ferroui_base::utilities::UriRef;
use ferroui_capi::{FerroHandle, FerroStatus, FERRO_BAD_HANDLE, FERRO_OK};
use ferroui_capi_base::opaque;
use std::rc::Rc;

struct ManagedFontCollection {
    base: FontCollectionBase,
    key: url::Url,
}

impl FontCollectionBaseImpl for ManagedFontCollection {
    fn base(this: &Self) -> &FontCollectionBase {
        &this.base
    }

    fn key(this: &Self) -> url::Url {
        this.key.clone()
    }
}

/// Makes a collection of fonts with a key (`fonts:App`). The handle of it as a collection that is asked, and in `filled` as one
/// fonts are added to; `0` for a key that is no address. UI thread only.
///
/// # Safety
/// `key` has `length` bytes, and `filled` is writable.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_font_collection(key: *const u8, length: i64, filled: *mut FerroHandle) -> FerroHandle {
    // SAFETY: as the caller says.
    let key = std::str::from_utf8(unsafe { slice(key, length) }).ok().and_then(|key| UriRef::parse_absolute(key).ok());
    let Some(key) = key else {
        return 0;
    };
    guarded(0, || {
        let made = Rc::new(ManagedFontCollection { base: FontCollectionBase::new(), key });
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
