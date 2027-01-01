use crate::media::immutable::ImmutableImageBrush;
use crate::media::ref_adapter::RefAdapter;
use crate::media::{BrushImpl, BrushImplExt, IImageBrushSource, IImmutableBrush, ServerBrushFactory, TileBrush};
use crate::reactive::Subscription;
use crate::rendering::composition::server::ServerCompositionSimpleImageBrush;
use crate::rendering::composition::transport::BatchStreamWriter;
use crate::rendering::composition::Compositor;
use crate::{
    ferro_class, ferro_property, instantiate, FerroObjectImpl, FerroObjectImplExt, FerroProperty,
    FerroPropertyChangedEventArgs, Ref, StyledProperty,
};
use std::cell::RefCell;
use std::rc::Rc;

/// Paints an area with an image.
#[repr(C)]
pub struct ImageBrush {
    base: TileBrush,
    source_subscription: RefCell<Option<Subscription>>,
}

ferro_class!(ImageBrush: TileBrush);
crate::ferro_class_info!(ImageBrush { new: ImageBrush::new });

crate::ferro_overrides! { impl FerroObjectImpl for ImageBrush {
    binding_reactions: |property| (property.name() == "Source").into();

    fn on_property_changed(this: &Self, change: &FerroPropertyChangedEventArgs<'_>) {
        if change.property() == Self::source_property().as_property() {
            if let Some(previous) = this.source_subscription.borrow_mut().take() {
                previous.dispose();
            }
            if let Some(source) = this.source() {
                if let Some(affects_render) = source.as_affects_render() {
                    let weak = this.to_ref().downgrade();
                    let sub = Subscription::new(affects_render.invalidated(Rc::new(move || {
                        if let Some(brush) = weak.upgrade() {
                            brush.register_for_serialization();
                            brush.raise_invalidated();
                        }
                    })));
                    *this.source_subscription.borrow_mut() = Some(sub);
                }
            }
        }
        Self::parent_on_property_changed(this, change);
    }
} }

#[crate::ferro_override]
impl BrushImpl for ImageBrush {
    fn to_brush_interface(this: &Self) -> std::rc::Rc<dyn crate::media::IBrush> {
        std::rc::Rc::new(crate::media::ref_adapter::RefAdapter(this.to_ref()))
    }

    fn factory(_this: &Self) -> Option<ServerBrushFactory> {
        Some(|c| ServerCompositionSimpleImageBrush::new(c))
    }

    fn serialize_changes(this: &Self, c: &Compositor, writer: &mut BatchStreamWriter<'_>) {
        Self::parent_serialize_changes(this, c, writer);
        let cloned_ref = this.source().and_then(|source| source.clone_bitmap_ref());
        writer.write_value(cloned_ref);
    }
}

crate::ferro_properties! { impl ImageBrush {
    ferro_property!(pub fn source_property() -> StyledProperty<Option<Rc<dyn IImageBrushSource>>> {
        FerroProperty::register::<ImageBrush, _>("Source", None)
    });
} }

impl ImageBrush {
    /// Creates the class data.
    pub fn construct() -> Self {
        Self { base: TileBrush::construct(), source_subscription: RefCell::new(None) }
    }

    pub fn new() -> Ref<Self> {
        instantiate(Self::construct())
    }

    /// Creates a brush that draws `source`.
    pub fn with_source(source: Option<Rc<dyn IImageBrushSource>>) -> Ref<Self> {
        let result = Self::new();
        result.set_source(source);
        result
    }

    /// The image to draw.
    pub fn source(&self) -> Option<Rc<dyn IImageBrushSource>> {
        self.get_value(Self::source_property())
    }

    pub fn set_source(&self, value: Option<Rc<dyn IImageBrushSource>>) {
        self.set_value(Self::source_property(), value)
    }

    /// Creates an immutable clone of the brush.
    pub fn to_immutable(&self) -> Rc<dyn IImmutableBrush> {
        Rc::new(ImmutableImageBrush::from_brush(&RefAdapter(self.to_ref())))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::media::{AlignmentX, BrushExtensions, IBrush, Stretch, TileMode};
    
    use crate::utilities::RefCounted;
    use crate::RelativeRect;
    use std::cell::Cell;

    struct MockSource;

    impl IImageBrushSource for MockSource {
        fn bitmap(&self) -> Option<&RefCounted<crate::platform::SharedBitmapImpl>> {
            None
        }
    }

    #[test]
    fn changing_source_raises_invalidated() {
        let bitmap1: Rc<dyn IImageBrushSource> = Rc::new(MockSource);
        let bitmap2: Rc<dyn IImageBrushSource> = Rc::new(MockSource);
        let target = ImageBrush::with_source(Some(bitmap1));

        let raised = Rc::new(Cell::new(false));
        let r = raised.clone();
        target.invalidated(move || r.set(true)).detach();
        target.set_source(Some(bitmap2));
        assert!(raised.get());
    }

    // --- not from upstream ---

    #[test]
    fn setting_the_same_source_does_not_raise_invalidated() {
        let bitmap: Rc<dyn IImageBrushSource> = Rc::new(MockSource);
        let target = ImageBrush::with_source(Some(bitmap.clone()));
        let raised = Rc::new(Cell::new(false));
        let r = raised.clone();
        target.invalidated(move || r.set(true)).detach();
        target.set_source(Some(bitmap));
        assert!(!raised.get());
    }

    #[test]
    fn defaults_interfaces_and_immutable_copy() {
        let source: Rc<dyn IImageBrushSource> = Rc::new(MockSource);
        let target = ImageBrush::with_source(Some(source.clone()));
        assert_eq!(AlignmentX::Center, target.alignment_x());
        assert_eq!(RelativeRect::FILL, target.destination_rect());
        assert_eq!(RelativeRect::FILL, target.source_rect());
        assert_eq!(Stretch::Uniform, target.stretch());
        assert_eq!(TileMode::None, target.tile_mode());

        target.set_tile_mode(TileMode::FlipXY);
        target.set_opacity(0.5);

        let brush: Rc<dyn IBrush> = target.clone().into();
        assert!(brush.as_solid_color_brush().is_none());
        assert_eq!(TileMode::FlipXY, brush.as_tile_brush().unwrap().tile_mode());
        assert!(*brush.as_image_brush().unwrap().source().unwrap() == *source);
        assert!(brush.as_mutable_brush().is_some());
        assert!(brush.as_scene_brush().is_none());

        let immutable = BrushExtensions::to_immutable(&brush);
        target.set_tile_mode(TileMode::Tile);
        let image = immutable.as_image_brush().unwrap();
        assert_eq!(TileMode::FlipXY, image.tile_mode());
        assert_eq!(0.5, image.opacity());
        assert_eq!(Stretch::Uniform, image.stretch());
        assert!(*image.source().unwrap() == *source);
        assert!(immutable.as_mutable_brush().is_none());
    }
}
