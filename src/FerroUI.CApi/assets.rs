//! Assets served by the host (#2113, docs/c-abi.md, section 29): fonts, images, markup and text
//! that an application keeps in an archive, a virtual file system or on the network, under URI
//! schemes of its own (`app://`, `pack://`).
//!
//! [`ferro_asset_scheme`] registers a loader, a C function, for a scheme. Every load of the
//! framework of a URI of that scheme (a font family, the source of an image or of included markup,
//! a resource of markup) asks the loader with a request ID; the loader answers with the bytes,
//! copied ([`ferro_asset_add_bytes`]) or lent with a function that takes them back
//! ([`ferro_asset_add_borrowed`], no copy), and the status. A loader that cannot answer at once
//! returns [`FERRO_ASSET_PENDING`] and completes the request later ([`ferro_asset_complete`]), the
//! completion of the asynchronous calls of the ABI: [`ferro_asset_fetch`] asks for an asset ahead
//! of its use, and the bytes it gets are kept and served to the loads of the framework, which are
//! synchronous, until [`ferro_asset_evict`].
//!
//! The asset loader of the framework (`IAssetLoader`) is wrapped once: URIs of other schemes go to
//! the loader of the platform as before. Behind the feature `assets` and the optional group
//! `assets` of a manifest.

use crate::error::{status, status_or_value, Error, Result};
use crate::{strings, thread};
use crate::{
    FerroReleaseFn, FerroStatus, FERRO_INVALID_ARGUMENT, FERRO_INVALID_STATE, FERRO_NOT_FOUND, FERRO_NULL_POINTER,
};
use ferroui_base::platform::{AssetAssembly, AssetStream, IAssetLoader};
use ferroui_base::utilities::UriRef;
use ferroui_base::{FerroLocator, LocatorExtensions};
use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::{c_char, c_void};
use std::io::{Cursor, Error as IoError, ErrorKind};
use std::rc::Rc;

/// The status of an asynchronous call that has not ended: what a loader returns when it completes
/// the request later. The value of `FERRO_PENDING` of the completions of the ABI.
pub const FERRO_ASSET_PENDING: FerroStatus = 1;

/// The loader of a scheme ([`ferro_asset_scheme`]): called on the UI thread with its token, the URI
/// (UTF-8 with its length, borrowed for the call) and a request ID. It adds the bytes of the asset
/// to the request ([`ferro_asset_add_bytes`], [`ferro_asset_add_borrowed`]) and returns `0`, or
/// returns [`FERRO_ASSET_PENDING`] and completes it later ([`ferro_asset_complete`]), or a
/// negative status ([`FERRO_NOT_FOUND`]: no such asset).
pub type FerroAssetFn =
    Option<unsafe extern "C" fn(token: i64, uri: *const c_char, length: i64, request: i64) -> FerroStatus>;

/// The function [`ferro_asset_fetch`] calls when its request ends: on the UI thread, from the
/// dispatcher, with its token, the request and its status. The shape of the completion callbacks
/// of the ABI.
pub type FerroAssetDoneFn = Option<unsafe extern "C" fn(token: i64, request: i64, status: FerroStatus) -> i64>;

/// The bytes of an asset: the library's own, or memory the host lends until it is taken back.
enum Bytes {
    Owned(Vec<u8>),
    Borrowed { data: *const u8, length: usize, release: FerroReleaseFn, user_data: *mut c_void },
}

impl AsRef<[u8]> for Bytes {
    fn as_ref(&self) -> &[u8] {
        match self {
            Bytes::Owned(bytes) => bytes,
            // SAFETY: the host lends `length` bytes at `data` until `release` is called.
            Bytes::Borrowed { data, length, .. } => unsafe { std::slice::from_raw_parts(*data, *length) },
        }
    }
}

impl Drop for Bytes {
    fn drop(&mut self) {
        if let Bytes::Borrowed { release: Some(release), user_data, .. } = self {
            // SAFETY: the host gave this function for this memory.
            unsafe { release(*user_data) };
        }
    }
}

/// The content of an asset, shared by the streams that read it.
#[derive(Clone)]
struct Content(Rc<Bytes>);

impl AsRef<[u8]> for Content {
    fn as_ref(&self) -> &[u8] {
        self.0.as_ref().as_ref()
    }
}

