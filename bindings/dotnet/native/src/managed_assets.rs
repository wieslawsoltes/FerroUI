//! The assets of the assemblies of .NET. FerroUI's loader finds them, in the tables it has of its own assemblies: .NET says once what an assembly has, the names
//! of its resources and where the runtime keeps the one with the assets of its project, which are read where they lie.

use crate::managed::for_call;
use crate::managed_media::slice;
use ferroui_base::language_binding::assets::{AssemblyDescriptor, AssetMap, IAssemblyDescriptor, IAssemblyDescriptorResolver, Question};
use ferroui_base::platform::AssetAssembly;
use ferroui_base::utilities::{UriExtensions, UriRef};
use ferroui_capi::shim::{self, Outcome};
use ferroui_capi::{FerroStatus, FERRO_INVALID_ARGUMENT};
use std::collections::HashMap;
use std::ffi::{c_char, c_void};
use std::rc::Rc;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use url::Url;

/// The resource with the assets of a project.
const ASSETS: &str = "!AvaloniaResources";
/// What a resource has that .NET opens by its name.
static BY_NAME: [u8; 1] = [0];

/// What .NET does for the assets of its assemblies. It is called on the thread that asks.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct AssemblyCalls {
    /// Finds the assembly of a name, or that of the question for no name, and says what it has ([`ferro_avalonia_assembly_is`]). It says nothing for none.
    pub find: unsafe extern "C" fn(name: *const u8, length: i64, question: *mut c_void, into: *mut c_void),
    /// Answers a question with an assembly and what was found in it: an asset at a place of its memory, a resource by its name, or the addresses of several, each
    /// on a line.
    pub found: unsafe extern "C" fn(assembly: *mut c_void, question: *mut c_void, name: *const u8, length: i64, at: *const u8, size: i64),
    /// Lets an assembly go.
    pub release: unsafe extern "C" fn(*mut c_void),
}

static CALLS: OnceLock<AssemblyCalls> = OnceLock::new();

/// Sets what .NET does for the assets of its assemblies. Once, before the first question.
///
/// # Safety
/// `calls` points to a table of functions that live as long as the process.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_assembly_calls(calls: *const AssemblyCalls) {
    // A program may read an asset before it has an interface.
    ferroui_base::language_binding::set_asset_scheme("avares");
    // SAFETY: the caller's.
    let _ = CALLS.set(unsafe { *calls });
}

/// An assembly of .NET, which stays loaded as long as this is there, and with it the memory of its assets.
struct NetAssembly {
    object: *mut c_void,
    has: AssemblyDescriptor,
}

// SAFETY: .NET takes the handle of an assembly on any thread, and the rest is not changed.
unsafe impl Send for NetAssembly {}
// SAFETY: as above.
unsafe impl Sync for NetAssembly {}

impl Drop for NetAssembly {
    fn drop(&mut self) {
        if let Some(calls) = for_call(CALLS.get()) {
            // SAFETY: .NET gave the function and the handle, which nobody has any more.
            unsafe { (calls.release)(self.object) };
        }
    }
}

/// The assemblies that were asked for, by the names in the addresses.
fn known() -> MutexGuard<'static, HashMap<String, Arc<NetAssembly>>> {
    static KNOWN: OnceLock<Mutex<HashMap<String, Arc<NetAssembly>>>> = OnceLock::new();
    KNOWN.get_or_init(Mutex::default).lock().unwrap_or_else(PoisonError::into_inner)
}

/// An assembly for the loader.
struct Known(Arc<NetAssembly>);

impl IAssemblyDescriptor for Known {
    fn assembly(&self) -> &AssetAssembly {
        self.0.has.assembly()
    }
    fn resources(&self) -> Option<&AssetMap> {
        self.0.has.resources()
    }
    fn ferro_resources(&self) -> Option<&AssetMap> {
        self.0.has.ferro_resources()
    }
    fn name(&self) -> Option<&str> {
        self.0.has.name()
    }
    fn object(&self) -> *mut c_void {
        self.0.object
    }
}

/// Finds the assemblies for a question of .NET.
struct Resolver(*mut c_void);

impl Resolver {
    /// Has .NET find one.
    fn ask(&self, name: &str) -> Option<Arc<NetAssembly>> {
        let calls = for_call(CALLS.get())?;
        let mut found: Option<NetAssembly> = None;
        // SAFETY: .NET gave the function; the name and the place for the answer live through the call.
        unsafe { (calls.find)(name.as_ptr(), name.len() as i64, self.0, (&raw mut found).cast()) };
        found.map(Arc::new)
    }
}

