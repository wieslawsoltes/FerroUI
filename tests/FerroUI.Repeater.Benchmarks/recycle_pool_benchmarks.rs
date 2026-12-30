//! Benchmarks for `RecyclePool`, `ItemTemplateWrapper`, and `RecyclingElementFactory`.
//!
//! Mirrors `ElementFactoryBenchmarks` and `TemplateCellRecyclingBenchmarks` in
//! `tests/FerroUI.TreeDataGrid.Benchmarks`: exercises pool lookup/put under same-parent reuse,
//! multi-key reuse, and full `IElementFactory` get/recycle cycles.

use ferroui_base::{BoxedValue, Ref};
use ferroui_benchmarks::harness::Registry;
use ferroui_controls::templates::{FuncDataTemplate, IDataTemplate};
use ferroui_controls::testing::{TestServices, UnitTestApplication, UnitTestApplicationScope};
use ferroui_controls::{Border, Control, Panel, TextBlock};
use ferroui_controls_repeater::{
    ElementFactoryGetArgs, ElementFactoryRecycleArgs, IElementFactory, ItemTemplateWrapper,
    RecyclePool, RecyclingElementFactory,
};
use std::rc::Rc;

const POOL_OPERATIONS: u32 = 200_000;
const FACTORY_OPERATIONS: u32 = 100_000;

fn card_template() -> Rc<dyn IDataTemplate> {
    FuncDataTemplate::new(
        |_| true,
        |_, _| {
            let border = Border::new();
            let text = TextBlock::new();
            border.set_child(Some(text.upcast()));
            Some(border.upcast())
        },
        false,
    )
}

pub struct RecyclePoolBenchmarks {
    pool_size: usize,
    pool: Option<Ref<RecyclePool>>,
    owner: Option<Ref<Panel>>,
    _app: UnitTestApplicationScope,
}

impl RecyclePoolBenchmarks {
    pub fn new(pool_size: usize) -> Self {
        let app = UnitTestApplication::start(TestServices::styled_window());
        Self { pool_size, pool: None, owner: None, _app: app }
    }

    pub fn setup_same_parent(&mut self) {
        let pool = RecyclePool::new();
        let owner = Panel::new();
        let owner_ctrl: Ref<Control> = owner.clone().upcast();
        for _ in 0..self.pool_size {
            let element: Ref<Control> = Border::new().upcast();
            owner.children().add(&element);
            pool.put_element_with_owner(element, "card", Some(owner_ctrl.clone())).unwrap();
        }
        self.pool = Some(pool);
        self.owner = Some(owner);
    }

    pub fn same_parent_reuse(&self) {
        let pool = self.pool.as_ref().expect("setup ran");
        let owner: Ref<Control> = self.owner.as_ref().expect("setup ran").clone().upcast();
        for _ in 0..POOL_OPERATIONS {
            let element = pool
                .try_get_element_with_owner("card", Some(owner.clone()))
                .unwrap()
                .expect("pooled element");
            pool.put_element_with_owner(element, "card", Some(owner.clone())).unwrap();
        }
    }

    pub fn setup_multi_key(&mut self) {
        let pool = RecyclePool::new();
        let owner = Panel::new();
        let owner_ctrl: Ref<Control> = owner.clone().upcast();
        for k in 0..8usize {
            let key = format!("key-{k}");
            for _ in 0..self.pool_size {
                let element: Ref<Control> = Border::new().upcast();
                owner.children().add(&element);
                pool.put_element_with_owner(element, &key, Some(owner_ctrl.clone())).unwrap();
            }
        }
        self.pool = Some(pool);
        self.owner = Some(owner);
    }

    pub fn multi_key_reuse(&self) {
        let pool = self.pool.as_ref().expect("setup ran");
        let owner: Ref<Control> = self.owner.as_ref().expect("setup ran").clone().upcast();
        let keys = ["key-0", "key-1", "key-2", "key-3", "key-4", "key-5", "key-6", "key-7"];
        for i in 0..POOL_OPERATIONS as usize {
            let key = keys[(i * 3) & 7];
            let element = pool
                .try_get_element_with_owner(key, Some(owner.clone()))
                .unwrap()
                .expect("pooled element");
            pool.put_element_with_owner(element, key, Some(owner.clone())).unwrap();
        }
    }
}

pub struct ElementFactoryBenchmarks {
    wrapper: Option<Rc<ItemTemplateWrapper>>,
    recycling: Option<Ref<RecyclingElementFactory>>,
    owner: Option<Ref<Panel>>,
    data: BoxedValue,
    _app: UnitTestApplicationScope,
}

impl ElementFactoryBenchmarks {
    pub fn new() -> Self {
        let app = UnitTestApplication::start(TestServices::styled_window());
        Self {
            wrapper: None,
            recycling: None,
            owner: None,
            data: Rc::new("Item 00001".to_string()),
            _app: app,
        }
    }