/// A request to a loader.
struct Request {
    uri: String,
    parts: Vec<Bytes>,
    done: Option<(unsafe extern "C" fn(i64, i64, FerroStatus) -> i64, i64)>,
    /// A fetch keeps what it gets; a load of the framework does not.
    keep: bool,
}

#[derive(Default)]
struct Assets {
    /// The loaders by scheme (lower case).
    schemes: HashMap<String, (unsafe extern "C" fn(i64, *const c_char, i64, i64) -> FerroStatus, i64)>,
    /// The requests that have not ended.
    requests: HashMap<i64, Request>,
    next: i64,
    /// What fetches got, by URI.
    kept: HashMap<String, Content>,
    /// The loader of the platform the library's own wraps, and the library's own.
    installed: Option<Rc<HostAssetLoader>>,
}

ferroui_base::ferro_thread_local! {
    static ASSETS: RefCell<Assets> = RefCell::new(Assets::default());
}

/// The asset loader of the library: the schemes of the host, then the loader it wraps.
struct HostAssetLoader {
    inner: Option<Rc<dyn IAssetLoader>>,
}

fn not_found(uri: &str) -> IoError {
    IoError::new(ErrorKind::NotFound, format!("the host has no asset {uri}"))
}

/// The scheme of an absolute URI the host serves, and the URI.
fn hosted(uri: &UriRef, base_uri: Option<&url::Url>) -> Option<String> {
    let absolute = match (uri.as_url(), base_uri) {
        (Some(url), _) => url.clone(),
        (None, Some(base)) => uri.resolve(base).ok()?,
        (None, None) => return None,
    };
    let served = ASSETS.with_borrow(|assets| assets.schemes.contains_key(absolute.scheme()));
    served.then(|| absolute.as_str().to_owned())
}

impl HostAssetLoader {
    /// The content of a URI of a scheme of the host: kept by a fetch, or asked of its loader.
    fn load(&self, uri: &str) -> std::io::Result<Content> {
        if let Some(kept) = ASSETS.with_borrow(|assets| assets.kept.get(uri).cloned()) {
            return Ok(kept);
        }
        let request = start(uri, None, false).map_err(|error| IoError::other(error.message.into_owned()))?;
        match finish_now(request) {
            Some(Ok(content)) => Ok(content),
            Some(Err(code)) if code == FERRO_NOT_FOUND => Err(not_found(uri)),
            Some(Err(code)) => Err(IoError::other(format!("the loader of {uri} failed ({code})"))),
            // The loader answers later: the load of the framework cannot wait for it on the UI
            // thread. What the request gets is kept for the next load, as a fetch keeps it.
            None => {
                ASSETS.with_borrow_mut(|assets| {
                    if let Some(pending) = assets.requests.get_mut(&request) {
                        pending.keep = true;
                    }
                });
                Err(IoError::new(ErrorKind::WouldBlock, format!("{uri} is loaded later: fetch it first")))
            }
        }
    }
}

impl IAssetLoader for HostAssetLoader {
    fn set_default_assembly(&self, assembly: &AssetAssembly) {
        if let Some(inner) = &self.inner {
            inner.set_default_assembly(assembly);
        }
    }

    fn exists(&self, uri: &UriRef, base_uri: Option<&url::Url>) -> bool {
        match hosted(uri, base_uri) {
            Some(uri) => self.load(&uri).is_ok(),
            None => self.inner.as_ref().is_some_and(|inner| inner.exists(uri, base_uri)),
        }
    }

    fn open(&self, uri: &UriRef, base_uri: Option<&url::Url>) -> std::io::Result<Box<dyn AssetStream>> {
        match hosted(uri, base_uri) {
            Some(uri) => Ok(Box::new(Cursor::new(self.load(&uri)?))),
            None => match &self.inner {
                Some(inner) => inner.open(uri, base_uri),
                None => Err(IoError::new(ErrorKind::NotFound, "no asset loader")),
            },
        }
    }

    fn open_and_get_assembly(
        &self,
        uri: &UriRef,
        base_uri: Option<&url::Url>,
    ) -> std::io::Result<(Box<dyn AssetStream>, AssetAssembly)> {
        match hosted(uri, base_uri) {
            Some(text) => {
                let scheme = text.split(':').next().unwrap_or_default().to_owned();
                Ok((Box::new(Cursor::new(self.load(&text)?)), AssetAssembly::new(&scheme)))
            }
            None => match &self.inner {
                Some(inner) => inner.open_and_get_assembly(uri, base_uri),
                None => Err(IoError::new(ErrorKind::NotFound, "no asset loader")),
            },
        }
    }

