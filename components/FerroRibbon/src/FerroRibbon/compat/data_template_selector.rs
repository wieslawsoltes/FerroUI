//! Uno DataTemplateSelector selection overloads, using native IDataTemplate.
use ferroui_base::{
    BoxedValue, FerroObject, Ref,
    data::core::ValueTypes,
    metadata::{MarkupType, MarkupTyped},
};
use ferroui_controls::{
    Control,
    templates::{DataTemplateSelector as FrameworkDataTemplateSelector, IDataTemplate},
};
use std::rc::Rc;

/// Plain reference class, as in the source: it is not a DependencyObject.
pub struct DataTemplateSelector;
pub trait DataTemplateSelectorImpl: 'static {
    fn select_template_core(&self, _item: Option<BoxedValue>) -> Option<Rc<dyn IDataTemplate>> {
        None
    }
    /// The two-argument source virtual does NOT fall back to the one-argument virtual.
    fn select_template_core_with_container(
        &self,
        _item: Option<BoxedValue>,
        container: Option<Ref<FerroObject>>,
    ) -> Option<Rc<dyn IDataTemplate>> {
        container.expect("ArgumentNullException: container");
        None
    }
}
pub trait DataTemplateSelectorExt: DataTemplateSelectorImpl {
    fn select_template(&self, item: Option<BoxedValue>) -> Option<Rc<dyn IDataTemplate>> {
        self.select_template_core(item)
    }
    fn select_template_with_container(
        &self,
        item: Option<BoxedValue>,
        container: Option<Ref<FerroObject>>,
    ) -> Option<Rc<dyn IDataTemplate>> {
        self.select_template_core_with_container(item, container)
    }
}
impl<T: DataTemplateSelectorImpl + ?Sized> DataTemplateSelectorExt for T {}
impl DataTemplateSelectorImpl for DataTemplateSelector {}
impl DataTemplateSelector {
    pub fn new() -> Rc<Self> {
        Rc::new(Self)
    }
}
impl PartialEq for DataTemplateSelector {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self, other)
    }
}
impl PartialEq for dyn DataTemplateSelectorImpl {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::addr_eq(self, other)
    }
}
ferroui_base::ferro_markup_type!(class DataTemplateSelector{
 namespace:"FerroRibbon.Compatibility",this:Rc<dyn DataTemplateSelectorImpl>,handles:[Rc<dyn DataTemplateSelectorImpl>,DataTemplateSelector,Rc<DataTemplateSelector>,Option<Rc<dyn DataTemplateSelectorImpl>>],
 constructors:[()=>DataTemplateSelector::new],
 methods:[fn SelectTemplate(Option<BoxedValue>)->Option<Rc<dyn IDataTemplate>> =>|s:&Rc<dyn DataTemplateSelectorImpl>,item|s.select_template(item),fn SelectTemplate(Option<BoxedValue>,Option<Ref<FerroObject>>)->Option<Rc<dyn IDataTemplate>> =>|s:&Rc<dyn DataTemplateSelectorImpl>,item,container|s.select_template_with_container(item,container)]
});
/// The framework's selector (`ferroui_controls::templates::DataTemplateSelector`, or a class
/// derived from it) as a selector of the ribbon. The name `DataTemplateSelector` of the default XML
/// namespace is the framework's class, whose assembly is registered before the ribbon's: markup
/// that writes `<DataTemplateSelector />` creates one, and the ribbon takes it where it takes a
/// selector (`RibbonElementFactory.ContentTemplateSelector`).
struct FrameworkSelector(Ref<FrameworkDataTemplateSelector>);
impl DataTemplateSelectorImpl for FrameworkSelector {
    fn select_template_core(&self, item: Option<BoxedValue>) -> Option<Rc<dyn IDataTemplate>> {
        FrameworkDataTemplateSelector::select_template(&self.0, item.as_ref())
    }
    fn select_template_core_with_container(
        &self,
        item: Option<BoxedValue>,
        container: Option<Ref<FerroObject>>,
    ) -> Option<Rc<dyn IDataTemplate>> {
        let container = container.and_then(|container| container.cast::<Control>());
        FrameworkDataTemplateSelector::select_template_with_container(
            &self.0,
            item.as_ref(),
            container.as_ref(),
        )
    }
}
fn framework_selector(
    selector: Ref<FrameworkDataTemplateSelector>,
) -> Rc<dyn DataTemplateSelectorImpl> {
    Rc::new(FrameworkSelector(selector))
}
pub(crate) fn register() {
    ValueTypes::register_reference::<DataTemplateSelector>();
    ValueTypes::register_erased_value::<DataTemplateSelector>();
    ferroui_base::data::core::ValueTypes::register_nullable::<Rc<dyn DataTemplateSelectorImpl>>();
    // The ribbon recovers its values from the Core model as the same allocation.
    ferroui_base::data::core::ValueTypes::register_erased_value::<Rc<dyn DataTemplateSelectorImpl>>();
    ferroui_base::data::core::ValueTypes::register_erased_value::<Option<Rc<dyn DataTemplateSelectorImpl>>>();
    ValueTypes::register_cast::<Rc<DataTemplateSelector>, Rc<dyn DataTemplateSelectorImpl>>(|v| {
        v.clone()
    });
    ValueTypes::register_cast::<Rc<DataTemplateSelector>, Option<Rc<dyn DataTemplateSelectorImpl>>>(
        |v| Some(v.clone()),
    );
    ValueTypes::register_interface::<FrameworkDataTemplateSelector, Rc<dyn DataTemplateSelectorImpl>>(
        framework_selector,
    );
    MarkupType::register_all(&[DataTemplateSelector::MARKUP]);
}