    pub fn setup_wrapper(&mut self) {
        let owner = Panel::new();
        let owner_ctrl: Ref<Control> = owner.clone().upcast();
        let wrapper = ItemTemplateWrapper::new(card_template());
        // Pre-populate pool with 64 elements owned by this panel (typical scrolling state).
        let mut primed = Vec::with_capacity(64);
        for _ in 0..64 {
            let args = ElementFactoryGetArgs::new(Some(self.data.clone()), Some(owner_ctrl.clone()));
            let el = wrapper.get_element(&args).unwrap();
            owner.children().add(&el);
            primed.push(el);
        }
        for el in primed {
            let args = ElementFactoryRecycleArgs::new(el, Some(owner_ctrl.clone()));
            wrapper.recycle_element(&args).unwrap();
        }
        self.wrapper = Some(wrapper);
        self.owner = Some(owner);
    }

    pub fn item_template_wrapper_reuse(&self) {
        let wrapper = self.wrapper.as_ref().expect("setup ran");
        let owner: Ref<Control> = self.owner.as_ref().expect("setup ran").clone().upcast();
        for _ in 0..FACTORY_OPERATIONS {
            let get_args = ElementFactoryGetArgs::new(Some(self.data.clone()), Some(owner.clone()));
            let el = wrapper.get_element(&get_args).unwrap();
            let rec_args = ElementFactoryRecycleArgs::new(el, Some(owner.clone()));
            wrapper.recycle_element(&rec_args).unwrap();
        }
    }

    pub fn setup_recycling_factory(&mut self) {
        let owner = Panel::new();
        let owner_ctrl: Ref<Control> = owner.clone().upcast();
        let factory = RecyclingElementFactory::new();
        factory.set_recycle_pool(Some(RecyclePool::new()));
        factory.templates().add("card".to_string(), card_template());
        let iface = factory.as_element_factory();
        let mut primed = Vec::with_capacity(64);
        for _ in 0..64 {
            let args = ElementFactoryGetArgs::new(Some(self.data.clone()), Some(owner_ctrl.clone()));
            let el = iface.get_element(&args).unwrap();
            owner.children().add(&el);
            primed.push(el);
        }
        for el in primed {
            let args = ElementFactoryRecycleArgs::new(el, Some(owner_ctrl.clone()));
            iface.recycle_element(&args).unwrap();
        }
        self.recycling = Some(factory);
        self.owner = Some(owner);
    }

    pub fn recycling_factory_single_template(&self) {
        let factory = self.recycling.as_ref().expect("setup ran").as_element_factory();
        let owner: Ref<Control> = self.owner.as_ref().expect("setup ran").clone().upcast();
        for _ in 0..FACTORY_OPERATIONS {
            let get_args = ElementFactoryGetArgs::new(Some(self.data.clone()), Some(owner.clone()));
            let el = factory.get_element(&get_args).unwrap();
            let rec_args = ElementFactoryRecycleArgs::new(el, Some(owner.clone()));
            factory.recycle_element(&rec_args).unwrap();
        }
    }
}

pub fn register(registry: &mut Registry) {
    let mut pool_class = registry.class("repeater", "RecyclePoolBenchmarks");
    for pool_size in [10, 64] {
        pool_class
            .benchmark_with_iteration_setup(
                "same_parent_reuse",
                format!("PoolSize={pool_size}"),
                move || RecyclePoolBenchmarks::new(pool_size),
                |b| b.setup_same_parent(),
                |b| b.same_parent_reuse(),
            )
            .operations_per_invoke(POOL_OPERATIONS);
        pool_class
            .benchmark_with_iteration_setup(
                "multi_key_reuse",
                format!("PoolSize={pool_size}"),
                move || RecyclePoolBenchmarks::new(pool_size),
                |b| b.setup_multi_key(),
                |b| b.multi_key_reuse(),
            )
            .operations_per_invoke(POOL_OPERATIONS);
    }

    let mut factory_class = registry.class("repeater", "ElementFactoryBenchmarks");
    factory_class
        .benchmark_with_iteration_setup(
            "item_template_wrapper_reuse",
            "",
            ElementFactoryBenchmarks::new,
            |b| b.setup_wrapper(),
            |b| b.item_template_wrapper_reuse(),
        )
        .baseline()
        .operations_per_invoke(FACTORY_OPERATIONS);
    factory_class
        .benchmark_with_iteration_setup(
            "recycling_factory_single_template",
            "",
            ElementFactoryBenchmarks::new,
            |b| b.setup_recycling_factory(),
            |b| b.recycling_factory_single_template(),
        )
        .operations_per_invoke(FACTORY_OPERATIONS);
}

#[cfg(test)]
mod tests {
    #[test]
    fn recycle_pool_benchmarks() {
        ferroui_benchmarks::harness::smoke_class(super::register, "RecyclePoolBenchmarks");
    }

    #[test]
    fn element_factory_benchmarks() {
        ferroui_benchmarks::harness::smoke_class(super::register, "ElementFactoryBenchmarks");
    }
}