    fn get_assembly(&self, uri: &UriRef, base_uri: Option<&url::Url>) -> Option<AssetAssembly> {
        match hosted(uri, base_uri) {
            Some(text) => Some(AssetAssembly::new(text.split(':').next().unwrap_or_default())),
            None => self.inner.as_ref().and_then(|inner| inner.get_assembly(uri, base_uri)),
        }
    }

    fn get_assets(&self, uri: &UriRef, base_uri: Option<&url::Url>) -> Vec<url::Url> {
        match hosted(uri, base_uri) {
            // A scheme of the host lists nothing: its loader answers for one URI at a time.
            Some(_) => Vec::new(),
            None => self.inner.as_ref().map(|inner| inner.get_assets(uri, base_uri)).unwrap_or_default(),
        }
    }

    fn invalidate_assembly_cache(&self, name: &str) {
        if let Some(inner) = &self.inner {
            inner.invalidate_assembly_cache(name);
        }
    }

    fn invalidate_assembly_cache_all(&self) {
        if let Some(inner) = &self.inner {
            inner.invalidate_assembly_cache_all();
        }
    }
}

/// Makes the library's loader the asset loader of the framework, wrapping the one there (again
/// when the platform set up afterwards bound one of its own).
fn install() {
    let locator = FerroLocator::current_mutable();
    let current = locator.get_service::<dyn IAssetLoader>();
    let ours = ASSETS.with_borrow(|assets| assets.installed.clone());
    if let (Some(current), Some(ours)) = (&current, &ours) {
        if std::ptr::addr_eq(Rc::as_ptr(current), Rc::as_ptr(ours)) {
            return;
        }
    }
    let loader = Rc::new(HostAssetLoader { inner: current });
    let service: Rc<dyn IAssetLoader> = loader.clone();
    locator.bind::<dyn IAssetLoader>().to_constant(service);
    ASSETS.with_borrow_mut(|assets| assets.installed = Some(loader));
}

/// Starts a request for `uri`: asks the loader of its scheme. The request ID.
fn start(
    uri: &str,
    done: Option<(unsafe extern "C" fn(i64, i64, FerroStatus) -> i64, i64)>,
    keep: bool,
) -> Result<i64> {
    let scheme = uri.split(':').next().unwrap_or_default().to_ascii_lowercase();
    let (loader, id) = ASSETS.with_borrow_mut(|assets| {
        let loader = assets.schemes.get(&scheme).copied();
        assets.next += 1;
        let id = assets.next;
        if loader.is_some() {
            assets.requests.insert(id, Request { uri: uri.to_owned(), parts: Vec::new(), done, keep });
        }
        (loader, id)
    });
    let (loader, token) = loader
        .ok_or_else(|| Error::new(FERRO_NOT_FOUND, format!("no loader is registered for the scheme of {uri}")))?;
    // Called with no borrow held: the loader adds to the request and may complete it.
    // SAFETY: the host gave a function of the `FerroAssetFn` signature; the URI is borrowed.
    let code = unsafe { loader(token, uri.as_ptr().cast(), uri.len() as i64, id) };
    if code != FERRO_ASSET_PENDING {
        complete(id, code.min(0));
    }
    Ok(id)
}

/// The outcome of a load of the framework that ended (`None`: it has not), taken out of the table.
fn finish_now(id: i64) -> Option<std::result::Result<Content, FerroStatus>> {
    ENDED.with_borrow_mut(|ended| ended.remove(&id))
}

ferroui_base::ferro_thread_local! {
    /// The outcomes of the loads of the framework that ended, until the load takes them.
    static ENDED: RefCell<HashMap<i64, std::result::Result<Content, FerroStatus>>> = RefCell::new(HashMap::new());
}

