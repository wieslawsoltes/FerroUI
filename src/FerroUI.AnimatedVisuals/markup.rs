//! The markup types of the crate that are not classes of the object model: the animated visual
//! source contract and the sources, so markup creates them by name in the default XML namespace
//! (`<AnimatedIcon.Source><AnimatedBackVisualSource /></AnimatedIcon.Source>`).

use crate::{
    AnimatedAcceptVisualSource, AnimatedBackVisualSource, AnimatedChevronDownSmallVisualSource,
    AnimatedChevronRightDownSmallVisualSource, AnimatedChevronUpDownSmallVisualSource,
    AnimatedFindVisualSource, AnimatedGlobalNavigationButtonVisualSource,
    AnimatedSettingsVisualSource, IAnimatedVisualSource, LottieVisualSource,
};
use ferroui_base::data::core::ValueTypes;
use ferroui_base::ferro_markup_type;
use std::rc::Rc;

// The contract the `Source` properties take.
ferro_markup_type!(interface dyn crate::IAnimatedVisualSource as "IAnimatedVisualSource" {
    namespace: "FerroUI.Controls",
    handles: [Rc<dyn crate::IAnimatedVisualSource>, Option<Rc<dyn crate::IAnimatedVisualSource>>],
});

ferro_markup_type!(class LottieVisualSource {
    namespace: "FerroUI.Controls",
    handles: [Rc<LottieVisualSource>, Option<Rc<LottieVisualSource>>],
    this: Rc<LottieVisualSource>,
    interfaces: [Rc<dyn IAnimatedVisualSource>],
    constructors: [() => LottieVisualSource::new],
    properties: [
        UriSource: Option<String> {
            get: |source: &Rc<LottieVisualSource>| source.uri_source(),
            set: |source: &Rc<LottieVisualSource>, value: Option<String>| {
                if let Some(uri) = value {
                    let _ = source.set_uri_source(&uri);
                }
            }
        },
    ],
});

ferro_markup_type!(class AnimatedAcceptVisualSource {
    namespace: "FerroUI.Controls",
    handles: [Rc<AnimatedAcceptVisualSource>, Option<Rc<AnimatedAcceptVisualSource>>],
    this: Rc<AnimatedAcceptVisualSource>,
    interfaces: [Rc<dyn IAnimatedVisualSource>],
    constructors: [() => AnimatedAcceptVisualSource::new],
});

ferro_markup_type!(class AnimatedBackVisualSource {
    namespace: "FerroUI.Controls",
    handles: [Rc<AnimatedBackVisualSource>, Option<Rc<AnimatedBackVisualSource>>],
    this: Rc<AnimatedBackVisualSource>,
    interfaces: [Rc<dyn IAnimatedVisualSource>],
    constructors: [() => AnimatedBackVisualSource::new],
});

ferro_markup_type!(class AnimatedChevronDownSmallVisualSource {
    namespace: "FerroUI.Controls",
    handles: [Rc<AnimatedChevronDownSmallVisualSource>, Option<Rc<AnimatedChevronDownSmallVisualSource>>],
    this: Rc<AnimatedChevronDownSmallVisualSource>,
    interfaces: [Rc<dyn IAnimatedVisualSource>],
    constructors: [() => AnimatedChevronDownSmallVisualSource::new],
});

ferro_markup_type!(class AnimatedChevronRightDownSmallVisualSource {
    namespace: "FerroUI.Controls",
    handles: [Rc<AnimatedChevronRightDownSmallVisualSource>, Option<Rc<AnimatedChevronRightDownSmallVisualSource>>],
    this: Rc<AnimatedChevronRightDownSmallVisualSource>,
    interfaces: [Rc<dyn IAnimatedVisualSource>],
    constructors: [() => AnimatedChevronRightDownSmallVisualSource::new],
});

ferro_markup_type!(class AnimatedChevronUpDownSmallVisualSource {
    namespace: "FerroUI.Controls",
    handles: [Rc<AnimatedChevronUpDownSmallVisualSource>, Option<Rc<AnimatedChevronUpDownSmallVisualSource>>],
    this: Rc<AnimatedChevronUpDownSmallVisualSource>,
    interfaces: [Rc<dyn IAnimatedVisualSource>],
    constructors: [() => AnimatedChevronUpDownSmallVisualSource::new],
});

ferro_markup_type!(class AnimatedFindVisualSource {
    namespace: "FerroUI.Controls",
    handles: [Rc<AnimatedFindVisualSource>, Option<Rc<AnimatedFindVisualSource>>],
    this: Rc<AnimatedFindVisualSource>,
    interfaces: [Rc<dyn IAnimatedVisualSource>],
    constructors: [() => AnimatedFindVisualSource::new],
});

ferro_markup_type!(class AnimatedGlobalNavigationButtonVisualSource {
    namespace: "FerroUI.Controls",
    handles: [Rc<AnimatedGlobalNavigationButtonVisualSource>, Option<Rc<AnimatedGlobalNavigationButtonVisualSource>>],
    this: Rc<AnimatedGlobalNavigationButtonVisualSource>,
    interfaces: [Rc<dyn IAnimatedVisualSource>],
    constructors: [() => AnimatedGlobalNavigationButtonVisualSource::new],
});

ferro_markup_type!(class AnimatedSettingsVisualSource {
    namespace: "FerroUI.Controls",
    handles: [Rc<AnimatedSettingsVisualSource>, Option<Rc<AnimatedSettingsVisualSource>>],
    this: Rc<AnimatedSettingsVisualSource>,
    interfaces: [Rc<dyn IAnimatedVisualSource>],
    constructors: [() => AnimatedSettingsVisualSource::new],
});

/// Registers the value conversions of the sources: each handle is one of the contract, so a
/// source created by markup is assignable to a `Source` property.
pub(crate) fn register_value_types() {
    macro_rules! sources {
        ($($name:ident),* $(,)?) => {$(
            ValueTypes::register_nullable::<Rc<$name>>();
            ValueTypes::register_cast::<Rc<$name>, Rc<dyn IAnimatedVisualSource>>(|source| source.clone());
            ValueTypes::register_boxed_cast::<$name, Rc<dyn IAnimatedVisualSource>>(|object| {
                let any: Rc<dyn std::any::Any> = object.clone();
                any.downcast::<$name>().ok().map(|source| source as Rc<dyn IAnimatedVisualSource>)
            });
        )*};
    }
    ValueTypes::register_nullable::<Rc<dyn IAnimatedVisualSource>>();
    sources!(
        LottieVisualSource,
        AnimatedAcceptVisualSource,
        AnimatedBackVisualSource,
        AnimatedChevronDownSmallVisualSource,
        AnimatedChevronRightDownSmallVisualSource,
        AnimatedChevronUpDownSmallVisualSource,
        AnimatedFindVisualSource,
        AnimatedGlobalNavigationButtonVisualSource,
        AnimatedSettingsVisualSource,
    );
}
