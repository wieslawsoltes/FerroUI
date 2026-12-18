//! Source assembly, namespace and native metadata registration.
use crate::controls::deferred_content_control::{DeferredContentControl, DeferredContentPresenter, DeferredContentScheduling};
use crate::controls::deferred_content_control::{DeferredContentPresentationBudgetMode, DeferredContentPresentationTimeline};
use ferroui_base::metadata::{
    MarkupAssembly, MarkupType, MarkupTyped,
};
use ferroui_base::{StaticType, TypeInfo};
const NAMESPACES: &[(&str, &str)] = &[(
    "ferrodock::controls::deferred_content_control",
    "FerroDock.Controls.DeferredContentControl",
)];
ferroui_base::ferro_rust_paths! {classes:[crate::controls::deferred_content_control::DeferredContentControl,crate::controls::deferred_content_control::DeferredContentPresenter],types:[crate::controls::deferred_content_control::DeferredContentPresentationSettings,crate::controls::deferred_content_control::DeferredContentScheduling,crate::controls::deferred_content_control::DeferredContentPresentationBudgetMode,crate::controls::deferred_content_control::DeferredContentPresentationTimeline],contracts:[crate::controls::deferred_content_control::IDeferredContentPresentation],generics:[],generic_contracts:[]}
/// Registers native presentation metadata in the shared framework type system.
pub fn register_types() {
    ferroui_controls::register_types();
    ferroui_base::data::core::ValueTypes::register_nullable::<
        std::rc::Rc<DeferredContentPresentationTimeline>,
    >();
    TypeInfo::register_namespaces(NAMESPACES);
    TypeInfo::register_table(&[
        <DeferredContentControl as StaticType>::TYPE,
        <DeferredContentPresenter as StaticType>::TYPE,
        <DeferredContentScheduling as StaticType>::TYPE,
    ]);
    register_rust_paths();
    MarkupType::register_table(&[
        <crate::controls::deferred_content_control::DeferredContentPresentationSettings as MarkupTyped>::MARKUP,
        <dyn crate::controls::deferred_content_control::IDeferredContentPresentation as MarkupTyped>::MARKUP,
        <DeferredContentPresentationBudgetMode as MarkupTyped>::MARKUP,
        <DeferredContentPresentationTimeline as MarkupTyped>::MARKUP,
    ]);
    MarkupAssembly::register_table(&crate::ASSEMBLY);
}