/// Ends request `id` with `code`: its bytes become the content of a successful request; a fetch
/// keeps them and has its callback called from the dispatcher.
fn complete(id: i64, code: FerroStatus) -> bool {
    let Some(request) = ASSETS.with_borrow_mut(|assets| assets.requests.remove(&id)) else {
        return false;
    };
    let outcome = if code == crate::FERRO_OK {
        let mut parts = request.parts;
        let bytes = if parts.len() == 1 {
            parts.pop().unwrap_or(Bytes::Owned(Vec::new()))
        } else {
            let mut joined = Vec::with_capacity(parts.iter().map(|part| part.as_ref().len()).sum());
            for part in &parts {
                joined.extend_from_slice(part.as_ref());
            }
            Bytes::Owned(joined)
        };
        Ok(Content(Rc::new(bytes)))
    } else {
        Err(code)
    };
    if request.keep {
        if let Ok(content) = &outcome {
            let content = content.clone();
            ASSETS.with_borrow_mut(|assets| assets.kept.insert(request.uri.clone(), content));
        }
    } else {
        ENDED.with_borrow_mut(|ended| ended.insert(id, outcome.clone()));
    }
    if let Some((function, token)) = request.done {
        let code = match &outcome {
            Ok(_) => crate::FERRO_OK,
            Err(code) => *code,
        };
        DONE.with_borrow_mut(|done| done.push((function, token, id, code)));
        // The callbacks run from the dispatcher, never inside a call of the host.
        let _ = crate::ferro_post(Some(call_done), 0);
    }
    true
}

/// A callback of a fetch that ended: the function, its token, the request and its status.
type DoneCall = (unsafe extern "C" fn(i64, i64, FerroStatus) -> i64, i64, i64, FerroStatus);

ferroui_base::ferro_thread_local! {
    /// The callbacks of fetches that ended, until the dispatcher calls them.
    static DONE: RefCell<Vec<DoneCall>> = const { RefCell::new(Vec::new()) };
}

unsafe extern "C" fn call_done(_token: i64) -> i64 {
    let done = DONE.with_borrow_mut(std::mem::take);
    for (function, token, request, code) in done {
        // SAFETY: the host gave a function of the `FerroAssetDoneFn` signature.
        unsafe { function(token, request, code) };
    }
    0
}

/// Registers `loader` for the URIs of `scheme` (`app`, without `:` or `//`; any case): every load of
/// the framework of such a URI asks it ([`FerroAssetFn`]). `NULL` removes the loader of the scheme.
/// The library wraps the asset loader of the framework once (URIs of other schemes go to the loader
/// of the platform), and again when the platform bound another loader since: register the schemes
/// once the application is set up (in the start callback, after `ferro_app_init_hosted`). UI
/// thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_asset_scheme(
    scheme: *const c_char,
    length: i64,
    loader: FerroAssetFn,
    token: i64,
) -> FerroStatus {
    status(|| {
        thread::check()?;
        // SAFETY: the caller passes a string as documented.
        let scheme = unsafe { strings::borrowed(scheme, length) }?.trim().to_ascii_lowercase();
        if scheme.is_empty() || !scheme.bytes().all(|byte| byte.is_ascii_alphanumeric() || b"+-.".contains(&byte)) {
            return Err(Error::new(FERRO_INVALID_ARGUMENT, format!("{scheme:?} is not a URI scheme")));
        }
        match loader {
            Some(loader) => {
                ASSETS.with_borrow_mut(|assets| assets.schemes.insert(scheme, (loader, token)));
                install();
            }
            None => {
                ASSETS.with_borrow_mut(|assets| assets.schemes.remove(&scheme));
            }
        }
        Ok(())
    })
}

/// Runs `add` with the request `request`, which must not have ended.
fn with_request(request: i64, add: impl FnOnce(&mut Request)) -> Result<()> {
    thread::check()?;
    ASSETS.with_borrow_mut(|assets| match assets.requests.get_mut(&request) {
        Some(found) => {
            add(found);
            Ok(())
        }
        None => Err(Error::new(FERRO_NOT_FOUND, format!("{request} is not a request that runs"))),
    })
}

/// Adds `length` bytes at `data` to the content of request `request`, copied (the shape of adding
/// bytes to an operation of the ABI). UI thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_asset_add_bytes(request: i64, data: *const u8, length: i64) -> FerroStatus {
    status(|| {
        // SAFETY: the caller passes bytes as documented.
        let bytes = unsafe { bytes_of(data, length) }?.to_vec();
        with_request(request, |found| found.parts.push(Bytes::Owned(bytes)))
    })
}

