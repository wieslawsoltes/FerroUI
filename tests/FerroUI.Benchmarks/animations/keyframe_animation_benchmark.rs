//! Key-frame animation benchmarks: cold first animation of a value type,
//! repeated apply/dispose on a warmed registry, capability lookup, and
//! multi-frame stepping across value types (#2248).

use crate::harness::Registry;
use ferroui_base::animation::{Animation, Cue, IAnimationSetter, IClock, KeyFrame, PlayState, SignedDuration};
use ferroui_base::layout::Layoutable;
use ferroui_base::media::{Color, IBrush, SolidColorBrush, TranslateTransform};
use ferroui_base::reactive::{Disposable, IDisposable, IObservable, IObserver, Observable};
use ferroui_base::styling::Setter;
use ferroui_base::{Ref, Thickness, Visual};
use ferroui_controls::Border;
use std::cell::{Cell, RefCell};
use std::hint::black_box;
use std::rc::Rc;

struct BenchClock {
    observer: RefCell<Option<Rc<dyn IObserver<SignedDuration>>>>,
    play_state: Cell<PlayState>,
}

impl BenchClock {
    fn new() -> Rc<Self> {
        Rc::new(Self {
            observer: RefCell::new(None),
            play_state: Cell::new(PlayState::Run),
        })
    }

    #[inline]
    fn step(&self, time: SignedDuration) {
        let observer = self.observer.borrow().clone();
        if let Some(observer) = observer {
            observer.on_next(time);
        }
    }
}

impl IObservable<SignedDuration> for BenchClock {
    fn subscribe(&self, observer: Rc<dyn IObserver<SignedDuration>>) -> Rc<dyn IDisposable> {
        *self.observer.borrow_mut() = Some(observer);
        Disposable::empty()
    }
}

impl IClock for BenchClock {
    fn play_state(&self) -> PlayState {
        self.play_state.get()
    }

    fn set_play_state(&self, value: PlayState) {
        self.play_state.set(value);
    }
}

fn make_double_animation() -> Ref<Animation> {
    let animation = Animation::new();
    animation.set_duration(SignedDuration::from_seconds(1.0));
    let kf0 = KeyFrame::new();
    kf0.set_cue(Cue::new(0.0));
    kf0.setters().add(Setter::new(Visual::opacity_property(), 0.0) as Rc<dyn IAnimationSetter>);
    let kf1 = KeyFrame::new();
    kf1.set_cue(Cue::new(1.0));
    kf1.setters().add(Setter::new(Visual::opacity_property(), 1.0) as Rc<dyn IAnimationSetter>);
    animation.children().add(kf0);
    animation.children().add(kf1);
    animation
}

fn make_thickness_animation() -> Ref<Animation> {
    let animation = Animation::new();
    animation.set_duration(SignedDuration::from_seconds(1.0));
    let kf0 = KeyFrame::new();
    kf0.set_cue(Cue::new(0.0));
    kf0.setters()
        .add(Setter::new(Layoutable::margin_property(), Thickness::uniform(0.0)) as Rc<dyn IAnimationSetter>);
    let kf1 = KeyFrame::new();
    kf1.set_cue(Cue::new(1.0));
    kf1.setters()
        .add(Setter::new(Layoutable::margin_property(), Thickness::uniform(24.0)) as Rc<dyn IAnimationSetter>);
    animation.children().add(kf0);
    animation.children().add(kf1);
    animation
}

fn make_brush_animation() -> Ref<Animation> {
    let animation = Animation::new();
    animation.set_duration(SignedDuration::from_seconds(1.0));
    let kf0 = KeyFrame::new();
    kf0.set_cue(Cue::new(0.0));
    let b0: Option<Rc<dyn IBrush>> = Some(SolidColorBrush::with_color(Color::from_argb(255, 20, 40, 80)).into());
    kf0.setters().add(Setter::new(Border::background_property(), b0) as Rc<dyn IAnimationSetter>);
    let kf1 = KeyFrame::new();
    kf1.set_cue(Cue::new(1.0));
    let b1: Option<Rc<dyn IBrush>> = Some(SolidColorBrush::with_color(Color::from_argb(255, 220, 180, 90)).into());
    kf1.setters().add(Setter::new(Border::background_property(), b1) as Rc<dyn IAnimationSetter>);
    animation.children().add(kf0);
    animation.children().add(kf1);
    animation
}

pub struct KeyframeAnimationBenchmark {
    target: Ref<Border>,
    clock: Rc<BenchClock>,
    double_anim: Ref<Animation>,
    thickness_anim: Ref<Animation>,
    brush_anim: Ref<Animation>,
}

