//! The pointer of the iPad over the controls of the framework (#1861): a
//! `UIPointerInteraction` on the view asks the framework for the element
//! under the pointer. Over a button (`Button` and the controls derived from
//! it: toggle buttons, check boxes, radio buttons, toggle switches, the
//! buttons of a split button) or an element with the `Hand` cursor (a
//! hyperlink), the pointer morphs to the rounded rectangle of the control;
//! over text (an element with the `IBeam` cursor: text boxes, selectable
//! text) it becomes a vertical beam as tall as a line of its font; over
//! anything else it is the system pointer. The shape is a pointer style
//! only, without a preview of a view: the framework keeps drawing the hover
//! state of the control on the GPU.

use ferroui_base::input::StandardCursorType;
use ferroui_base::Rect;

/// What the pointer is over.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PointerKind {
    /// A button or a link: the pointer morphs to its rounded rectangle.
    Button,
    /// Text: the pointer is a vertical beam.
    Text,
}

/// The kind of pointer of an element's cursor; nothing for the others.
pub fn kind_of_cursor(cursor_type: StandardCursorType) -> Option<PointerKind> {
    match cursor_type {
        StandardCursorType::Hand => Some(PointerKind::Button),
        StandardCursorType::Ibeam => Some(PointerKind::Text),
        _ => None,
    }
}

/// The shape of the pointer over an element.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PointerShape {
    /// A rounded rectangle, in points of the view.
    RoundedRect { rect: Rect, corner_radius: f64 },
    /// A vertical beam of this length.
    Beam { length: f64 },
}

/// The corner radius of a control that has none.
pub const DEFAULT_CORNER_RADIUS: f64 = 8.0;
/// How much taller than its font size a line of text is.
pub const LINE_HEIGHT_FACTOR: f64 = 1.25;

/// The shape of the pointer of `kind` over an element with the bounds
/// `rect` (in points of the view), the corner radius `corner_radius` and the
/// font size `font_size`. The corner radius is at most half the shorter
/// side; a control without one takes the default.
pub fn pointer_shape(kind: PointerKind, rect: Rect, corner_radius: f64, font_size: f64) -> PointerShape {
    match kind {
        PointerKind::Button => {
            let corner_radius = if corner_radius > 0.0 { corner_radius } else { DEFAULT_CORNER_RADIUS };
            let corner_radius = corner_radius.min(rect.width.min(rect.height) / 2.0).max(0.0);
            PointerShape::RoundedRect { rect, corner_radius }
        }
        PointerKind::Text => {
            let font_size = if font_size > 0.0 { font_size } else { 14.0 };
            PointerShape::Beam { length: (font_size * LINE_HEIGHT_FACTOR).round() }
        }
    }
}

#[cfg(target_os = "ios")]
pub use uikit::IosPointerInteraction;

#[cfg(target_os = "ios")]
mod uikit {
    use super::*;
    use crate::extensions::to_cg_rect;
    use crate::ferro_view::FerroView;
    use crate::stubs::standard_cursor_type;
    use ferroui_base::{Point, Ref, Visual};
    use ferroui_controls::primitives::TemplatedControl;
    use ferroui_controls::Button;
    use objc2::rc::{Retained, Weak};
    use objc2::runtime::{NSObject, NSObjectProtocol, ProtocolObject};
    use objc2::{define_class, msg_send, DefinedClass, MainThreadMarker, MainThreadOnly};
    use objc2_foundation::NSString;
    use objc2_ui_kit::{
        UIAxis, UIDevice, UIPointerInteraction, UIPointerInteractionDelegate, UIPointerRegion,
        UIPointerRegionRequest, UIPointerShape, UIPointerStyle, UIUserInterfaceIdiom, UIView,
    };
    use std::cell::Cell;

    /// The instance variables of the delegate.
    struct PointerDelegateIvars {
        view: Weak<FerroView>,
        /// The shape of the region last given to UIKit.
        shape: Cell<Option<PointerShape>>,
    }

