//! Markup through the ABI (`ferro_markup_load`, `ferro_markup_find`, #1490).

use super::support::*;
use crate::*;

fn load(text: &str) -> FerroHandle {
    // SAFETY: a pointer and the length of a Rust string.
    unsafe { ferro_markup_load(text.as_ptr().cast(), text.len() as i64) }
}

fn find(root: FerroHandle, name: &str) -> FerroHandle {
    // SAFETY: a pointer and the length of a Rust string.
    unsafe { ferro_markup_find(root, name.as_ptr().cast(), name.len() as i64) }
}

#[cfg(not(feature = "markup"))]
#[test]
fn without_the_feature_markup_is_not_supported() {
    ui(|| {
        assert_eq!(load("<StackPanel xmlns=\"https://github.com/ferroui\" />"), 0);
        assert_eq!(ferro_last_error_code(), FERRO_NOT_SUPPORTED, "{}", last_error());
        let panel = create("StackPanel");
        assert_eq!(find(panel, "anything"), 0);
        assert_eq!(ferro_last_error_code(), FERRO_NOT_SUPPORTED);
        // A handle that is not valid is reported before the missing feature.
        assert_eq!(find(0, "anything"), 0);
        assert_eq!(ferro_last_error_code(), FERRO_BAD_HANDLE);
        assert_eq!(ferro_release(panel), FERRO_OK);
    });
}

#[cfg(feature = "markup")]
const MARKUP: &str = r#"<StackPanel xmlns="https://github.com/ferroui"
            xmlns:x="http://schemas.microsoft.com/winfx/2006/xaml">
  <TextBlock x:Name="Title" Text="Hello from markup" FontSize="18" />
  <Button Name="Go" Content="Go" />
</StackPanel>"#;

#[cfg(feature = "markup")]
#[test]
fn markup_loads_into_objects_and_its_named_elements_are_found() {
    ui(|| {
        let root = load(MARKUP);
        assert_ne!(root, 0, "{}", last_error());
        assert_eq!(ferro_type_of(root), type_id("StackPanel"));
        let title = find(root, "Title");
        assert_ne!(title, 0, "{}", last_error());
        assert_eq!(ferro_type_of(title), type_id("TextBlock"));
        assert_eq!(get_str(title, "Text").as_deref(), Ok("Hello from markup"));
        assert_eq!(get_f64(title, "FontSize"), Ok(18.0));
        let go = find(root, "Go");
        assert_ne!(go, 0, "{}", last_error());
        assert_eq!(ferro_type_of(go), type_id("Button"));
        // The handle of a named element is the handle of the object: found twice, counted twice.
        assert_eq!(find(root, "Go"), go);
        assert_eq!(ferro_release(go), FERRO_OK);
        assert_eq!(find(root, "Missing"), 0);
        assert_eq!(ferro_last_error_code(), FERRO_NOT_FOUND);
        for handle in [go, title, root] {
            assert_eq!(ferro_release(handle), FERRO_OK);
        }
    });
}

#[cfg(feature = "markup")]
#[test]
fn markup_that_does_not_load_reports_where() {
    ui(|| {
        assert_eq!(load("<StackPanel xmlns=\"https://github.com/ferroui\"><NoSuchControl /></StackPanel>"), 0);
        assert_eq!(ferro_last_error_code(), FERRO_INVALID_VALUE);
        assert!(last_error().contains("NoSuchControl"), "{}", last_error());
        assert_eq!(load("<StackPanel"), 0);
        assert_eq!(ferro_last_error_code(), FERRO_INVALID_VALUE);
        // An object made in code has no name scope.
        let panel = create("StackPanel");
        assert_eq!(find(panel, "Title"), 0);
        assert_eq!(ferro_last_error_code(), FERRO_TYPE_MISMATCH);
        assert_eq!(ferro_release(panel), FERRO_OK);
    });
}
