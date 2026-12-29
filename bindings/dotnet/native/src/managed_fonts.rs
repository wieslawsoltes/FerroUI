//! Fonts of .NET: its assets, which FerroUI reads the fonts of a family from, and its collections. Each collection is one of FerroUI, which
//! matches the families and reads the files.

use crate::managed::{for_call, template_numbered, ManagedTemplate};
use crate::managed_media::{guarded, slice};
use crate::managed_object::{Form, ManagedObject};
use ferroui_base::media::fonts::{FontCollectionBase, FontCollectionBaseImpl, FontCollectionKey, IFontCollection, IFontCollectionBase};
use ferroui_base::media::{FontFamily, FontManager, FontStretch, FontStyle, FontVariationSettings, FontWeight, GlyphTypeface, Typeface};
use ferroui_base::utilities::{Locale, UriRef};
use ferroui_capi::{shim, FerroHandle, FerroStatus, FERRO_BAD_HANDLE, FERRO_INVALID_ARGUMENT};
use ferroui_capi_base::{enums, opaque, FerroBaseFontCollectionKey};
use std::any::Any;
use std::cell::Cell;
use std::collections::BTreeMap;
use std::ffi::{c_char, c_void};
use std::rc::Rc;
use std::sync::{PoisonError, RwLock};

// ---- assets -------------------------------------------------------------------------------------

/// Reads an asset of .NET by its address, or with 1 lists those of a folder: .NET gives the bytes to `into`
/// ([`ferro_dotnet_asset_give`]) before it returns.
type Read = unsafe extern "C" fn(address: *const u8, length: i64, is_folder: u8, into: *mut c_void);

static READ: RwLock<Option<Read>> = RwLock::new(None);

/// Sets the function that reads the assets of .NET, which FerroUI asks for the fonts of a family from now on. Any thread: the first name of a font may be
/// given on another one than that of the interface, which calls this when it starts.
#[no_mangle]
pub extern "C" fn ferro_dotnet_assets(read: unsafe extern "C" fn(*const u8, i64, u8, *mut c_void)) {
    *READ.write().unwrap_or_else(PoisonError::into_inner) = Some(read);
    crate::changes::listen();
}

#[cfg(all(test, feature = "headless", feature = "skia"))]
pub(crate) fn clear_assets() {
    *READ.write().unwrap_or_else(PoisonError::into_inner) = None;
}

/// Gives FerroUI the bytes of an asset it asked for.
///
/// # Safety
/// `into` is what the question came with, which is not answered yet, and `bytes` has `length` bytes.
#[no_mangle]
pub unsafe extern "C" fn ferro_dotnet_asset_give(into: *mut c_void, bytes: *const u8, length: i64) {
    // SAFETY: as the caller says.
    unsafe { *into.cast::<Option<Vec<u8>>>() = Some(slice(bytes, length).to_vec()) };
}

/// An asset of .NET, or the addresses of those in a folder.
pub(crate) fn asset(uri: &url::Url, is_folder: bool) -> Option<Vec<u8>> {
    let read = (*READ.read().unwrap_or_else(PoisonError::into_inner))?;
    let mut found: Option<Vec<u8>> = None;
    // SAFETY: .NET gave the function; the address and the place for the answer live through the call.
    unsafe { read(uri.as_str().as_ptr(), uri.as_str().len() as i64, u8::from(is_folder), (&raw mut found).cast()) };
    found
}

// ---- typefaces ----------------------------------------------------------------------------------

/// A typeface as .NET has it.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct FerroTypeface {
    /// The family, `0` for the one of the application.
    pub font_family: FerroHandle,
    /// The values of the axes, `0` for those of the font.
    pub font_variations: FerroHandle,
    pub style: i32,
    pub weight: i32,
    pub stretch: i32,
}