    define_class!(
        // SAFETY: `NSObject` may be subclassed; the class does not
        // implement `Drop`. The methods have the signatures the protocol
        // declares.
        #[unsafe(super(NSObject))]
        #[thread_kind = MainThreadOnly]
        #[name = "FerroPointerDelegate"]
        #[ivars = PointerDelegateIvars]
        struct PointerDelegate;

        unsafe impl NSObjectProtocol for PointerDelegate {}

        unsafe impl UIPointerInteractionDelegate for PointerDelegate {
            // The bodies are methods of their own: `method_id` wraps the body of the method it
            // marks, so an early `return` or `?` in it would leave that wrapper.
            #[unsafe(method_id(pointerInteraction:regionForRequest:defaultRegion:))]
            fn region(
                &self,
                _interaction: &UIPointerInteraction,
                request: &UIPointerRegionRequest,
                _default_region: &UIPointerRegion,
            ) -> Option<Retained<UIPointerRegion>> {
                self.region_for(request)
            }

            #[unsafe(method_id(pointerInteraction:styleForRegion:))]
            fn style(&self, _interaction: &UIPointerInteraction, _region: &UIPointerRegion) -> Option<Retained<UIPointerStyle>> {
                self.style_for_shape()
            }
        }
    );

    impl PointerDelegate {
        /// The region of the element under the pointer of `request`, or none for the system
        /// pointer (the shape is kept for the style UIKit asks for next).
        fn region_for(&self, request: &UIPointerRegionRequest) -> Option<Retained<UIPointerRegion>> {
            let mtm = MainThreadMarker::from(self);
            let location = request.location();
            let target = self.ivars().view.load().and_then(|view| target_at(&view, Point::new(location.x, location.y)));
            let Some((shape, element)) = target else {
                // The system pointer.
                self.ivars().shape.set(None);
                return None;
            };
            self.ivars().shape.set(Some(shape));
            let rect = match shape {
                PointerShape::RoundedRect { rect, .. } => rect,
                PointerShape::Beam { .. } => element,
            };
            // The identifier tells the regions of two elements apart.
            let identifier = NSString::from_str(&format!("{:?}:{}:{}:{}:{}", shape_kind(shape), rect.x, rect.y, rect.width, rect.height));
            let identifier: &ProtocolObject<dyn NSObjectProtocol> = ProtocolObject::from_ref(&*identifier);
            // SAFETY: the identifier is a string, which UIKit compares
            // with `isEqual:`.
            Some(unsafe { UIPointerRegion::regionWithRect_identifier(to_cg_rect(rect), Some(identifier), mtm) })
        }

        /// The style of the shape of the last region.
        fn style_for_shape(&self) -> Option<Retained<UIPointerStyle>> {
            let mtm = MainThreadMarker::from(self);
            let shape = match self.ivars().shape.get()? {
                PointerShape::RoundedRect { rect, corner_radius } => {
                    UIPointerShape::shapeWithRoundedRect_cornerRadius(to_cg_rect(rect), corner_radius, mtm)
                }
                PointerShape::Beam { length } => UIPointerShape::beamWithPreferredLength_axis(length, UIAxis::Vertical, mtm),
            };
            Some(UIPointerStyle::styleWithShape_constrainedAxes(&shape, UIAxis(0)))
        }
    }

    fn shape_kind(shape: PointerShape) -> PointerKind {
        match shape {
            PointerShape::RoundedRect { .. } => PointerKind::Button,
            PointerShape::Beam { .. } => PointerKind::Text,
        }
    }

