//! Assets served by the host (#2113): loaders of URI schemes, synchronous, lent without a copy,
//! asynchronous and fetched ahead of use.

use super::support::*;
use crate::*;
use ferroui_base::platform::AssetLoader;
use ferroui_base::utilities::UriRef;
use std::ffi::{c_char, c_void};
use std::io::Read;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::Mutex;

static CALLS: AtomicI64 = AtomicI64::new(0);
static RELEASED: AtomicI64 = AtomicI64::new(0);
static PENDING: AtomicI64 = AtomicI64::new(0);
static DONE: Mutex<Vec<(i64, i64, FerroStatus)>> = Mutex::new(Vec::new());
static LENT: &[u8] = b"lent, not copied";

unsafe extern "C" fn release(user_data: *mut c_void) {
    RELEASED.fetch_add(user_data as i64, Ordering::SeqCst);
}

/// The loader of the scheme `hostfiles`: a text, lent bytes, a pending asset and nothing else.
unsafe extern "C" fn loader(token: i64, uri: *const c_char, length: i64, request: i64) -> FerroStatus {
    assert_eq!(token, 42);
    CALLS.fetch_add(1, Ordering::SeqCst);
    // SAFETY: the URI is borrowed for the call.
    let uri = unsafe { std::str::from_utf8(std::slice::from_raw_parts(uri.cast::<u8>(), length as usize)) }.unwrap();
    match uri {
        "hostfiles://texts/hello.txt" => {
            // SAFETY: two parts, copied.
            unsafe {
                assert_eq!(ferro_asset_add_bytes(request, b"Hello, ".as_ptr(), 7), FERRO_OK);
                assert_eq!(ferro_asset_add_bytes(request, b"assets".as_ptr(), 6), FERRO_OK);
            }
            FERRO_OK
        }
        "hostfiles://lent" => {
            // SAFETY: memory of the binary, lent with a release function.
            unsafe {
                ferro_asset_add_borrowed(
                    request,
                    LENT.as_ptr(),
                    LENT.len() as i64,
                    Some(release),
                    std::ptr::without_provenance_mut::<c_void>(1),
                )
            }
        }
        "hostfiles://later" => {
            PENDING.store(request, Ordering::SeqCst);
            FERRO_ASSET_PENDING
        }
        _ => FERRO_NOT_FOUND,
    }
}

unsafe extern "C" fn done(token: i64, request: i64, status: FerroStatus) -> i64 {
    DONE.lock().unwrap().push((token, request, status));
    0
}

fn register() {
    // SAFETY: a literal scheme.
    assert_eq!(
        unsafe { ferro_asset_scheme(c"hostfiles".as_ptr(), -1, Some(loader), 42) },
        FERRO_OK,
        "{}",
        last_error()
    );
}

fn read(uri: &str) -> std::io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    AssetLoader::open(&UriRef::parse(uri).expect("a URI"), None)?.read_to_end(&mut bytes)?;
    Ok(bytes)
}

#[test]
fn the_framework_loads_assets_of_a_scheme_of_the_host() {
    let _assets = cross_thread_posts();
    ui(|| {
        register();
        assert_eq!(read("hostfiles://texts/hello.txt").expect("the text"), b"Hello, assets");
        // A relative reference resolves against its base.
        let base = url::Url::parse("hostfiles://texts/").unwrap();
        let mut bytes = Vec::new();
        AssetLoader::open(&UriRef::parse("hello.txt").unwrap(), Some(&base)).unwrap().read_to_end(&mut bytes).unwrap();
        assert_eq!(bytes, b"Hello, assets");
        assert!(AssetLoader::exists(&UriRef::parse("hostfiles://texts/hello.txt").unwrap(), None));
        assert_eq!(read("hostfiles://missing").unwrap_err().kind(), std::io::ErrorKind::NotFound);
        // Lent memory is read in place and given back once no stream reads it.
        let before = RELEASED.load(Ordering::SeqCst);
        assert_eq!(read("hostfiles://lent").unwrap(), LENT);
        assert_eq!(RELEASED.load(Ordering::SeqCst), before + 1);
    });
}

#[test]
fn an_asset_the_host_answers_later_is_kept_for_the_next_load() {
    let _assets = cross_thread_posts();
    ui(|| {
        register();
        DONE.lock().unwrap().clear();
        // SAFETY: a literal URI.
        let request = unsafe { ferro_asset_fetch(c"hostfiles://later".as_ptr(), -1, Some(done), 9) };
        assert!(request > 0, "{}", last_error());
        assert_eq!(PENDING.load(Ordering::SeqCst), request);
        assert!(DONE.lock().unwrap().is_empty(), "the request runs");
        // A synchronous load cannot wait for it.
        assert_eq!(read("hostfiles://later").unwrap_err().kind(), std::io::ErrorKind::WouldBlock);
        let calls = CALLS.load(Ordering::SeqCst);
        // SAFETY: bytes and a NULL message.
        unsafe {
            assert_eq!(ferro_asset_add_bytes(request, b"late".as_ptr(), 4), FERRO_OK);
            assert_eq!(ferro_asset_complete(request, FERRO_OK, std::ptr::null(), 0), FERRO_OK);
            assert_eq!(ferro_asset_complete(request, FERRO_OK, std::ptr::null(), 0), FERRO_INVALID_STATE, "once");
        }
        assert!(DONE.lock().unwrap().is_empty(), "the callback runs from the dispatcher");
        assert_eq!(ferro_run_jobs(), FERRO_OK);
        assert_eq!(DONE.lock().unwrap().as_slice(), [(9, request, FERRO_OK)]);
        // Kept: the framework's load does not ask the loader again.
        assert_eq!(read("hostfiles://later").unwrap(), b"late");
        assert_eq!(CALLS.load(Ordering::SeqCst), calls);
        // SAFETY: a literal URI.
        unsafe {
            assert_eq!(ferro_asset_evict(c"hostfiles://later".as_ptr(), -1), FERRO_OK);
            assert_eq!(ferro_asset_evict(c"hostfiles://later".as_ptr(), -1), FERRO_NOT_FOUND);
        }
        // A fetch that fails reports its status.
        // SAFETY: a literal URI.
        let missing = unsafe { ferro_asset_fetch(c"hostfiles://missing".as_ptr(), -1, Some(done), 10) };
        assert!(missing > 0);
        assert_eq!(ferro_run_jobs(), FERRO_OK);
        assert_eq!(DONE.lock().unwrap().last().copied(), Some((10, missing, FERRO_NOT_FOUND)));
    });
}

#[test]
fn schemes_and_requests_are_checked() {
    ui(|| {
        // SAFETY: literal strings and arguments the calls refuse.
        unsafe {
            assert_eq!(ferro_asset_scheme(c"not a scheme".as_ptr(), -1, Some(loader), 0), FERRO_INVALID_ARGUMENT);
            assert_eq!(ferro_asset_add_bytes(123_456, b"x".as_ptr(), 1), FERRO_NOT_FOUND);
            assert_eq!(ferro_asset_add_bytes(1, std::ptr::null(), 1), FERRO_NULL_POINTER);
            assert_eq!(ferro_asset_complete(123_456, 1, std::ptr::null(), 0), FERRO_INVALID_ARGUMENT);
            assert!(ferro_asset_fetch(c"nobody://x".as_ptr(), -1, None, 0) < 0);
        }
    });
}