impl FerroTypeface {
    pub(crate) fn typeface(&self) -> Typeface {
        let family = opaque::clone_value::<FontFamily>(self.font_family).unwrap_or_default();
        let (style, stretch) = (enums::font_style_from(self.style).unwrap_or(FontStyle::Normal), enums::font_stretch_from(self.stretch).unwrap_or(FontStretch::Normal));
        Typeface::with_style(family, style, FontWeight(self.weight.max(1)), stretch).with_font_variations(opaque::clone_value::<FontVariationSettings>(self.font_variations).ok())
    }
}

/// The fonts there are now: an application that starts has others. The handle. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_dotnet_font_manager() -> FerroHandle {
    guarded(0, || opaque::insert_rc::<FontManager>(FontManager::current()))
}

/// Makes a typeface of FerroUI for a call, whose handle is the caller's.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_dotnet_typeface_of(look: FerroTypeface, out: *mut FerroHandle) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        unsafe { shim::out(out) }?.set(opaque::insert(look.typeface()));
        Ok(())
    })
}

/// The glyphs of a typeface, as the font manager finds them. The handle, or `0`. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_dotnet_typeface_glyphs(look: FerroTypeface) -> FerroHandle {
    guarded(0, || opaque::optional_insert_rc::<GlyphTypeface>(FontManager::current().try_get_glyph_typeface(&look.typeface())))
}

/// Takes a typeface apart, which is released: the handles in `look` are the caller's. Whether there is one.
///
/// # Safety
/// `look` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_dotnet_typeface_take(typeface: FerroHandle, look: *mut FerroTypeface) -> bool {
    let known = opaque::with::<Typeface, _>(typeface, |known| {
        Ok(FerroTypeface {
            font_family: opaque::insert_value::<FontFamily>(known.font_family().clone()),
            font_variations: opaque::optional_insert_cloned_value::<FontVariationSettings>(known.font_variations()),
            style: enums::font_style_to(known.style()),
            weight: known.weight().0,
            stretch: enums::font_stretch_to(known.stretch()),
        })
    });
    opaque::ferro_opaque_release(typeface);
    // SAFETY: as the caller says.
    known.map(|known| unsafe { look.write(known) }).is_ok()
}

// ---- collections --------------------------------------------------------------------------------

/// The fonts of the system, as the font manager has them. The handle, or `0`. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_dotnet_system_fonts() -> FerroHandle {
    guarded(0, || opaque::insert_rc_dyn::<dyn IFontCollection>(FontManager::current().system_fonts()))
}

/// What .NET answers for a collection of fonts, which comes first in each call by its weak handle. A typeface it finds is its own handle, `0` for
/// none; the style, the weight and the stretch are their numbers, and a text that is not there is null.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct FontCalls {
    /// How many families there are.
    pub count: unsafe extern "C" fn(*mut c_void) -> i32,
    /// The family at a place, by its handle.
    pub family: unsafe extern "C" fn(*mut c_void, i32) -> FerroHandle,
    /// The typeface of a family: its name, the style, the weight and the stretch.
    pub glyphs: unsafe extern "C" fn(*mut c_void, *const u8, i64, i32, i32, i32) -> FerroHandle,
    /// The one of a family that is nearest to them.
    pub nearest: unsafe extern "C" fn(*mut c_void, *const u8, i64, i32, i32, i32) -> FerroHandle,
    /// A typeface that is made from another one, whose handle .NET gets.
    pub synthetic: unsafe extern "C" fn(*mut c_void, FerroHandle, i32, i32, i32) -> FerroHandle,
    /// The typefaces of a family, for which it calls [`ferro_dotnet_font_faces_give`] with the last value.
    pub faces: unsafe extern "C" fn(*mut c_void, *const u8, i64, *mut c_void),
    /// The typeface for a character: the code point, the three numbers, the name of a family, the culture, and the place for the answer.
    pub matches: unsafe extern "C" fn(*mut c_void, i32, i32, i32, i32, *const u8, i64, *const u8, i64, *mut FerroTypeface) -> bool,
    /// The typeface for a character no font of the collection has: the code point, the three numbers at an address, the name of a family and the culture.
    pub from_platform: unsafe extern "C" fn(*mut c_void, i32, *const i32, *const u8, i64, *const u8, i64) -> FerroHandle,
    /// Releases the collection.
    pub dispose: unsafe extern "C" fn(*mut c_void),
}

