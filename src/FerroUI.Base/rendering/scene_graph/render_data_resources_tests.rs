//! Port of `Rendering/SceneGraph/RenderDataResourcesTests.cs`.
//!
//! The table holds the typed resources of render data rather than any
//! object; the plain objects of upstream are custom draw operations, a
//! resource kind that has no value equality.

use super::scene_graph_test_support::TestCustomOperation;
use crate::rendering::composition::drawing::{RenderDataResource, RenderDataResources, NULL_HANDLE};
use crate::rendering::scene_graph::ICustomDrawOperation;
use crate::{Point, Rect};

fn new_object() -> std::sync::Arc<dyn ICustomDrawOperation> {
    TestCustomOperation::new()
}

fn resource(object: &std::sync::Arc<dyn ICustomDrawOperation>) -> Option<RenderDataResource> {
    Some(RenderDataResource::CustomDrawOperation(object.clone()))
}

fn is_same(resource: Option<&RenderDataResource>, object: &std::sync::Arc<dyn ICustomDrawOperation>) -> bool {
    matches!(resource, Some(RenderDataResource::CustomDrawOperation(stored)) if std::sync::Arc::ptr_eq(stored, object))
}

#[test]
fn intern_null_returns_null_handle() {
    let mut resources = RenderDataResources::default();
    assert_eq!(NULL_HANDLE, resources.intern(None));
    assert_eq!(0, resources.count());
}

#[test]
fn intern_same_reference_returns_same_handle() {
    let mut resources = RenderDataResources::default();
    let obj = new_object();

    let first = resources.intern(resource(&obj));
    let second = resources.intern(resource(&obj));

    assert_eq!(first, second);
    assert_eq!(1, resources.count());
}

#[test]
fn intern_distinct_references_return_distinct_handles() {
    let mut resources = RenderDataResources::default();
    let a = resources.intern(resource(&new_object()));
    let b = resources.intern(resource(&new_object()));

    assert_ne!(a, b);
    assert_eq!(2, resources.count());
}

#[test]
fn intern_equal_but_distinct_references_return_distinct_handles() {
    let mut resources = RenderDataResources::default();
    let a = resources.intern(resource(&equal_by_value()));
    let b = resources.intern(resource(&equal_by_value()));

    assert_ne!(a, b);
    assert_eq!(2, resources.count());
}

#[test]
fn indexer_returns_interned_resource() {
    let mut resources = RenderDataResources::default();
    let obj = new_object();

    let handle = resources.intern(resource(&obj));

    assert!(is_same(resources.get(handle), &obj));
}

#[test]
fn indexer_null_handle_returns_null() {
    let mut resources = RenderDataResources::default();
    resources.intern(resource(&new_object()));

    assert!(resources.get(NULL_HANDLE).is_none());
}

#[test]
fn append_deserialized_appends_without_deduplication() {
    let mut resources = RenderDataResources::default();
    let obj = new_object();

    let first = resources.append_deserialized(RenderDataResource::CustomDrawOperation(obj.clone()));
    let second = resources.append_deserialized(RenderDataResource::CustomDrawOperation(obj.clone()));

    assert_ne!(first, second);
    assert_eq!(2, resources.count());
    assert!(is_same(resources.get(first), &obj));
    assert!(is_same(resources.get(second), &obj));
}

/// Not from upstream: two resources have their place in the table, and the third takes that of three.
#[test]
fn the_third_resource_makes_room_for_three() {
    let mut resources = RenderDataResources::default();
    let rooms = [2, 2, 3, 4].map(|expected| {
        resources.intern(resource(&new_object()));
        (resources.room(), expected)
    });
    assert!(rooms.iter().all(|(room, expected)| room == expected), "{rooms:?}");
    // One that is there already takes none.
    let mut resources = RenderDataResources::default();
    let known = [new_object(), new_object()];
    for object in known.iter().chain(&known) {
        resources.intern(resource(object));
    }
    assert_eq!((2, 2), (resources.count(), resources.room()));
}

