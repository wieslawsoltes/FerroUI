//! A show that plays by itself, frame by frame: what an animated picture or a video is made of.

use super::{ShowKind, ShowSettings, ShowSlides, SlideShow};
use crate::model::Presentation;
use crate::render::SlideRenderer;
use ferroui_drawingml::drawing::Scene;
use std::sync::Arc;

/// How a show becomes a film.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FilmOptions {
    pub slides: ShowSlides,
    /// How long a slide is seen that has no time of its own, in milliseconds. Effects that wait for
    /// a click share it, and the time that they run comes on top.
    pub slide_time: f64,
    /// Whether slides are seen as long as they say themselves.
    pub uses_timings: bool,
    /// How many frames a second has while something moves.
    pub frame_rate: f64,
}

impl Default for FilmOptions {
    fn default() -> Self {
        Self { slides: ShowSlides::All, slide_time: 5_000.0, uses_timings: true, frame_rate: 30.0 }
    }
}

/// What is seen for a while.
pub struct FilmFrame {
    /// From 0, 0 to the size of the slides.
    pub scene: Scene,
    /// When it begins, and for how long it is seen, in milliseconds.
    pub start: f64,
    pub duration: f64,
}

/// The frames of a show. One that does not change is a single frame, however long it is seen.
pub struct Film {
    show: SlideShow,
    options: FilmOptions,
    now: f64,
    /// The slide that is seen, and how long it waits before each of its clicks.
    slide: Option<(usize, f64)>,
    /// When the next click comes, once nothing moves any more.
    click: Option<f64>,
}

impl Film {
    pub fn new(renderer: &SlideRenderer, presentation: Arc<Presentation>, options: FilmOptions) -> Self {
        let mut settings = presentation.show_properties().as_ref().map(ShowSettings::read).unwrap_or_default();
        settings.kind = ShowKind::Presented;
        settings.slides = options.slides;
        settings.is_looped = false;
        settings.uses_timings = options.uses_timings;
        let mut show = SlideShow::new(presentation, settings);
        let first = show.order().first().copied().unwrap_or(0);
        show.start(renderer, first, 0.0);
        Self { show, options, now: 0.0, slide: None, click: None }
    }

    /// The show, for what is set before its first frame.
    pub fn show(&mut self) -> &mut SlideShow {
        &mut self.show
    }

    /// How many slides have been begun, and how many there are.
    pub fn progress(&self) -> (usize, usize) {
        let order = self.show.order();
        let done = self.show.slide().and_then(|slide| order.iter().position(|own| *own == slide));
        (done.map_or(order.len(), |index| index + 1), order.len())
    }

    /// The next frame, or `None` after the last one.
    pub fn next_frame(&mut self, renderer: &SlideRenderer) -> Option<FilmFrame> {
        let step = 1_000.0 / self.options.frame_rate.clamp(1.0, 120.0);
        loop {
            self.show.advance(renderer, self.now);
            self.show.take_events();
            let slide = self.show.slide().filter(|_| !self.show.is_over())?;
            if self.slide.is_none_or(|(known, _)| known != slide) && !self.show.is_passing() {
                let clicks = self.show.steps_left() as f64;
                self.slide = Some((slide, self.options.slide_time.max(0.0) / (clicks + 1.0)));
                self.click = None;
            }
            let pause = self.slide.map_or(0.0, |(_, pause)| pause);
            let duration = match (self.show.is_busy(), self.show.time_to_next()) {
                (true, _) => step,
                // The show goes on by itself.
                (false, Some(wait)) => wait,
                (false, None) => {
                    let click = *self.click.get_or_insert(self.now + pause);
                    if click <= self.now {
                        self.click = None;
                        self.show.next(renderer);
                        continue;
                    }
                    click - self.now
                }
            };
            let duration = if self.show.is_moving() { duration.min(step) } else { duration };
            let start = self.now;
            // What is over at once is not seen.
            if duration <= 0.0 {
                continue;
            }
            self.now += duration;
            return Some(FilmFrame { scene: self.show.scene(renderer), start, duration });
        }
    }
}
