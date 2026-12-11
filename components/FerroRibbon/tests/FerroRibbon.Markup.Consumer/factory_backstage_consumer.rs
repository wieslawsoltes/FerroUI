//! Downstream selector (a class derived from the framework's DataTemplateSelector) and native
//! factory virtuals, outside the library.
use ferroribbon::{
    controls::{RibbonBackstage, RibbonBackstageItem},
    mvvm::{
        RibbonElementFactory, RibbonElementFactoryImpl, RibbonElementFactoryImplExt,
        RibbonModelBindings,
    },
};
use ferroribbon_core::model::{RibbonBackstageItemModelImpl, RibbonBackstageModelImpl};
use ferroui_base::{
    BoxedValue, FerroObjectImpl, Ref,
    TypeInfo, ferro_class, ferro_class_info, instantiate,
};
use ferroui_controls::templates::{DataTemplateSelector, DataTemplateSelectorImpl, IDataTemplate};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};
#[repr(C)]
pub struct ConsumerTemplateSelector {
    base: DataTemplateSelector,
    template: RefCell<Option<Rc<dyn IDataTemplate>>>,
    last: RefCell<Option<BoxedValue>>,
    calls: Cell<i32>,
}
ferro_class!(ConsumerTemplateSelector: DataTemplateSelector);
ferro_class_info!(ConsumerTemplateSelector{new:ConsumerTemplateSelector::new,markup:{namespace:"FerroRibbon.Consumer",properties:[Template:Option<Rc<dyn IDataTemplate>>{get:ConsumerTemplateSelector::template,set:ConsumerTemplateSelector::set_template},Calls:i32{get:ConsumerTemplateSelector::calls}]}});
impl FerroObjectImpl for ConsumerTemplateSelector {}
impl ConsumerTemplateSelector {
    pub fn new() -> Ref<Self> {
        instantiate(Self {
            base: DataTemplateSelector::construct(),
            template: RefCell::default(),
            last: RefCell::default(),
            calls: Cell::new(0),
        })
    }
    pub fn template(&self) -> Option<Rc<dyn IDataTemplate>> {
        self.template.borrow().clone()
    }
    pub fn set_template(&self, value: Option<Rc<dyn IDataTemplate>>) {
        self.template.replace(value);
    }
    pub fn last(&self) -> Option<BoxedValue> {
        self.last.borrow().clone()
    }
    pub fn clear_last(&self) {
        self.last.take();
    }
    pub fn calls(&self) -> i32 {
        self.calls.get()
    }
}
impl DataTemplateSelectorImpl for ConsumerTemplateSelector {
    fn select_template_core(this: &Self, item: Option<&BoxedValue>) -> Option<Rc<dyn IDataTemplate>> {
        this.calls.set(this.calls.get() + 1);
        this.last.replace(item.cloned());
        this.template()
    }
    fn select_template_core_with_container(
        _this: &Self,
        _item: Option<&BoxedValue>,
        _container: Option<&Ref<ferroui_controls::Control>>,
    ) -> Option<Rc<dyn IDataTemplate>> {
        None
    }
}
pub fn register() {
    TypeInfo::register_all(&[ConsumerTemplateSelector::TYPE]);
}
#[repr(C)]
pub struct ConsumerBackstageFactory {
    base: RibbonElementFactory,
    backstages: Cell<i32>,
    items: Cell<i32>,
}
ferro_class!(ConsumerBackstageFactory:RibbonElementFactory);
ferro_class_info!(ConsumerBackstageFactory{new:ConsumerBackstageFactory::new,markup:{namespace:"FerroRibbon.Consumer"}});
impl FerroObjectImpl for ConsumerBackstageFactory {}
impl ConsumerBackstageFactory {
    pub fn new() -> Ref<Self> {
        instantiate(Self {
            base: RibbonElementFactory::construct(),
            backstages: Cell::new(0),
            items: Cell::new(0),
        })
    }
    pub fn backstages(&self) -> i32 {
        self.backstages.get()
    }
    pub fn items(&self) -> i32 {
        self.items.get()
    }
}
impl RibbonElementFactoryImpl for ConsumerBackstageFactory {
    fn create_backstage(
        this: &Self,
        m: Option<Rc<dyn RibbonBackstageModelImpl>>,
        b: Option<Rc<RibbonModelBindings>>,
    ) -> Ref<RibbonBackstage> {
        this.backstages.set(this.backstages.get() + 1);
        Self::parent_create_backstage(this, m, b)
    }
    fn create_backstage_item(
        this: &Self,
        m: Option<Rc<dyn RibbonBackstageItemModelImpl>>,
        b: Option<Rc<RibbonModelBindings>>,
    ) -> Ref<RibbonBackstageItem> {
        this.items.set(this.items.get() + 1);
        Self::parent_create_backstage_item(this, m, b)
    }
}
