//! Transform operation lists: parsing and interpolation of CSS-like
//! transform strings.

pub use ferroui_rendering_contracts::media::transformation::{
    DataLayout, InterpolationUtilities, OperationType, RotateLayout, ScaleLayout, SkewLayout, TransformOperation,
    TransformOperations, TransformOperationsBuilder, TransformParser, TranslateLayout,
};

#[cfg(test)]
mod tests {
    use crate::media::{TransformGroup, TranslateTransform};
    use crate::Matrix;

    #[test]
    fn transform_group_invalidates_when_child_collection_changes() {
        let group = TransformGroup::new();
        let transform = TranslateTransform::with_offset(10.0, 0.0);
        assert_eq!(Matrix::IDENTITY, group.value());
        group.children().add(transform.clone().upcast());
        assert_ne!(Matrix::IDENTITY, group.value());
        group.children().clear();
        assert_eq!(Matrix::IDENTITY, group.value());
        group.set_children(crate::media::Transforms::from_items([transform.upcast()]));
        assert_ne!(Matrix::IDENTITY, group.value());
    }
}
