use crate::*;
use ferroui_base::platform::{
    IWebResourceLoader, MemoryTrimLevel, ResourceCacheMode, WebResourceError, WebResourceLoader,
    WebResourceRequest,
};
use ferroui_base::FerroLocator;
use ferroui_system::task::block_on;
use ferroui_system::threading::CancellationToken;

#[test]
fn nothing_in_the_core_framework_depends_on_this_crate() {
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let workspace = std::fs::read_to_string(root.join("Cargo.toml")).unwrap();
    let members = workspace.split("members = [").nth(1).unwrap().split(']').next().unwrap();
    let mut checked = 0;
    for member in members.lines().filter_map(|line| line.trim().strip_prefix('"')?.strip_suffix("\",")) {
        let framework = member.starts_with("src/") || member.starts_with("samples/HelloWorld");
        if !framework || member.starts_with("src/FerroUI.Resources.Web") {
            continue;
        }
        let manifest = std::fs::read_to_string(root.join(member).join("Cargo.toml")).unwrap();
        assert!(!manifest.contains("ferroui-resources-web"), "{member} depends on ferroui-resources-web");
        checked += 1;
    }
    assert!(checked > 50, "only {checked} manifests were read");
}

#[test]
fn builder_installs_universal_loader_for_data_uris() {
    let scope = FerroLocator::enter_scope();
    let mut builder = WebResourcesBuilder::new();
    builder.with_max_cache_bytes(1024 * 1024);
    let _installed = builder.install();

    let token = CancellationToken::none();
    let lease = block_on(WebResourceLoader::load_bytes("data:text/plain;base64,ZmVycm8=", &token)).unwrap();
    assert_eq!(lease.as_bytes(), b"ferro");
    assert_eq!(lease.content_type(), Some("text/plain"));
    scope.dispose();
}

#[cfg(all(feature = "http", not(target_family = "wasm")))]
mod http_tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;
    use std::time::Duration;

    fn serve_sequence(responses: Vec<Vec<u8>>) -> (String, Arc<AtomicUsize>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = format!("http://{}/resource.bin", listener.local_addr().unwrap());
        let hits = Arc::new(AtomicUsize::new(0));
        let hits_bg = Arc::clone(&hits);
        std::thread::spawn(move || {
            for response in responses {
                let Ok((mut stream, _)) = listener.accept() else { return };
                hits_bg.fetch_add(1, Ordering::SeqCst);
                let mut req = [0u8; 2048];
                let _ = stream.read(&mut req);
                let _ = stream.write_all(&response);
            }
        });
        (addr, hits)
    }

    fn http_ok(body: &[u8], content_type: &str) -> Vec<u8> {
        let mut resp = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: {content_type}\r\nETag: \"v1\"\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        )
        .into_bytes();
        resp.extend_from_slice(body);
        resp
    }

    #[test]
    fn http_provider_enforces_https_only_by_default() {
        let scope = FerroLocator::enter_scope();
        let (url, _) = serve_sequence(vec![http_ok(b"secret", "application/octet-stream")]);
        let mut builder = WebResourcesBuilder::new();
        builder.use_default_transports();
        let loader = builder.build();

        let err = block_on(loader.load(WebResourceRequest::parse(&url).unwrap(), &CancellationToken::none()))
            .unwrap_err();
        assert!(matches!(err, WebResourceError::Forbidden(_)), "{err:?}");
        scope.dispose();
    }

    #[test]
    fn http_provider_fetches_caches_maps_errors_and_respects_size_limit() {
        let scope = FerroLocator::enter_scope();
        let (url, hits) = serve_sequence(vec![
            http_ok(b"hello-web-resource", "image/png"),
            b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_vec(),
            http_ok(&[7u8; 64], "application/octet-stream"),
        ]);

        let mut builder = WebResourcesBuilder::new();
        builder
            .with_http(
                HttpResourceOptions::default()
                    .allow_insecure_http(true)
                    .with_timeout(Duration::from_secs(5))
                    .with_header("X-Test", "1"),
            )
            .with_max_cache_bytes(1024);
        let loader = builder.build();
        let token = CancellationToken::none();

        // First fetch hits server; second hits memory cache.
        let lease1 = block_on(loader.load(WebResourceRequest::parse(&url).unwrap(), &token)).unwrap();
        assert_eq!(lease1.as_bytes(), b"hello-web-resource");
        assert_eq!(lease1.content_type(), Some("image/png"));
        assert_eq!(lease1.payload().etag(), Some("\"v1\""));
        assert_eq!(hits.load(Ordering::SeqCst), 1);

        let lease2 = block_on(loader.load(WebResourceRequest::parse(&url).unwrap(), &token)).unwrap();
        assert_eq!(lease2.as_bytes(), b"hello-web-resource");
        assert_eq!(hits.load(Ordering::SeqCst), 1);

        // Reload bypasses cache -> gets 404 -> NotFound.
        let reload_req = WebResourceRequest::parse(&url)
            .unwrap()
            .with_cache_mode(ResourceCacheMode::Reload);
        let err = block_on(loader.load(reload_req, &token)).unwrap_err();
        assert!(matches!(err, WebResourceError::NotFound(_)), "{err:?}");

        // Size limit exceeded -> SizeLimitExceeded.
        let capped_req = WebResourceRequest::parse(&url)
            .unwrap()
            .with_cache_mode(ResourceCacheMode::NoStore)
            .with_max_size(16);
        let err = block_on(loader.load(capped_req, &token)).unwrap_err();
        assert_eq!(err, WebResourceError::SizeLimitExceeded { limit: 16 });

        // Critical trim clears cache and idle HTTP agent.
        drop(lease1);
        drop(lease2);
        loader.trim_memory(MemoryTrimLevel::Critical);
        assert_eq!(loader.stats().entries, 0);
        scope.dispose();
    }

    #[cfg(feature = "disk-cache")]
    #[test]
    fn disk_cache_persists_across_loader_restarts() {
        let scope = FerroLocator::enter_scope();
        let dir = std::env::temp_dir().join(format!(
            "ferroui-web-res-disk-test-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let (url, hits) = serve_sequence(vec![http_ok(b"persisted-payload", "font/woff2")]);

        // Loader 1 populates disk cache.
        {
            let mut b1 = WebResourcesBuilder::new();
            b1.with_http(HttpResourceOptions::default().allow_insecure_http(true))
                .with_disk_cache(DiskCacheOptions::new(&dir));
            let l1 = b1.build();
            let lease = block_on(l1.load(WebResourceRequest::parse(&url).unwrap(), &CancellationToken::none())).unwrap();
            assert_eq!(lease.as_bytes(), b"persisted-payload");
            assert_eq!(hits.load(Ordering::SeqCst), 1);
            // Give background disk write a brief moment to complete.
            std::thread::sleep(Duration::from_millis(80));
        }

        // Loader 2 reads directly from disk without hitting the server again!
        {
            let mut b2 = WebResourcesBuilder::new();
            b2.with_http(HttpResourceOptions::default().allow_insecure_http(true))
                .with_disk_cache(DiskCacheOptions::new(&dir));
            let l2 = b2.build();
            let lease = block_on(l2.load(WebResourceRequest::parse(&url).unwrap(), &CancellationToken::none())).unwrap();
            assert_eq!(lease.as_bytes(), b"persisted-payload");
            assert_eq!(lease.content_type(), Some("font/woff2"));
            assert_eq!(lease.payload().etag(), Some("\"v1\""));
            assert_eq!(hits.load(Ordering::SeqCst), 1);
        }

        let _ = std::fs::remove_dir_all(&dir);
        scope.dispose();
    }
}