ferroui_base::ferro_thread_local! {
    static CALLS: Cell<Option<FontCalls>> = const { Cell::new(None) };
}

/// Sets what .NET answers for its collections. Once, before the first of them. UI thread only.
///
/// # Safety
/// `calls` points to a table of functions that live as long as the process.
#[no_mangle]
pub unsafe extern "C" fn ferro_dotnet_font_calls(calls: *const FontCalls) {
    // SAFETY: the caller's.
    CALLS.with(|slot| slot.set(Some(unsafe { *calls })));
}

/// Gives FerroUI the typefaces of a family it asked for.
///
/// # Safety
/// `into` is what the question came with, which is not answered yet, and `faces` has `count` typefaces, whose handles live through the call.
#[no_mangle]
pub unsafe extern "C" fn ferro_dotnet_font_faces_give(into: *mut c_void, faces: *const FerroTypeface, count: i64) {
    // SAFETY: as the caller says.
    unsafe { *into.cast::<Option<Vec<Typeface>>>() = Some(slice(faces, count).iter().map(FerroTypeface::typeface).collect()) };
}

/// A collection of .NET that answers itself: who has it knows its object, as a control does with a template.
#[derive(Clone)]
struct Own(Rc<ManagedTemplate>);

// SAFETY of all calls: .NET gave the functions, the weak handle is no other object's while this has it, and what they get lives through the call.
impl Own {
    fn ask<R>(&self, body: impl FnOnce(&FontCalls, *mut c_void) -> R) -> Option<R> {
        for_call(CALLS.with(Cell::get)).map(|calls| body(&calls, self.0.data))
    }

    fn typeface(&self, body: impl FnOnce(&FontCalls, *mut c_void) -> FerroHandle) -> Option<Rc<GlyphTypeface>> {
        opaque::get_rc::<GlyphTypeface>(self.ask(body)?).ok()
    }

    fn glyphs(&self, family_name: &str, style: FontStyle, weight: FontWeight, stretch: FontStretch) -> Option<Rc<GlyphTypeface>> {
        let (style, stretch) = (enums::font_style_to(style), enums::font_stretch_to(stretch));
        self.typeface(|calls, own| unsafe { (calls.glyphs)(own, family_name.as_ptr(), family_name.len() as i64, style, weight.0, stretch) })
    }

    fn synthetic(&self, typeface: &Rc<GlyphTypeface>, style: FontStyle, weight: FontWeight, stretch: FontStretch) -> Option<Rc<GlyphTypeface>> {
        let (style, stretch) = (enums::font_style_to(style), enums::font_stretch_to(stretch));
        self.typeface(|calls, own| unsafe { (calls.synthetic)(own, opaque::insert_rc::<GlyphTypeface>(typeface.clone()), style, weight.0, stretch) })
    }

    fn faces(&self, family_name: &str) -> Option<Vec<Typeface>> {
        let mut faces: Option<Vec<Typeface>> = None;
        self.ask(|calls, own| unsafe { (calls.faces)(own, family_name.as_ptr(), family_name.len() as i64, (&raw mut faces).cast()) });
        faces
    }

    fn matches(&self, codepoint: i32, style: FontStyle, weight: FontWeight, stretch: FontStretch, family_name: Option<&str>, culture: Option<&Locale>) -> Option<Typeface> {
        let (style, stretch, culture) = (enums::font_style_to(style), enums::font_stretch_to(stretch), culture.map(ToString::to_string));
        let ((family, family_length), (name, name_length)) = (given(family_name), given(culture.as_deref()));
        let mut found = FerroTypeface { font_family: 0, font_variations: 0, style, weight: weight.0, stretch };
        let is_found = self.ask(|calls, own| unsafe { (calls.matches)(own, codepoint, style, weight.0, stretch, family, family_length, name, name_length, &raw mut found) });
        (is_found == Some(true)).then(|| found.typeface())
    }

