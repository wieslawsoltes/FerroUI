use super::i_dirty_rect_tracker::{
    full_union, pixel_rect_from_rect_unscaled, separate_dirty_rects, separate_pixel_region_rects,
    simplify_dirty_rects, VisualizeRandom, SEPARATE_RECTS,
};
use super::multi_dirty_rect_tracker_c_dirty_region::CDirtyRegion2;
use super::{IDirtyRectCollector, IDirtyRectTracker};
use crate::media::immutable::ImmutableSolidColorBrush;
use crate::media::Color;
use crate::platform::{
    IDrawingContextImpl, IPlatformRenderInterface, IPlatformRenderInterfaceRegion, LtrbPixelRect, LtrbRect,
};
use crate::{PixelRect, PixelRegion, Thickness};
use smallvec::SmallVec;
use std::cell::{Cell, Ref, RefCell};
use std::rc::Rc;

/// Tracks the dirty area as a bounded set of rectangles, merging the ones
/// that waste the least area when the set is full.
pub struct MultiDirtyRectTracker {
    max_overhead: f64,
    regions: RefCell<CDirtyRegion2>,
    clip_region: Rc<dyn IPlatformRenderInterfaceRegion>,
    pixel_region: RefCell<PixelRegion>,
    inflated_rects: RefCell<Vec<LtrbRect>>,
    random: VisualizeRandom,
    combined_rect: Cell<LtrbRect>,
}

impl MultiDirtyRectTracker {
    pub fn new(platform_render: &dyn IPlatformRenderInterface, max_dirty_rects: i32, max_overhead: f64) -> Self {
        Self {
            max_overhead,
            regions: RefCell::new(CDirtyRegion2::new(max_dirty_rects)),
            clip_region: platform_render.create_region(),
            pixel_region: RefCell::new(PixelRegion::new()),
            inflated_rects: RefCell::new(Vec::new()),
            random: VisualizeRandom::new(),
            combined_rect: Cell::new(LtrbRect::default()),
        }
    }

    /// Makes the clip and the combined rectangle of the final rectangles,
    /// which are first made as simple as the area they cover allows.
    fn publish(&self, bounds: LtrbRect) {
        let mut inflated_rects = self.inflated_rects.borrow_mut();
        simplify_dirty_rects(&mut inflated_rects, bounds);
        self.clip_region.reset();
        let mut combined: Option<LtrbRect> = None;
        let mut px_rects: SmallVec<[LtrbPixelRect; 16]> = SmallVec::with_capacity(inflated_rects.len());
        for rect in inflated_rects.iter() {
            let px = pixel_rect_from_rect_unscaled(*rect);
            self.clip_region.add_rect(px);
            px_rects.push(px);
            combined = full_union(combined, Some(*rect));
        }
        self.pixel_region.borrow_mut().set_ltrb_rects(&px_rects);
        self.combined_rect.set(combined.unwrap_or_default());
    }

    /// The dirty rectangles of the last finalized frame, inflated and
    /// clipped to the frame bounds.
    pub fn inflated_rects(&self) -> Ref<'_, [LtrbRect]> {
        Ref::map(self.inflated_rects.borrow(), |rects| rects.as_slice())
    }
}

impl IDirtyRectCollector for MultiDirtyRectTracker {
    fn add_rect(&self, rect: LtrbRect) {
        self.regions.borrow_mut().add(rect);
    }
}

impl IDirtyRectTracker for MultiDirtyRectTracker {
    fn finalize_frame(&self, bounds: LtrbRect) {
        {
            let mut inflated_rects = self.inflated_rects.borrow_mut();
            inflated_rects.clear();
            let mut regions = self.regions.borrow_mut();
            for rect in regions.get_uninflated_dirty_regions() {
                inflated_rects.push(rect.inflate(Thickness::uniform(1.0)).intersect_or_empty(bounds));
            }
        }
        self.publish(bounds);
    }

    fn include(&self, rect: LtrbRect, bounds: LtrbRect) {
        self.inflated_rects.borrow_mut().push(rect.inflate(Thickness::uniform(1.0)).intersect_or_empty(bounds));
        self.publish(bounds);
    }

    fn begin_draw(&self, ctx: &mut dyn IDrawingContextImpl) {
        ctx.push_clip_region(&*self.clip_region);
    }

    fn separate_rects(&self, rects: &mut Vec<LtrbRect>) {
        let inflated = self.inflated_rects.borrow();
        if inflated.len() > SEPARATE_RECTS {
            // Merge lowest-area-waste adjacent bands in PixelRegion instead of
            // collapsing diagonally across the viewport (#2496).
            separate_pixel_region_rects(&self.pixel_region.borrow(), SEPARATE_RECTS, rects);
            return;
        }
        rects.clear();
        rects.extend_from_slice(&inflated);
        drop(inflated);
        separate_dirty_rects(rects);
    }

