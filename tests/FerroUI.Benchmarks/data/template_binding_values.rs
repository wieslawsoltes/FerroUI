//! Changing a property of the templated parent a hundred times under a
//! binding to it.

use crate::harness::Registry;
use ferroui_base::data::{BindingMode, TemplateBinding};
use ferroui_base::reactive::IDisposable;
use ferroui_base::{BoxedValue, Ref};
use ferroui_controls::presenters::ContentPresenter;
use ferroui_controls::primitives::HeaderedContentControl;
use ferroui_controls::{ContentControl, Control, Decorator};
use ferroui_markup_xaml::xaml_il::runtime::compiled::bind_template_binding;
use std::rc::Rc;

pub struct TemplateBindingValues {
    target: Ref<Decorator>,
    templated_parent: Ref<Control>,
}

impl TemplateBindingValues {
    pub fn new() -> Self {
        let target = Decorator::new();
        let templated_parent = Control::new();

        target.set_templated_parent(&templated_parent);

        Self { target, templated_parent }
    }

    pub fn produce_template_binding_value_one_way(&self) {
        let target = &self.target;
        let binding = TemplateBinding::new(Control::tag_property());

        let d = target.bind_binding(Control::tag_property(), &binding);

        for i in 0..100_i32 {
            self.templated_parent.set_tag(Some(Rc::new(i) as BoxedValue));
        }

        d.dispose();
    }

    pub fn produce_template_binding_value_two_way(&self) {
        let target = &self.target;
        let binding = TemplateBinding::new(Control::tag_property()).with_mode(BindingMode::TwoWay);

        let d = target.bind_binding(Control::tag_property(), &binding);

        for i in 0..100_i32 {
            self.templated_parent.set_tag(Some(Rc::new(i * 2) as BoxedValue));
            target.set_current_value(Control::tag_property(), Some(Rc::new((i * 2) + 1) as BoxedValue));
        }

        d.dispose();
    }
}

/// What the template of nearly every control binds: the content of the control, or its header, as the content of a
/// presenter. With a binding made in code, or in a template of another language.
pub struct TemplateBindingContents {
    presenter: Ref<ContentPresenter>,
    control: Ref<HeaderedContentControl>,
    texts: [BoxedValue; 2],
}

impl TemplateBindingContents {
    pub fn new() -> Self {
        let presenter = ContentPresenter::new();
        let control = HeaderedContentControl::new();

        presenter.set_templated_parent(&control);

        Self { presenter, control, texts: ["first", "second"].map(|text| Rc::new(text.to_string()) as BoxedValue) }
    }

    pub fn produce_content(&self) {
        let binding = TemplateBinding::new(ContentControl::content_property());
        let d = self.presenter.bind_binding(ContentPresenter::content_property(), &binding);

        for i in 0..100 {
            self.control.set_content(Some(self.texts[i % 2].clone()));
        }

        d.dispose();
    }

    pub fn produce_header(&self) {
        let binding = TemplateBinding::new(HeaderedContentControl::header_property());
        let d = self.presenter.bind_binding(ContentPresenter::content_property(), &binding);

        for i in 0..100 {
            self.control.set_header(Some(self.texts[i % 2].clone()));
        }

        d.dispose();
    }
}

/// The same in a compiled theme, whose presenter follows the control without an expression of its own.
pub struct TemplateContents {
    _presenter: Ref<ContentPresenter>,
    control: Ref<ContentControl>,
    texts: [BoxedValue; 2],
}

impl TemplateContents {
    pub fn new() -> Self {
        let presenter = ContentPresenter::new();
        let control = ContentControl::new();

        let (target, source) = (ContentPresenter::content_property(), ContentControl::content_property());
        bind_template_binding(&presenter.clone().upcast(), target.as_property(), source.as_property(), 0, 0).expect("a binding");
        presenter.set_templated_parent(&control);

        Self { _presenter: presenter, control, texts: ["first", "second"].map(|text| Rc::new(text.to_string()) as BoxedValue) }
    }

    pub fn produce_content(&self) {
        for i in 0..100 {
            self.control.set_content(Some(self.texts[i % 2].clone()));
        }
    }
}

pub fn register(registry: &mut Registry) {
    let mut class = registry.class("data", "TemplateBindingValues");
    class.benchmark("produce_template_binding_value_one_way", "", TemplateBindingValues::new, |b| {
        b.produce_template_binding_value_one_way()
    });
    class.benchmark("produce_template_binding_value_two_way", "", TemplateBindingValues::new, |b| {
        b.produce_template_binding_value_two_way()
    });

    let mut class = registry.class("data", "TemplateBindingContents");
    class.benchmark("produce_content", "", TemplateBindingContents::new, |b| b.produce_content());
    class.benchmark("produce_header", "", TemplateBindingContents::new, |b| b.produce_header());

    let mut class = registry.class("data", "TemplateContents");
    class.benchmark("produce_content", "", TemplateContents::new, |b| b.produce_content());
}

#[cfg(test)]
mod tests {
    #[test]
    fn template_binding_values() {
        crate::harness::smoke_class(super::register, "TemplateBindingValues");
        crate::harness::smoke_class(super::register, "TemplateBindingContents");
        crate::harness::smoke_class(super::register, "TemplateContents");
    }
}