    fn from_platform(&self, codepoint: i32, key: FontCollectionKey, family_name: Option<&str>, culture: Option<&Locale>) -> Option<Rc<GlyphTypeface>> {
        let (key, culture) = (FerroBaseFontCollectionKey::from_rust(&key), culture.map(ToString::to_string));
        let ((family, family_length), (name, name_length)) = (given(family_name), given(culture.as_deref()));
        self.typeface(|calls, own| unsafe { (calls.from_platform)(own, codepoint, std::ptr::addr_of!(key).cast(), family, family_length, name, name_length) })
    }
}

/// A text that may not be there, as .NET gets it.
fn given(text: Option<&str>) -> (*const u8, i64) {
    text.map_or((std::ptr::null(), 0), |text| (text.as_ptr(), text.len() as i64))
}

/// The fonts of a `FontCollectionBase` of .NET. Its object has one of these, which does what the base class does, and the font manager one with the
/// same fonts, which keeps the object and asks it for the members its class can override.
struct ManagedFontCollection {
    base: Rc<FontCollectionBase>,
    key: url::Url,
    /// The object, where its class finds fonts itself.
    own: Option<Own>,
    kept: Option<ManagedObject>,
}

impl ManagedFontCollection {
    /// The object for what comes from outside the collection: what comes from the object itself is a call of its base class.
    fn asked(&self) -> Option<&Own> {
        self.own.as_ref().filter(|_| self.kept.is_some())
    }
}

impl FontCollectionBaseImpl for ManagedFontCollection {
    fn base(this: &Self) -> &FontCollectionBase {
        &this.base
    }

    fn key(this: &Self) -> url::Url {
        this.key.clone()
    }

    fn try_match_character(
        this: &Self, codepoint: i32, style: FontStyle, weight: FontWeight, stretch: FontStretch, family_name: Option<&str>, culture: Option<&Locale>,
    ) -> Option<Typeface> {
        match this.asked() {
            Some(own) => own.matches(codepoint, style, weight, stretch, family_name, culture),
            None => FontCollectionBase::try_match_character(this, codepoint, style, weight, stretch, family_name, culture),
        }
    }

    fn try_match_character_from_platform(
        this: &Self, codepoint: i32, key: FontCollectionKey, family_name: Option<&str>, culture: Option<&Locale>,
    ) -> Option<Rc<GlyphTypeface>> {
        this.own.as_ref()?.from_platform(codepoint, key, family_name, culture)
    }

    fn try_create_synthetic_glyph_typeface(
        this: &Self, glyph_typeface: &Rc<GlyphTypeface>, style: FontStyle, weight: FontWeight, stretch: FontStretch,
    ) -> Option<Rc<GlyphTypeface>> {
        match &this.own {
            Some(own) => own.synthetic(glyph_typeface, style, weight, stretch),
            None => FontCollectionBase::try_create_synthetic_glyph_typeface(this, glyph_typeface, style, weight, stretch),
        }
    }

    fn try_get_glyph_typeface(this: &Self, family_name: &str, style: FontStyle, weight: FontWeight, stretch: FontStretch) -> Option<Rc<GlyphTypeface>> {
        match this.asked() {
            Some(own) => own.glyphs(family_name, style, weight, stretch),
            None => FontCollectionBase::try_get_glyph_typeface(this, family_name, style, weight, stretch),
        }
    }

    fn try_get_family_typefaces(this: &Self, family_name: &str) -> Option<Vec<Typeface>> {
        match this.asked() {
            Some(own) => own.faces(family_name),
            None => FontCollectionBase::try_get_family_typefaces(this, family_name),
        }
    }
}

/// Makes a typeface from another one as the base class of a collection does, which .NET asks for: its own members are asked before.
pub(crate) fn synthetic(collection: &dyn IFontCollection, typeface: &Rc<GlyphTypeface>, style: FontStyle, weight: FontWeight, stretch: FontStretch) -> Option<Rc<GlyphTypeface>> {
    match collection.as_any().downcast_ref::<ManagedFontCollection>() {
        Some(collection) => FontCollectionBase::try_create_synthetic_glyph_typeface(collection, typeface, style, weight, stretch),
        None => collection.try_create_synthetic_glyph_typeface(typeface, style, weight, stretch),
    }
}