    fn end_draw(&self, ctx: &mut dyn IDrawingContextImpl) {
        ctx.pop_clip();
    }

    fn is_empty(&self) -> bool {
        self.regions.borrow().is_empty()
    }

    fn intersects(&self, rect: LtrbRect) -> bool {
        self.inflated_rects.borrow().iter().any(|r| r.intersects(rect))
    }

    fn initialize(&self, bounds: LtrbRect) {
        self.regions.borrow_mut().initialize(bounds, self.max_overhead);
        self.inflated_rects.borrow_mut().clear();
        self.clip_region.reset();
        self.pixel_region.borrow_mut().clear();
        self.combined_rect.set(LtrbRect::default());
    }

    fn visualize(&self, context: &mut dyn IDrawingContextImpl) {
        let brush = ImmutableSolidColorBrush::new(Color::new(
            150,
            self.random.next(255) as u8,
            self.random.next(255) as u8,
            self.random.next(255) as u8,
        ));
        context.draw_region(Some(&brush), None, &*self.clip_region);
    }

    fn combined_rect(&self) -> LtrbRect {
        self.combined_rect.get()
    }

    fn copy_rects(&self, rects: &mut Vec<PixelRect>) {
        rects.clear();
        rects.extend(self.clip_region.rects().into_iter().map(|rect| rect.to_pixel_rect()));
    }

    fn copy_uninflated_rects(&self, rects: &mut Vec<LtrbRect>) {
        rects.clear();
        rects.extend_from_slice(self.regions.borrow_mut().get_uninflated_dirty_regions());
    }

    fn collect_dirty_rects(&self, out: &mut SmallVec<[LtrbRect; 16]>) {
        out.clear();
        out.extend_from_slice(&self.inflated_rects.borrow());
    }

    fn dirty_pixel_region(&self) -> PixelRegion {
        self.pixel_region.borrow().clone()
    }
}

#[cfg(test)]
mod tests {
    use super::super::i_dirty_rect_tracker::tests::{MockDrawingContext, MockRenderInterface};
    use super::*;
    use crate::platform::LtrbPixelRect;

    const BOUNDS: LtrbRect = LtrbRect::new(0.0, 0.0, 1000.0, 1000.0);

    #[test]
    fn finalize_inflates_by_one_and_clips_to_bounds() {
        let platform = MockRenderInterface::default();
        let tracker = MultiDirtyRectTracker::new(&platform, 4, 0.0);
        let region = platform.regions.borrow()[0].clone();
        tracker.initialize(BOUNDS);
        assert!(tracker.is_empty());

        tracker.add_rect(LtrbRect::new(0.0, 0.0, 10.0, 10.0));
        tracker.add_rect(LtrbRect::new(500.5, 500.5, 510.2, 520.0));
        assert!(!tracker.is_empty());
        assert!(tracker.inflated_rects().is_empty());

        tracker.finalize_frame(BOUNDS);
        // With no allowed overhead the newest rectangle ends up in the first slot.
        assert_eq!(
            vec![LtrbRect::new(499.0, 499.0, 512.0, 521.0), LtrbRect::new(0.0, 0.0, 11.0, 11.0)],
            tracker.inflated_rects().to_vec()
        );
        assert_eq!(
            vec![LtrbPixelRect::new(499, 499, 512, 521), LtrbPixelRect::new(0, 0, 11, 11)],
            *region.rects.borrow()
        );
        assert_eq!(LtrbRect::new(0.0, 0.0, 512.0, 521.0), tracker.combined_rect());

        assert!(tracker.intersects(LtrbRect::new(10.5, 10.5, 20.0, 20.0)));
        assert!(!tracker.intersects(LtrbRect::new(11.0, 11.0, 499.0, 499.0)));
        assert!(tracker.intersects(LtrbRect::new(100.0, 100.0, 499.5, 499.5)));
    }

    #[test]
    fn initialize_resets_everything() {
        let platform = MockRenderInterface::default();
        let tracker = MultiDirtyRectTracker::new(&platform, 4, 0.0);
        let region = platform.regions.borrow()[0].clone();
        tracker.initialize(BOUNDS);
        tracker.add_rect(LtrbRect::new(5.0, 5.0, 10.0, 10.0));
        tracker.finalize_frame(BOUNDS);
        assert_eq!(1, region.rects.borrow().len());

        tracker.initialize(BOUNDS);
        assert!(tracker.is_empty());
        assert!(tracker.inflated_rects().is_empty());
        assert!(region.rects.borrow().is_empty());
        assert_eq!(LtrbRect::default(), tracker.combined_rect());
        tracker.finalize_frame(BOUNDS);
        assert_eq!(LtrbRect::default(), tracker.combined_rect());
    }