impl IAssemblyDescriptorResolver for Resolver {
    fn get_assembly(&self, name: &str) -> Result<Rc<dyn IAssemblyDescriptor>, String> {
        if name.is_empty() {
            return Err("the address names no assembly".to_owned());
        }
        let found = known().get(name).cloned();
        // Nobody holds the table while .NET loads an assembly: that may ask for an asset.
        let found = match found {
            Some(found) => found,
            None => {
                let found = self.ask(name).ok_or_else(|| format!("there is no assembly {name}"))?;
                known().insert(name.to_owned(), found.clone());
                found
            }
        };
        Ok(Rc::new(Known(found)))
    }
    fn invalidate_assembly_cache(&self, name: &str) {
        let gone = known().remove(name);
        drop(gone);
    }
    fn invalidate_assembly_cache_all(&self) {
        let gone = std::mem::take(&mut *known());
        drop(gone);
    }
}

/// The entries of the resource with the assets of a project: the length of the index, its version, the number of entries, and for each the path with its length
/// before it, seven bits a byte, and where it is behind the index. `None` for another format.
fn index(assets: &'static [u8]) -> Option<Vec<(String, &'static [u8])>> {
    /// Takes a number from the front.
    fn number(rest: &mut &'static [u8]) -> Option<usize> {
        let (number, behind) = rest.split_first_chunk()?;
        *rest = behind;
        usize::try_from(i32::from_le_bytes(*number)).ok()
    }
    let mut rest = assets;
    let length = number(&mut rest)?;
    let contents = rest.get(length..)?;
    if number(&mut rest)? != 2 {
        return None;
    }
    let count = number(&mut rest)?;
    let mut entries = Vec::with_capacity(count.min(rest.len()));
    for _ in 0..count {
        let mut length = 0;
        for shift in (0..35).step_by(7) {
            let (byte, behind) = rest.split_first()?;
            rest = behind;
            length |= usize::from(byte & 0x7F) << shift;
            if byte & 0x80 == 0 {
                break;
            }
        }
        let (path, behind) = rest.split_at_checked(length)?;
        rest = behind;
        let (offset, size) = (number(&mut rest)?, number(&mut rest)?);
        entries.push((String::from_utf8_lossy(path).into_owned(), contents.get(offset..offset.checked_add(size)?)?));
    }
    Some(entries)
}

/// Says what the assembly has that .NET found: its name and the names of its resources, each on a line, and the resource with the assets of its project, null for
/// none.
///
/// # Safety
/// `into` is what `find` came with; `object` is a handle that keeps the assembly, which belongs to FerroUI from now on; `names` has `length` bytes, and `assets`
/// has `size` as long as the assembly is loaded.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_assembly_is(into: *mut c_void, object: *mut c_void, names: *const c_char, length: i64, assets: *const u8, size: i64) {
    // SAFETY: the caller's.
    let (names, assets) = unsafe { (String::from_utf8_lossy(slice(names.cast(), length)), slice::<u8>(assets, size)) };
    let mut names = names.lines();
    let name = AssetAssembly::new(names.next().unwrap_or_default());
    let resources: Vec<(String, &'static [u8])> = names.filter(|name| *name != ASSETS).map(|name| (name.to_owned(), &BY_NAME[..])).collect();
    // A resource with the path of an asset for its name is one, too, and one of the project goes before it.
    let mut paths: Vec<_> = resources.iter().filter(|(name, _)| name.starts_with('/')).cloned().collect();
    paths.extend(index(assets).unwrap_or_default());
    let found = NetAssembly { object, has: AssemblyDescriptor::of(&name, resources, Some(paths)) };
    // SAFETY: the caller's.
    unsafe { *into.cast::<Option<NetAssembly>>() = Some(found) };
}

/// Finds for .NET what is at an address: with `what` 0 the asset, with 1 the assembly it names, and with 2 the addresses of the assets in and below a folder. The
/// answer is given with `found` before this returns, and none where there is nothing. A relative address without one it is from is an error. Any thread.
///
/// # Safety
/// The texts have the UTF-8 bytes their lengths say, or are null, and `question` is what .NET takes the answer with.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_asset_find(uri: *const c_char, uri_length: i64, base_uri: *const c_char, base_uri_length: i64, question: *mut c_void, what: i32) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let (uri, base) = unsafe { (shim::text(uri, uri_length)?, shim::text(base_uri, base_uri_length)?) };
        answer(uri, base, question, what)
    })
}