/// A collection of .NET that has nothing of FerroUI: its object, which this keeps, answers everything.
struct ForeignFontCollection {
    own: Own,
    key: url::Url,
    _kept: ManagedObject,
}

impl IFontCollection for ForeignFontCollection {
    fn key(&self) -> url::Url {
        self.key.clone()
    }

    fn count(&self) -> usize {
        // SAFETY: as for the calls of `Own`; so are those below.
        self.own.ask(|calls, own| unsafe { (calls.count)(own) }).map_or(0, |count| count.max(0) as usize)
    }

    fn get(&self, index: usize) -> FontFamily {
        let family = self.own.ask(|calls, own| unsafe { (calls.family)(own, index as i32) }).unwrap_or(0);
        opaque::clone_value::<FontFamily>(family).unwrap_or_default()
    }

    fn font_families(&self) -> Vec<FontFamily> {
        (0..self.count()).map(|index| self.get(index)).collect()
    }

    fn try_get_glyph_typeface(&self, family_name: &str, style: FontStyle, weight: FontWeight, stretch: FontStretch) -> Option<Rc<GlyphTypeface>> {
        self.own.glyphs(family_name, style, weight, stretch)
    }

    fn try_match_character(
        &self, codepoint: i32, font_style: FontStyle, font_weight: FontWeight, font_stretch: FontStretch, family_name: Option<&str>, culture: Option<&Locale>,
    ) -> Option<Typeface> {
        self.own.matches(codepoint, font_style, font_weight, font_stretch, family_name, culture)
    }

    fn try_get_family_typefaces(&self, family_name: &str) -> Option<Vec<Typeface>> {
        self.own.faces(family_name)
    }

    fn try_create_synthetic_glyph_typeface(&self, glyph_typeface: &Rc<GlyphTypeface>, style: FontStyle, weight: FontWeight, stretch: FontStretch) -> Option<Rc<GlyphTypeface>> {
        self.own.synthetic(glyph_typeface, style, weight, stretch)
    }

    fn try_get_nearest_match(&self, family_name: &str, style: FontStyle, weight: FontWeight, stretch: FontStretch) -> Option<Rc<GlyphTypeface>> {
        let (style, stretch) = (enums::font_style_to(style), enums::font_stretch_to(stretch));
        self.own.typeface(|calls, own| unsafe { (calls.nearest)(own, family_name.as_ptr(), family_name.len() as i64, style, weight.0, stretch) })
    }