    #[test]
    fn rects_added_before_initialize_are_dropped() {
        // The surface bounds are empty until `initialize` is called.
        let platform = MockRenderInterface::default();
        let tracker = MultiDirtyRectTracker::new(&platform, 4, 0.0);
        tracker.add_rect(LtrbRect::new(5.0, 5.0, 10.0, 10.0));
        assert!(tracker.is_empty());
    }

    #[test]
    fn invalid_rect_makes_the_whole_surface_dirty() {
        let platform = MockRenderInterface::default();
        let tracker = MultiDirtyRectTracker::new(&platform, 4, 0.0);
        tracker.initialize(BOUNDS);
        tracker.add_rect(LtrbRect::new(5.0, 5.0, 10.0, 10.0));
        tracker.add_rect(LtrbRect::new(f64::NAN, 5.0, 10.0, 10.0));
        tracker.finalize_frame(BOUNDS);
        // The surface bounds, inflated and clipped back to the bounds.
        assert_eq!(vec![BOUNDS], tracker.inflated_rects().to_vec());
        assert_eq!(BOUNDS, tracker.combined_rect());
    }

    #[test]
    fn rectangles_that_fill_their_union_are_drawn_as_one_rectangle() {
        let platform = MockRenderInterface::default();
        let tracker = MultiDirtyRectTracker::new(&platform, 4, 0.0);
        let region = platform.regions.borrow()[0].clone();
        tracker.initialize(BOUNDS);
        tracker.add_rect(LtrbRect::new(100.0, 100.0, 500.0, 280.0));
        tracker.add_rect(LtrbRect::new(100.0, 320.0, 500.0, 500.0));
        tracker.finalize_frame(BOUNDS);
        assert_eq!(vec![LtrbRect::new(99.0, 99.0, 501.0, 501.0)], tracker.inflated_rects().to_vec());
        assert_eq!(vec![LtrbPixelRect::new(99, 99, 501, 501)], *region.rects.borrow());
        assert_eq!(LtrbRect::new(99.0, 99.0, 501.0, 501.0), tracker.combined_rect());
        // What lies between the two is drawn as well.
        assert!(tracker.intersects(LtrbRect::new(200.0, 290.0, 300.0, 310.0)));
    }

    #[test]
    fn rectangles_that_are_all_but_the_surface_are_drawn_as_the_surface() {
        let platform = MockRenderInterface::default();
        let tracker = MultiDirtyRectTracker::new(&platform, 4, 0.0);
        let region = platform.regions.borrow()[0].clone();
        tracker.initialize(BOUNDS);
        tracker.add_rect(LtrbRect::new(5.0, 0.0, 995.0, 480.0));
        tracker.add_rect(LtrbRect::new(5.0, 500.0, 995.0, 1000.0));
        tracker.finalize_frame(BOUNDS);
        assert_eq!(vec![BOUNDS], tracker.inflated_rects().to_vec());
        assert_eq!(vec![LtrbPixelRect::new(0, 0, 1000, 1000)], *region.rects.borrow());
        assert_eq!(BOUNDS, tracker.combined_rect());
    }

    #[test]
    fn an_included_rectangle_joins_the_final_rectangles() {
        let platform = MockRenderInterface::default();
        let tracker = MultiDirtyRectTracker::new(&platform, 4, 0.0);
        let region = platform.regions.borrow()[0].clone();
        tracker.initialize(BOUNDS);
        tracker.add_rect(LtrbRect::new(0.0, 0.0, 10.0, 10.0));
        // Nothing is final before the frame is: the tracker answers for the
        // rectangles it draws.
        assert!(!tracker.intersects(LtrbRect::new(0.0, 0.0, 10.0, 10.0)));
        tracker.finalize_frame(BOUNDS);
        assert!(tracker.intersects(LtrbRect::new(5.0, 5.0, 600.0, 20.0)));

        tracker.include(LtrbRect::new(5.0, 5.0, 600.0, 20.0), BOUNDS);
        assert_eq!(
            vec![LtrbRect::new(0.0, 0.0, 11.0, 11.0), LtrbRect::new(4.0, 4.0, 601.0, 21.0)],
            tracker.inflated_rects().to_vec()
        );
        assert_eq!(
            vec![LtrbPixelRect::new(0, 0, 11, 11), LtrbPixelRect::new(4, 4, 601, 21)],
            *region.rects.borrow()
        );
        assert_eq!(LtrbRect::new(0.0, 0.0, 601.0, 21.0), tracker.combined_rect());
        assert!(tracker.intersects(LtrbRect::new(550.0, 15.0, 700.0, 400.0)));

        // An included rectangle that fills the union with the others is
        // drawn with them as one.
        tracker.include(LtrbRect::new(0.0, 0.0, 600.0, 20.0), BOUNDS);
        assert_eq!(vec![LtrbRect::new(0.0, 0.0, 601.0, 21.0)], tracker.inflated_rects().to_vec());
        assert_eq!(vec![LtrbPixelRect::new(0, 0, 601, 21)], *region.rects.borrow());
    }