/// Answers a question ([`ferro_avalonia_asset_find`]).
fn answer(address: &str, base: &str, question: *mut c_void, what: i32) -> Outcome<()> {
    let invalid = |error: &dyn std::fmt::Display| shim::failed_as(FERRO_INVALID_ARGUMENT, error);
    let uri = UriRef::parse(address).map_err(|error| invalid(&error))?;
    let from = UriRef::parse_absolute(base).ok();
    if what != 1 && uri.is_relative() && from.is_none() && !base.is_empty() {
        return Err(invalid(&format_args!("Base uri {base} is relative")));
    }
    let from = from.as_ref();
    let give = |assembly: *mut c_void, name: &str, at: *const u8, size: usize| {
        if let Some(calls) = for_call(CALLS.get()) {
            // SAFETY: .NET gave the functions and the handle, which the caller of this has as the name until the call returns.
            unsafe { (calls.found)(assembly, question, name.as_ptr(), name.len() as i64, at, size as i64) };
        }
    };
    if what == 1 {
        if let Some(assembly) = Question::new(Box::new(Resolver(question)), None).assembly(&uri, from) {
            give(assembly.object(), "", std::ptr::null(), 0);
        }
        return Ok(());
    }
    let place = UriExtensions::ensure_absolute(&uri, from).map_err(|error| invalid(&error))?;
    let is_answered = |asked: &Question| {
        if what == 2 {
            let assets: Vec<String> = asked.assets(&uri, from).into_iter().map(String::from).collect();
            if !assets.is_empty() {
                give(std::ptr::null_mut(), &assets.join("\n"), std::ptr::null(), 0);
            }
            return !assets.is_empty();
        }
        let Some((assembly, asset)) = asked.asset(&uri, from) else { return false };
        if !std::ptr::eq(asset.bytes().as_ptr(), BY_NAME.as_ptr()) {
            give(assembly.object(), "", asset.bytes().as_ptr(), asset.bytes().len());
        } else if UriExtensions::is_resm(&place) {
            give(assembly.object(), place.path(), std::ptr::null(), 0);
        } else {
            give(assembly.object(), &UriExtensions::get_unescape_absolute_path(&place), std::ptr::null(), 0);
        }
        true
    };
    // The address of a resource that names no assembly means that of the program.
    if !is_answered(&Question::new(Box::new(Resolver(question)), None)) && UriExtensions::is_resm(&place) {
        if let Some(default) = Resolver(question).ask("") {
            is_answered(&Question::new(Box::new(Resolver(question)), Some(Rc::new(Known(default)))));
        }
    }
    Ok(())
}

/// The addresses of the documents among the assets of an assembly of .NET.
pub(crate) fn documents_in(assembly: &str) -> Vec<Url> {
    let Ok(place) = UriRef::parse(&format!("avares://{}", assembly.replace(' ', "%20"))) else { return Vec::new() };
    let mut all = Question::new(Box::new(Resolver(std::ptr::null_mut())), None).assets(&place, None);
    all.retain(|address| address.path().to_ascii_lowercase().ends_with("xaml"));
    all
}

/// The text of the document at an address, which is in UTF-8, or in UTF-16 where its first two bytes say so.
pub(crate) fn document_at(address: &Url) -> Option<String> {
    let (_, asset) = Question::new(Box::new(Resolver(std::ptr::null_mut())), None).asset(&address.clone().into(), None)?;
    let wide = |bytes: &[u8], unit: fn([u8; 2]) -> u16| {
        let units: Vec<u16> = bytes.chunks_exact(2).map(|pair| unit([pair[0], pair[1]])).collect();
        String::from_utf16_lossy(&units)
    };
    Some(match asset.bytes() {
        [0xFF, 0xFE, rest @ ..] => wide(rest, u16::from_le_bytes),
        [0xFE, 0xFF, rest @ ..] => wide(rest, u16::from_be_bytes),
        [0xEF, 0xBB, 0xBF, rest @ ..] | rest => String::from_utf8_lossy(rest).into_owned(),
    })
}

/// Forgets the assembly of a name, or with null all of them: the next question has .NET find them again. Any thread.
///
/// # Safety
/// `name` has the UTF-8 bytes its length says, or is null.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_assets_forget(name: *const c_char, length: i64) -> FerroStatus {
    shim::run(|| {
        let resolver = Resolver(std::ptr::null_mut());
        if name.is_null() {
            resolver.invalidate_assembly_cache_all();
        } else {
            // SAFETY: the caller's.
            resolver.invalidate_assembly_cache(unsafe { shim::text(name, length)? });
        }
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_index_of_a_project_names_its_assets() {
        let mut index = Vec::new();
        index.extend(2i32.to_le_bytes());
        index.extend(2i32.to_le_bytes());
        for (path, offset, size) in [("App.axaml", 0i32, 3i32), ("/Assets/a.png", 3, 2)] {
            index.push(path.len() as u8);
            index.extend(path.as_bytes());
            index.extend(offset.to_le_bytes());
            index.extend(size.to_le_bytes());
        }
        let mut assets = (index.len() as i32).to_le_bytes().to_vec();
        assets.extend(index);
        assets.extend(b"abcde");
        let assets: &'static [u8] = assets.leak();
        assert_eq!(Some(vec![("App.axaml".to_owned(), &b"abc"[..]), ("/Assets/a.png".to_owned(), &b"de"[..])]), super::index(assets));
        // One that ends too early has none.
        assert_eq!(None, super::index(&assets[..assets.len() - 1]));
        assert_eq!(None, super::index(&assets[..9]));
    }
}