/// # Safety
/// `data` points at `length` readable bytes, or is `NULL` with a length of `0`.
unsafe fn bytes_of<'a>(data: *const u8, length: i64) -> Result<&'a [u8]> {
    let length = usize::try_from(length).map_err(|_| Error::new(FERRO_INVALID_ARGUMENT, "the length is negative"))?;
    if length == 0 {
        return Ok(&[]);
    }
    if data.is_null() {
        return Err(Error::new(FERRO_NULL_POINTER, "the bytes are NULL"));
    }
    // SAFETY: the caller passes `length` bytes.
    Ok(unsafe { std::slice::from_raw_parts(data, length) })
}

/// Adds `length` bytes at `data` to the content of request `request` without a copy: the library
/// reads them in place (an archive mapped into memory, bytes of the binary) and calls
/// `release(user_data)` once it is done with them (`release` may be `NULL` for memory that lives for
/// the process). On a failure `release` is called before this returns. UI thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_asset_add_borrowed(
    request: i64,
    data: *const u8,
    length: i64,
    release: FerroReleaseFn,
    user_data: *mut c_void,
) -> FerroStatus {
    status(|| {
        // SAFETY: the caller passes bytes as documented.
        let length = match unsafe { bytes_of(data, length) } {
            Ok(bytes) => bytes.len(),
            Err(error) => {
                drop(Bytes::Borrowed { data, length: 0, release, user_data });
                return Err(error);
            }
        };
        let bytes = Bytes::Borrowed { data, length, release, user_data };
        let mut bytes = Some(bytes);
        let added = with_request(request, |found| found.parts.extend(bytes.take()));
        // Not added: dropped here, which gives the memory back.
        drop(bytes);
        added
    })
}

/// Ends request `request`, which its loader returned [`FERRO_ASSET_PENDING`] for: `code` `0` makes
/// the bytes added to it the content of the asset, a negative status is its failure (`message`, as
/// UTF-8 with a length, is recorded; it may be `NULL`). The shape of the completion of an operation
/// of the ABI. UI thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_asset_complete(
    request: i64,
    code: FerroStatus,
    message: *const c_char,
    length: i64,
) -> FerroStatus {
    status(|| {
        thread::check()?;
        if code > 0 {
            return Err(Error::new(FERRO_INVALID_ARGUMENT, "a request ends with 0 or a negative status"));
        }
        if code < 0 && !message.is_null() {
            // SAFETY: the caller passes a string as documented.
            if let Ok(text) = unsafe { strings::borrowed(message, length) } {
                Error::new(code, format!("the asset could not be loaded: {text}")).record();
            }
        }
        if complete(request, code) {
            Ok(())
        } else {
            Err(Error::new(FERRO_INVALID_STATE, format!("{request} is not a request that runs")))
        }
    })
}

/// Asks the loader of its scheme for the asset `uri` ahead of its use, and keeps what it gets: the
/// loads of the framework of that URI (which are synchronous) are then served from it, with no call
/// to the loader, until [`ferro_asset_evict`]. Returns the request ID, or a negative status; `done`
/// (which may be `NULL`) is called with its status once the request ends, from the dispatcher of
/// the UI thread (never inside this call). UI thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_asset_fetch(uri: *const c_char, length: i64, done: FerroAssetDoneFn, token: i64) -> i64 {
    status_or_value(|| {
        thread::check()?;
        // SAFETY: the caller passes a string as documented.
        let uri = unsafe { strings::borrowed(uri, length) }?;
        start(uri, done.map(|done| (done, token)), true)
    })
}

/// Forgets what a fetch kept for `uri`: the next load asks the loader again. The memory is given
/// back once no stream reads it. [`FERRO_NOT_FOUND`] when nothing was kept. UI thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_asset_evict(uri: *const c_char, length: i64) -> FerroStatus {
    status(|| {
        thread::check()?;
        // SAFETY: the caller passes a string as documented.
        let uri = unsafe { strings::borrowed(uri, length) }?;
        let removed = ASSETS.with_borrow_mut(|assets| assets.kept.remove(uri));
        // Dropped with no borrow held: lent memory goes back through the host's function.
        removed.map(drop).ok_or_else(|| Error::new(FERRO_NOT_FOUND, format!("nothing is kept for {uri}")))
    })
}