    fn dispose(&self) {
        self.own.ask(|calls, own| unsafe { (calls.dispose)(own) });
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// Makes a collection of fonts with a key (`fonts:App`). The handle of it as a collection that is asked, and in `filled` as one
/// fonts are added to; `0` for a key that is no address. `own` is the handle of the object ([`crate::managed::ferro_dotnet_template`]) where
/// its class finds fonts itself, else `0`. UI thread only.
///
/// # Safety
/// `key` has `key_length` bytes, and `filled` is writable.
#[no_mangle]
pub unsafe extern "C" fn ferro_dotnet_font_collection(key: *const c_char, key_length: i64, filled: *mut FerroHandle, own: FerroHandle) -> FerroHandle {
    // SAFETY: as the caller says.
    let key = std::str::from_utf8(unsafe { slice(key.cast(), key_length) }).ok().and_then(|key| UriRef::parse_absolute(key).ok());
    let Some(key) = key else {
        return 0;
    };
    guarded(0, || {
        let made = Rc::new(ManagedFontCollection { base: Rc::new(FontCollectionBase::new()), key, own: template_numbered(own as i64).map(Own), kept: None });
        // SAFETY: as the caller says.
        unsafe { filled.write(opaque::insert_rc_dyn::<dyn IFontCollectionBase>(made.clone())) };
        opaque::insert_rc_dyn::<dyn IFontCollection>(made)
    })
}

/// Gives the font manager a collection of .NET, whose object it keeps until the fonts are taken away: by its handle, or with `0` one that has nothing of
/// FerroUI, by its key and the handle `own` of its object ([`crate::managed::ferro_dotnet_template`]). UI thread only.
///
/// # Safety
/// `key` has `key_length` bytes, and `object` is what .NET keeps the object as.
#[no_mangle]
pub unsafe extern "C" fn ferro_dotnet_font_collection_add(collection: FerroHandle, key: *const c_char, key_length: i64, own: FerroHandle, object: *const Form) -> FerroStatus {
    shim::run(|| {
        // SAFETY: as the caller says. The object is let go whatever comes after it.
        let (kept, key) = unsafe { (ManagedObject::new(*object), shim::text(key, key_length)?) };
        let fonts: Rc<dyn IFontCollection> = if collection == 0 {
            let key = UriRef::parse_absolute(key).map_err(|error| shim::failed_as(FERRO_INVALID_ARGUMENT, &error))?;
            let own = template_numbered(own as i64).ok_or_else(|| shim::fault(FERRO_BAD_HANDLE, "the collection has no object"))?;
            Rc::new(ForeignFontCollection { own: Own(own), key, _kept: kept })
        } else {
            let known = opaque::get_rc_dyn::<dyn IFontCollection>(collection)?;
            match known.as_any().downcast_ref::<ManagedFontCollection>() {
                Some(known) => Rc::new(ManagedFontCollection { base: known.base.clone(), key: known.key.clone(), own: known.own.clone(), kept: Some(kept) }),
                None => known,
            }
        };
        FontManager::current().add_font_collection(fonts);
        Ok(())
    })
}

/// Takes the collection with a key from the font manager. UI thread only.
///
/// # Safety
/// `key` has `key_length` bytes.
#[no_mangle]
pub unsafe extern "C" fn ferro_dotnet_font_collection_remove(key: *const c_char, key_length: i64) -> FerroStatus {
    shim::run(|| {
        // SAFETY: as the caller says.
        let key = UriRef::parse_absolute(unsafe { shim::text(key, key_length)? }).map_err(|error| shim::failed_as(FERRO_INVALID_ARGUMENT, &error))?;
        FontManager::current().remove_font_collection(&key);
        Ok(())
    })
}

/// Finds the typeface that is nearest to a key among some, each with the key it is known by (three numbers: its style, its weight and its
/// stretch) and its handle, 0 for none: its place, -1 for none. The last key is the one that is looked for. UI thread only.
///
/// # Safety
/// `keys` has `keys_count` numbers, and `typefaces` `typefaces_count` handles.
#[no_mangle]
pub unsafe extern "C" fn ferro_dotnet_font_nearest(keys: *const i32, keys_count: i64, typefaces: *const FerroHandle, typefaces_count: i64) -> i64 {
    // SAFETY: the caller's; a key is three numbers.
    let (keys, typefaces) = unsafe { (slice(keys.cast::<FerroBaseFontCollectionKey>(), keys_count / 3), slice(typefaces, typefaces_count)) };
    let Some(Ok(wanted)) = keys.last().map(|key| key.into_rust()) else { return -1 };
    let typefaces: Vec<_> = typefaces.iter().map(|typeface| opaque::get_rc::<GlyphTypeface>(*typeface).ok()).collect();
    let mut known = BTreeMap::new();
    for (key, typeface) in keys.iter().zip(&typefaces) {
        if let Ok(key) = key.into_rust() {
            known.insert(key, typeface.clone());
        }
    }
    let found = guarded(None, || FontCollectionBase::try_get_nearest_match_in(&known, wanted));
    found.and_then(|found| typefaces.iter().position(|typeface| typeface.as_ref().is_some_and(|typeface| Rc::ptr_eq(typeface, &found)))).map_or(-1, |at| at as i64)
}
