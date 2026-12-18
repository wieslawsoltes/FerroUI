//! Typed declarations backed by the same native size and ratio behaviors as XAML.
use super::{Behavior, Comparison, Trigger};
use ferroui_base::{FerroObject, Ref};
use ferroui_controls::Control;
use ferroui_xaml_interactions_responsive::{
    AdaptiveBehavior, AdaptiveClassSetter, AspectRatioBehavior, AspectRatioClassSetter,
};

#[cfg(test)]
mod tests;

/// Two optional threshold values and their native comparison operators.
pub struct BreakpointRange {
    minimum: Option<f64>,
    minimum_operator: Comparison,
    maximum: Option<f64>,
    maximum_operator: Comparison,
}

/// An authored class driven by width, height or both.
pub struct AdaptiveClass {
    class: Class,
    width: BreakpointRange,
    height: BreakpointRange,
}

/// An authored class driven by the ratio of width to height.
pub struct AspectRatioClass {
    class: Class,
    ratio: BreakpointRange,
}

struct Class {
    name: String,
    pseudo: bool,
    target: Option<String>,
}

pub(super) enum Responsive {
    Adaptive {
        source: Option<String>,
        target: Option<String>,
        rules: Vec<AdaptiveClass>,
    },
    AspectRatio {
        source: Option<String>,
        target: Option<String>,
        rules: Vec<AspectRatioClass>,
    },
}

/// Create native minimum and maximum conditions. A missing threshold keeps the native default.
pub fn breakpoint_range(
    minimum: Option<f64>,
    minimum_operator: Comparison,
    maximum: Option<f64>,
    maximum_operator: Comparison,
) -> BreakpointRange {
    BreakpointRange {
        minimum,
        minimum_operator,
        maximum,
        maximum_operator,
    }
}

/// Set a class or a colon-prefixed pseudo-class according to the control's width and height.
pub fn adaptive_class(
    class: &str,
    pseudo: bool,
    target: Option<&str>,
    width: BreakpointRange,
    height: BreakpointRange,
) -> AdaptiveClass {
    AdaptiveClass {
        class: Class::new(class, pseudo, target),
        width,
        height,
    }
}

/// Set a class or a colon-prefixed pseudo-class according to the control's aspect ratio.
pub fn aspect_ratio_class(
    class: &str,
    pseudo: bool,
    target: Option<&str>,
    ratio: BreakpointRange,
) -> AspectRatioClass {
    AspectRatioClass {
        class: Class::new(class, pseudo, target),
        ratio,
    }
}

/// Attach native width and height conditions. Missing source or target names use the owner.
pub fn adaptive(
    source: Option<&str>,
    target: Option<&str>,
    rules: impl IntoIterator<Item = AdaptiveClass>,
) -> Behavior {
    behavior(Responsive::Adaptive {
        source: source.map(str::to_owned),
        target: target.map(str::to_owned),
        rules: rules.into_iter().collect(),
    })
}

/// Attach native aspect ratio conditions. Missing source or target names use the owner.
pub fn aspect_ratio(
    source: Option<&str>,
    target: Option<&str>,
    rules: impl IntoIterator<Item = AspectRatioClass>,
) -> Behavior {
    behavior(Responsive::AspectRatio {
        source: source.map(str::to_owned),
        target: target.map(str::to_owned),
        rules: rules.into_iter().collect(),
    })
}

fn behavior(responsive: Responsive) -> Behavior {
    Behavior {
        trigger: Trigger::Responsive(responsive),
        actions: Vec::new(),
    }
}

impl Class {
    fn new(name: &str, pseudo: bool, target: Option<&str>) -> Self {
        Self {
            name: name.into(),
            pseudo,
            target: target.map(str::to_owned),
        }
    }
}

impl Responsive {
    pub(super) fn mount(
        &self,
        resolve: impl Fn(Option<&str>) -> Option<Option<Ref<Control>>>,
    ) -> Option<Ref<FerroObject>> {
        Some(match self {
            Self::Adaptive {
                source,
                target,
                rules,
            } => {
                let behavior = AdaptiveBehavior::new();
                behavior.set_source_control(resolve(source.as_deref())?);
                behavior.set_target_control(resolve(target.as_deref())?);
                let setters = behavior.setters();
                for rule in rules {
                    let setter = AdaptiveClassSetter::new();
                    setter.set_class_name(Some(rule.class.name.clone()));
                    setter.set_is_pseudo_class(rule.class.pseudo);
                    setter.set_target_control(resolve(rule.class.target.as_deref())?);
                    if let Some(value) = rule.width.minimum {
                        setter.set_min_width(value);
                    }
                    if let Some(value) = rule.width.maximum {
                        setter.set_max_width(value);
                    }
                    if let Some(value) = rule.height.minimum {
                        setter.set_min_height(value);
                    }
                    if let Some(value) = rule.height.maximum {
                        setter.set_max_height(value);
                    }
                    setter.set_min_width_operator(rule.width.minimum_operator);
                    setter.set_max_width_operator(rule.width.maximum_operator);
                    setter.set_min_height_operator(rule.height.minimum_operator);
                    setter.set_max_height_operator(rule.height.maximum_operator);
                    setters.add(setter);
                }
                behavior.upcast()
            }
            Self::AspectRatio {
                source,
                target,
                rules,
            } => {
                let behavior = AspectRatioBehavior::new();
                behavior.set_source_control(resolve(source.as_deref())?);
                behavior.set_target_control(resolve(target.as_deref())?);
                let setters = behavior.setters();
                for rule in rules {
                    let setter = AspectRatioClassSetter::new();
                    setter.set_class_name(Some(rule.class.name.clone()));
                    setter.set_is_pseudo_class(rule.class.pseudo);
                    setter.set_target_control(resolve(rule.class.target.as_deref())?);
                    if let Some(value) = rule.ratio.minimum {
                        setter.set_min_ratio(value);
                    }
                    if let Some(value) = rule.ratio.maximum {
                        setter.set_max_ratio(value);
                    }
                    setter.set_min_ratio_operator(rule.ratio.minimum_operator);
                    setter.set_max_ratio_operator(rule.ratio.maximum_operator);
                    setters.add(setter);
                }
                behavior.upcast()
            }
        })
    }
}
