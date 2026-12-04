//! Bundled TextMate resources, indexed by package-relative path.

#[cfg(not(target_arch = "wasm32"))]
use std::{io::Read, sync::OnceLock};

#[cfg(not(target_arch = "wasm32"))]
enum ResourceSource {
    Plain(&'static str),
    Deflated {
        bytes: &'static [u8],
        length: usize,
        text: OnceLock<String>,
    },
}

#[cfg(not(target_arch = "wasm32"))]
impl ResourceSource {
    fn text(&'static self) -> &'static str {
        match self {
            Self::Plain(text) => text,
            Self::Deflated { bytes, length, text } => text.get_or_init(|| {
                let mut source = String::with_capacity(*length);
                flate2::read::DeflateDecoder::new(*bytes)
                    .read_to_string(&mut source)
                    .expect("decode bundled TextMate syntax");
                assert_eq!(source.len(), *length, "incomplete bundled TextMate syntax");
                source
            }),
        }
    }
}

include!(concat!(env!("OUT_DIR"), "/resources.rs"));

/// Resource text from the original table for callers loading an entire bundle.
pub fn raw_resource(path: &str) -> Option<&'static str> {
    let index = RESOURCES.binary_search_by_key(&path, |(name, _)| *name).ok()?;
    Some(RESOURCES[index].1)
}

/// Resource text at the exact, package-relative path. Native syntax files are
/// decoded on the first lookup and reused for the lifetime of the program.
pub fn resource(path: &str) -> Option<&'static str> {
    #[cfg(target_arch = "wasm32")]
    {
        raw_resource(path)
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let index = NATIVE_RESOURCES.binary_search_by_key(&path, |(name, _)| *name).ok()?;
        Some(NATIVE_RESOURCES[index].1.text())
    }
}

/// Paths in the bundle without loading any resource contents.
pub fn resource_names() -> impl Iterator<Item = &'static str> {
    #[cfg(target_arch = "wasm32")]
    let entries = RESOURCES;
    #[cfg(not(target_arch = "wasm32"))]
    let entries = &NATIVE_RESOURCES;
    entries.iter().map(|(name, _)| *name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resource_lookup_preserves_the_original_bundle() {
        assert!(resource_names().eq(RESOURCES.iter().map(|(name, _)| *name)));
        for &(name, source) in RESOURCES {
            let first = resource(name).unwrap();
            assert_eq!(first, source, "{name}");
            assert_eq!(raw_resource(name), Some(source), "{name}");
            assert!(std::ptr::eq(first, resource(name).unwrap()), "{name}");
        }
        assert_eq!(resource("nonexistent.json"), None);
    }
}