impl KeyframeAnimationBenchmark {
    pub fn new() -> Self {
        let target = Border::new();
        let clock = BenchClock::new();
        let double_anim = make_double_animation();
        let thickness_anim = make_thickness_animation();
        let brush_anim = make_brush_animation();
        Self { target, clock, double_anim, thickness_anim, brush_anim }
    }

    /// Cold first animation of a value type on a fresh thread (registry init +
    /// first-use animator construction + first frame).
    pub fn first_animation_of_type(&self) {
        let opacity = std::thread::spawn(|| {
            let target = Border::new();
            let clock = BenchClock::new();
            let anim = make_double_animation();
            let sub = anim.apply(&target, Some(clock.clone() as Rc<dyn IClock>), Observable::return_(true), None, true);
            clock.step(SignedDuration::ZERO);
            clock.step(SignedDuration::from_seconds(0.5));
            let value = target.opacity();
            sub.dispose();
            value
        })
        .join()
        .unwrap();
        black_box(opacity);
    }

    /// Subsequent animations of an already-cached value type: 20 apply + step + dispose cycles.
    pub fn subsequent_animations_of_type(&self) {
        for _ in 0..20 {
            let sub = self.double_anim.apply(
                &self.target,
                Some(self.clock.clone() as Rc<dyn IClock>),
                Observable::return_(true),
                None,
                true,
            );
            self.clock.step(SignedDuration::ZERO);
            self.clock.step(SignedDuration::from_seconds(0.5));
            black_box(self.target.opacity());
            sub.dispose();
        }
    }

    /// 60 animation frames of a double property (`Visual.Opacity`).
    pub fn step_double_60_frames(&self) {
        let sub = self.double_anim.apply(
            &self.target,
            Some(self.clock.clone() as Rc<dyn IClock>),
            Observable::return_(true),
            None,
            true,
        );
        for i in 0..60 {
            self.clock.step(SignedDuration::from_seconds(f64::from(i) / 60.0));
        }
        black_box(self.target.opacity());
        sub.dispose();
    }

    /// 60 animation frames of a struct property (`Layoutable.Margin`).
    pub fn step_thickness_60_frames(&self) {
        let sub = self.thickness_anim.apply(
            &self.target,
            Some(self.clock.clone() as Rc<dyn IClock>),
            Observable::return_(true),
            None,
            true,
        );
        for i in 0..60 {
            self.clock.step(SignedDuration::from_seconds(f64::from(i) / 60.0));
        }
        black_box(self.target.margin());
        sub.dispose();
    }

    /// 60 animation frames of a solid-color brush property (`Border.Background`).
    pub fn step_brush_60_frames(&self) {
        let sub = self.brush_anim.apply(
            &self.target,
            Some(self.clock.clone() as Rc<dyn IClock>),
            Observable::return_(true),
            None,
            true,
        );
        for i in 0..60 {
            self.clock.step(SignedDuration::from_seconds(f64::from(i) / 60.0));
        }
        black_box(self.target.background().is_some());
        sub.dispose();
    }

    /// Repeated `Animation::can_animate_property` queries across animatable and non-animatable properties.
    pub fn can_animate_lookup(&self) {
        let props = [
            Visual::opacity_property().as_property(),
            Layoutable::margin_property().as_property(),
            Border::background_property().as_property(),
            Border::corner_radius_property().as_property(),
            Visual::is_visible_property().as_property(),
            TranslateTransform::x_property().as_property(),
            Animation::duration_property().as_property(),
        ];
        let mut count = 0usize;
        for _ in 0..100 {
            for &prop in &props {
                if Animation::can_animate_property(prop) {
                    count += 1;
                }
            }
        }
        black_box(count);
    }
}

pub fn register(registry: &mut Registry) {
    let mut class = registry.class("animations", "KeyframeAnimationBenchmark");
    class.benchmark("first_animation_of_type", "", KeyframeAnimationBenchmark::new, |b| {
        b.first_animation_of_type()
    });
    class.benchmark("subsequent_animations_of_type", "", KeyframeAnimationBenchmark::new, |b| {
        b.subsequent_animations_of_type()
    });
    class.benchmark("step_double_60_frames", "", KeyframeAnimationBenchmark::new, |b| {
        b.step_double_60_frames()
    });
    class.benchmark("step_thickness_60_frames", "", KeyframeAnimationBenchmark::new, |b| {
        b.step_thickness_60_frames()
    });
    class.benchmark("step_brush_60_frames", "", KeyframeAnimationBenchmark::new, |b| {
        b.step_brush_60_frames()
    });
    class.benchmark("can_animate_lookup", "", KeyframeAnimationBenchmark::new, |b| {
        b.can_animate_lookup()
    });
}

#[cfg(test)]
mod tests {
    #[test]
    fn keyframe_animation_benchmark() {
        crate::harness::smoke_class(super::register, "KeyframeAnimationBenchmark");
    }
}