    #[test]
    fn the_rectangles_of_a_frame_drawn_one_at_a_time_are_its_dirty_rectangles_apart() {
        let platform = MockRenderInterface::default();
        let tracker = MultiDirtyRectTracker::new(&platform, 4, 0.0);
        let region = platform.regions.borrow()[0].clone();
        let mut rects = vec![LtrbRect::new(1.0, 2.0, 3.0, 4.0)];

        // A frame with nothing to draw has no rectangle.
        tracker.initialize(BOUNDS);
        tracker.finalize_frame(BOUNDS);
        tracker.separate_rects(&mut rects);
        assert!(rects.is_empty());

        // Two rectangles far apart are two rectangles, the larger first,
        // and nothing of what lies between them.
        tracker.initialize(BOUNDS);
        tracker.add_rect(LtrbRect::new(10.0, 10.0, 20.0, 20.0));
        tracker.add_rect(LtrbRect::new(500.5, 500.5, 510.2, 520.0));
        tracker.finalize_frame(BOUNDS);
        tracker.separate_rects(&mut rects);
        assert_eq!(vec![LtrbRect::new(499.0, 499.0, 512.0, 521.0), LtrbRect::new(9.0, 9.0, 21.0, 21.0)], rects);

        // A rectangle included after the frame was made final is one of
        // them, on whole pixels, and one it is close to is drawn with it,
        // as the rectangle that holds both.
        tracker.include(LtrbRect::new(15.0, 15.0, 40.5, 30.0), BOUNDS);
        tracker.separate_rects(&mut rects);
        assert_eq!(vec![LtrbRect::new(9.0, 9.0, 42.0, 31.0), LtrbRect::new(499.0, 499.0, 512.0, 521.0)], rects);

        // Asking changes nothing of the frame: its rectangles, its region
        // and what it tests the visuals against are what they were.
        assert_eq!(3, tracker.inflated_rects().len());
        assert_eq!(3, region.rects.borrow().len());
        assert_eq!(LtrbRect::new(9.0, 9.0, 512.0, 521.0), tracker.combined_rect());
        assert!(!tracker.intersects(LtrbRect::new(200.0, 200.0, 210.0, 210.0)));
        let mut ctx = MockDrawingContext::default();
        tracker.begin_draw(&mut ctx);
        assert!(ctx.log[0].starts_with("push_clip_region ["), "{:?}", ctx.log);

        // Two rectangles that fill the surface are the surface.
        tracker.initialize(BOUNDS);
        tracker.add_rect(LtrbRect::new(0.0, 0.0, 1000.0, 500.0));
        tracker.add_rect(LtrbRect::new(0.0, 500.0, 1000.0, 1000.0));
        tracker.finalize_frame(BOUNDS);
        tracker.separate_rects(&mut rects);
        assert_eq!(vec![BOUNDS], rects);
    }

    #[test]
    fn draw_uses_the_region_clip() {
        let platform = MockRenderInterface::default();
        let tracker = MultiDirtyRectTracker::new(&platform, 4, 0.0);
        tracker.initialize(BOUNDS);
        tracker.add_rect(LtrbRect::new(5.0, 5.0, 10.0, 10.0));
        tracker.finalize_frame(BOUNDS);
        let mut ctx = MockDrawingContext::default();
        tracker.begin_draw(&mut ctx);
        tracker.end_draw(&mut ctx);
        tracker.visualize(&mut ctx);
        assert_eq!(
            vec![
                "push_clip_region [LtrbPixelRect { left: 4, top: 4, right: 11, bottom: 11 }]".to_string(),
                "pop_clip".to_string(),
                "region alpha 150 rects 1".to_string()
            ],
            ctx.log
        );
    }
}