    /// The shape of the pointer over the element at `point`, and the bounds
    /// of that element in the view; nothing over an element that keeps the
    /// system pointer.
    fn target_at(view: &FerroView, point: Point) -> Option<(PointerShape, Rect)> {
        let top_level = view.top_level();
        let element = top_level.input_hit_test(point)?;
        let mut current: Option<Ref<Visual>> = Some(element.upcast::<Visual>());
        while let Some(visual) = current {
            let kind = if visual.is::<Button>() {
                Some(PointerKind::Button)
            } else {
                visual
                    .cast::<ferroui_base::input::InputElement>()
                    .and_then(|element| element.cursor())
                    .and_then(|cursor| standard_cursor_type(&**cursor.platform_impl()))
                    .and_then(kind_of_cursor)
            };
            if let Some(kind) = kind {
                let size = visual.bounds();
                let rect = visual
                    .transform_to_visual(&top_level)
                    .map(|transform| Rect::new(0.0, 0.0, size.width, size.height).transform_to_aabb(transform))?;
                let control = visual.cast::<TemplatedControl>();
                let corner_radius = control.as_ref().map_or(0.0, |control| control.corner_radius().top_left);
                let font_size = control.as_ref().map_or(0.0, |control| control.font_size());
                return Some((pointer_shape(kind, rect, corner_radius, font_size), rect));
            }
            current = visual.visual_parent();
        }
        None
    }

    /// The pointer interaction of a view, on the iPad.
    pub struct IosPointerInteraction {
        _delegate: Retained<PointerDelegate>,
        _interaction: Retained<UIPointerInteraction>,
    }

    impl IosPointerInteraction {
        /// Adds the pointer interaction to `view` on an iPad; nothing on
        /// devices without a pointer.
        pub fn attach(view: &FerroView) -> Option<Self> {
            let mtm = MainThreadMarker::from(view);
            if UIDevice::currentDevice(mtm).userInterfaceIdiom() != UIUserInterfaceIdiom::Pad {
                return None;
            }
            let delegate = mtm.alloc::<PointerDelegate>().set_ivars(PointerDelegateIvars {
                view: Weak::from_retained(&objc2::Message::retain(view)),
                shape: Cell::new(None),
            });
            // SAFETY: `init` of `NSObject`, on the object that was just
            // allocated and whose instance variables are set.
            let delegate: Retained<PointerDelegate> = unsafe { msg_send![super(delegate), init] };
            let interaction =
                UIPointerInteraction::initWithDelegate(mtm.alloc(), Some(ProtocolObject::from_ref(&*delegate)));
            let ui_view: &UIView = view;
            ui_view.addInteraction(ProtocolObject::from_ref(&*interaction));
            Some(Self { _delegate: delegate, _interaction: interaction })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_are_buttons_and_text_is_a_beam() {
        assert_eq!(Some(PointerKind::Button), kind_of_cursor(StandardCursorType::Hand));
        assert_eq!(Some(PointerKind::Text), kind_of_cursor(StandardCursorType::Ibeam));
        assert_eq!(None, kind_of_cursor(StandardCursorType::Arrow));
        assert_eq!(None, kind_of_cursor(StandardCursorType::SizeWestEast));
    }

    #[test]
    fn a_button_is_its_rounded_rectangle() {
        let rect = Rect::new(10.0, 20.0, 120.0, 32.0);
        assert_eq!(PointerShape::RoundedRect { rect, corner_radius: 4.0 }, pointer_shape(PointerKind::Button, rect, 4.0, 14.0));
        // No corner radius: the default.
        assert_eq!(
            PointerShape::RoundedRect { rect, corner_radius: DEFAULT_CORNER_RADIUS },
            pointer_shape(PointerKind::Button, rect, 0.0, 14.0)
        );
        // A pill is no rounder than half its height.
        assert_eq!(PointerShape::RoundedRect { rect, corner_radius: 16.0 }, pointer_shape(PointerKind::Button, rect, 99.0, 14.0));
    }

    #[test]
    fn a_beam_is_a_line_of_the_font() {
        let rect = Rect::new(0.0, 0.0, 200.0, 32.0);
        assert_eq!(PointerShape::Beam { length: 18.0 }, pointer_shape(PointerKind::Text, rect, 0.0, 14.0));
        assert_eq!(PointerShape::Beam { length: 40.0 }, pointer_shape(PointerKind::Text, rect, 0.0, 32.0));
        assert_eq!(PointerShape::Beam { length: 18.0 }, pointer_shape(PointerKind::Text, rect, 0.0, 0.0));
    }
}