#[test]
fn dispose_resets_the_table() {
    let mut resources = RenderDataResources::default();
    resources.intern(resource(&new_object()));

    resources.dispose();

    assert_eq!(0, resources.count());
}

/// `new EqualByValue()`: an object equal to every other object of its
/// kind. Custom draw operations compare with `equals`.
fn equal_by_value() -> std::sync::Arc<dyn ICustomDrawOperation> {
    struct EqualByValue;

    impl ICustomDrawOperation for EqualByValue {
        fn bounds(&self) -> Rect {
            Rect::default()
        }
        fn hit_test(&self, _p: Point) -> bool {
            false
        }
        fn render(&self, _context: &mut crate::media::ImmediateDrawingContext<'_>) {}
        // Equal to every operation: only `EqualByValue` instances are
        // compared in the test.
        fn equals(&self, _other: &dyn ICustomDrawOperation) -> bool {
            true
        }
        fn dispose(&self) {}
    }

    std::sync::Arc::new(EqualByValue)
}

#[test]
fn bitmap_interning_and_same_recording_use_underlying_bitmap_identity() {
    use crate::media::imaging::BitmapEncoderOptions;
    use crate::platform::{IBitmapImpl, SharedBitmapImpl};
    use crate::rendering::composition::drawing::RenderDataStream;
    use crate::utilities::RefCountable;
    use crate::{PixelSize, Vector};
    use std::io::Write;
    use std::sync::Arc;

    struct DummyBitmap;
    impl IBitmapImpl for DummyBitmap {
        fn dpi(&self) -> Vector {
            Vector::new(96.0, 96.0)
        }
        fn pixel_size(&self) -> PixelSize {
            PixelSize::new(32, 32)
        }
        fn version(&self) -> i32 {
            1
        }
        fn save(&self, _stream: &mut dyn Write, _options: &BitmapEncoderOptions) -> std::io::Result<()> {
            Ok(())
        }
        fn dispose(&self) {}
        fn as_any(&self) -> &dyn std::any::Any {
            self
        }
    }

    let raw_a: Arc<SharedBitmapImpl> = Arc::new(DummyBitmap);
    let bmp_a = RefCountable::create(raw_a, || {});
    let raw_b: Arc<SharedBitmapImpl> = Arc::new(DummyBitmap);
    let bmp_b = RefCountable::create(raw_b, || {});

    let mut s1 = RenderDataStream::new();
    s1.draw_bitmap(Some(bmp_a.clone_ref()), 1.0, Rect::new(0.0, 0.0, 32.0, 32.0), Rect::new(0.0, 0.0, 32.0, 32.0));
    s1.draw_bitmap(Some(bmp_a.clone_ref()), 1.0, Rect::new(0.0, 0.0, 32.0, 32.0), Rect::new(32.0, 0.0, 32.0, 32.0));
    assert_eq!(1, s1.resource_count(), "repeated draws of the same bitmap must deduplicate");
    assert!(s1.has_retained_resources());

    let mut s2 = RenderDataStream::new();
    s2.draw_bitmap(Some(bmp_a.clone_ref()), 1.0, Rect::new(0.0, 0.0, 32.0, 32.0), Rect::new(0.0, 0.0, 32.0, 32.0));
    s2.draw_bitmap(Some(bmp_a.clone_ref()), 1.0, Rect::new(0.0, 0.0, 32.0, 32.0), Rect::new(32.0, 0.0, 32.0, 32.0));
    assert!(s1.same_recording(&s2), "identical bitmap recordings must compare equal");

    let mut s3 = RenderDataStream::new();
    s3.draw_bitmap(Some(bmp_b.clone_ref()), 1.0, Rect::new(0.0, 0.0, 32.0, 32.0), Rect::new(0.0, 0.0, 32.0, 32.0));
    s3.draw_bitmap(Some(bmp_b.clone_ref()), 1.0, Rect::new(0.0, 0.0, 32.0, 32.0), Rect::new(32.0, 0.0, 32.0, 32.0));
    assert!(!s1.same_recording(&s3), "distinct bitmaps must not compare equal");
}
