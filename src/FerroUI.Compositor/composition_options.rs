/// Options of the composition renderer.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CompositionOptions {
    /// Enables more accurate tracking of dirty rects by utilizing regions if
    /// supported by the underlying drawing context. `None` turns it on: only
    /// `Some(false)` keeps the single dirty rectangle (a deviation, see
    /// docs/porting/desktop-performance.md section 9.10).
    pub use_region_dirty_rect_clipping: Option<bool>,
    /// The maximum number of dirty rects to track when region clip is in
    /// use. Setting this to zero or a negative value removes the smarter
    /// algorithm and uses the underlying drawing context region support
    /// directly. Without a value, and without one for
    /// `dirty_rect_merge_eagerness`, the compositor chooses the rectangles of
    /// each frame by what changed and what another rectangle costs the target
    /// (docs/porting/desktop-performance.md, section 9.150).
    pub max_dirty_rects: Option<i32>,
    /// Controls the eagerness of merging dirty rects. Unstable: the default
    /// is subject to change.
    pub dirty_rect_merge_eagerness: Option<f64>,
    /// Enforces dirty contents to be rendered into an extra intermediate
    /// surface before being applied onto the saved frame.
    pub use_save_layer_root_clip: Option<bool>,
    /// Enables render-thread front-to-back opaque visual occlusion culling via
    /// [`crate::PixelRegion::difference_ltrb`] (#2497). Enabled by default (`None`
    /// or `Some(true)`); set `Some(false)` to disable occlusion culling.
    pub use_opaque_occlusion_culling: Option<bool>,
}

impl CompositionOptions {
    /// Whether a target tracks its dirty area as a set of rectangles clipped
    /// with a region, when the drawing context supports regions. On unless
    /// `use_region_dirty_rect_clipping` is `Some(false)`.
    pub fn region_dirty_rect_clipping(&self) -> bool {
        self.use_region_dirty_rect_clipping != Some(false)
    }

    /// Whether the render thread skips visuals completely covered by opaque
    /// foreground visuals (#2497). On unless `use_opaque_occlusion_culling` is
    /// `Some(false)`.
    pub fn opaque_occlusion_culling(&self) -> bool {
        self.use_opaque_occlusion_culling != Some(false)
    }
}

#[cfg(test)]
mod tests {
    use super::CompositionOptions;

    #[test]
    fn region_dirty_rect_clipping_is_on_unless_turned_off() {
        assert!(CompositionOptions::default().region_dirty_rect_clipping());
        let on = CompositionOptions { use_region_dirty_rect_clipping: Some(true), ..Default::default() };
        assert!(on.region_dirty_rect_clipping());
        let off = CompositionOptions { use_region_dirty_rect_clipping: Some(false), ..Default::default() };
        assert!(!off.region_dirty_rect_clipping());
    }

    #[test]
    fn opaque_occlusion_culling_is_on_unless_turned_off() {
        assert!(CompositionOptions::default().opaque_occlusion_culling());
        let on = CompositionOptions { use_opaque_occlusion_culling: Some(true), ..Default::default() };
        assert!(on.opaque_occlusion_culling());
        let off = CompositionOptions { use_opaque_occlusion_culling: Some(false), ..Default::default() };
        assert!(!off.opaque_occlusion_culling());
    }
}
