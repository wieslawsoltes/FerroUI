//! ferroui-view
//!
//! A declarative way to write FerroUI user interfaces in Rust, without XAML:
//! elements built with chained setters (`button().content("Add").on_click(..)`)
//! or with the [`rsx!`] macro, state held in signals that the properties of
//! controls follow, and children that follow state.
//!
//! The pieces (`docs/declarative-ui.md` has the design):
//!
//! - [`Element`]: a description of controls, their property values,
//!   handlers and children. It is data, compared by value, so that the
//!   reconciler can compare two trees and patch controls; mounting makes the
//!   controls ([`Element::mount`]).
//! - Builders: a function per control class (`button()`, `stack_panel()`)
//!   and a trait per class with a setter per property and a handler per routed
//!   event, generated from the sources (`scripts/generate_view_builders.py`).
//! - Reactivity: [`Signal`], [`Memo`], [`effect`], owned by an [`Owner`].
//!   A setter given a signal or a closure makes the property follow it.
//! - Children that follow state: [`for_each`] (keyed), [`show`], [`dynamic`].
//! - Components that run again: [`rerender`] and `#[component(rerender)]`,
//!   with their state in [hooks](hooks) ([`use_signal`], [`use_effect`], ...);
//!   the reconciler compares what they return with what they returned before
//!   and patches the controls.
//! - Patterns of larger applications: futures run by a component
//!   ([`use_future`], [`suspense`], [`sleep`]), error boundaries
//!   ([`error_boundary()`]), and navigation between views ([`router()`],
//!   [`route`], [`use_router`]).
//! - With the feature `desktop`: [`launch`] runs an application whose main
//!   window is an element, rendered by ProGPU (zero Skia, zero HarfBuzz). With
//!   `skia` or `vello-gpu` (`vello`, `vello-hybrid`) instead, the same entry
//!   points render with Skia or Vello and ProGPU is not linked.
//!
//! # Typed forms first
//!
//! What has a text form in XAML also has a typed one here, which the compiler checks and which
//! links no parser. Text stays the form for a value that comes from data at run time.
//!
//! | What | Typed | Text |
//! |---|---|---|
//! | Selector | `style(of::<Button>().class("a").pressed())` | `style("Button.a:pressed")` |
//! | Grid | `row_definitions([auto(), star(1.0), px(40.0)])` | `row_definitions("Auto,*,40")` |
//! | Path | `path!("M0 0L10 10z")`, `path_data().move_to(..)` | `Geometry::parse(..)` |
//! | Gesture | `ctrl(KeyCode::S).shift()` | `KeyGesture::parse("Ctrl+Shift+S")` |
//! | Transform | `translate(1.0, 2.0).rotate(45.0)` | `TransformOperations::parse(..)` |
//! | Shadow, effect | `shadow(0.0, 2.0, 4.0, color)`, `blur(5.0)` | `BoxShadows::parse(..)`, `Effect::parse(..)` |
//! | Brush | `rgb(0x1E293B)`, `linear_gradient(..)` | `"#1E293B"` |
//! | Binding | `Person::NAME.two_way()` (`#[derive(ViewModel)]`) | `Binding` with a path |
//! | Route | `#[derive(Route)]`, `navigate_to(&route)` | `route("/people/:id", ..)` |
//! | Resource | `.dynamic_resource(property, keys::Name)` | the same with `"Name"` |
//! | Theme | `control_theme::<T>()`, `resource_dictionary()` | XAML |
//!
//! ```ignore
//! use ferroui_view::prelude::*;
//!
//! fn counter() -> Element {
//!     let count = signal(0);
//!     stack_panel()
//!         .spacing(8.0)
//!         .child(text_block().text(move || format!("Count: {}", count.get())))
//!         .child(button().content("Increment").on_click(move |_| count.update(|c| *c += 1)))
//!         .into()
//! }
//! ```

// The expansions of the macros name the crate; its own tests use them too.
extern crate self as ferroui_view;

mod animation;
#[cfg(feature = "behaviors")]
pub mod behavior;
pub mod async_data;
pub mod builder;
mod component_host;
mod control_flow;
pub mod diagnostics;
mod conversions;
pub mod element;
pub mod error_boundary;
mod extras;
pub mod hooks;
pub mod hot;
mod image;
pub mod inspect;
mod model_binding;
mod mount;
pub mod mount_arena;
mod path_data;
pub mod reactive;
mod register_types;
mod resources;
pub mod router;
mod rust_paths;
mod style;
mod style_resources;
mod table_columns;
mod template;
#[cfg(feature = "treedatagrid")]
mod tree_data_grid_columns;
mod visual_states;
mod theme;
mod values;
pub mod xaml;

#[cfg(feature = "desktop-platform")]
mod app;

/// The generated builders (see the module documentation).
pub mod generated {
    pub mod builders;
    #[cfg(feature = "color-picker")]
    pub mod color_picker;
    #[cfg(feature = "dialogs")]
    pub mod dialogs;
    #[cfg(feature = "inking")]
    pub mod inking;
    #[cfg(feature = "markdown")]
    pub mod markdown;
    pub mod pseudo_classes;
    #[cfg(feature = "reactiveui")]
    pub mod reactiveui;
    #[cfg(feature = "repeater")]
    pub mod repeater;
    #[cfg(feature = "treedatagrid")]
    pub mod treedatagrid;
}

pub use builder::{Bind, Builder, El, ElementBuilder, FromValue, IntoProp, IntoValue, TypedProperty, ViewClass};
#[doc(hidden)]
pub use ferroui_base::diagnostics::{RsxSourceInfo, RsxSourceLocation};
pub use control_flow::{dynamic, for_each, show, show_else, NodeRef};
pub use diagnostics::{clear_diagnostics_handler, set_diagnostics_handler, Diagnostic};
pub use element::{rerender, ComponentElement, Element, IntoChild, IntoChildren, IntoElement, Key};
pub use component_host::{register_component, ComponentHost, View};
pub use hooks::{
    use_data_context, use_data_context_value, use_effect, use_effect_with, use_hook, use_memo, use_parent_control,
    use_parent_property, use_resource, use_resource_as, use_signal, use_theme_resource, use_theme_variant,
};
pub use image::{asset_image, embedded_image};
pub use animation::{
    animation, ms, transition, transition_eased, transitions, use_animation, AnimationBuilder, KeyFrameBuilder,
    Transitionable,
};
pub use ferroui_base::styling::{Selector, Selectors};
pub use generated::pseudo_classes::PseudoClassSelectors;
pub use ferroui_base::controls::ThemeResourceKey;
pub use resources::{ResourceKeyFor, ResourceValueConverter};
pub use style::{
    any, any_of, is_type, nesting, of, parse_selector, style, style_of, AnySelector, IntoSelector, StyleBuilder,
    TypedSelector,
};
pub use visual_states::{set_visual_state, visual_state, visual_state_group, ViewState, ViewStateGroup};
pub use inspect::{inspector, mounted_trees, InstanceKind, InstanceNode, MountedTree, PropertyInfo};
#[cfg(feature = "desktop-platform")]
pub use inspect::{attach_inspector, open_inspector};
pub use model_binding::{BindableTo, ModelBinding, ModelProperty, ReadOnlyModelProperty};
pub use mount::{view_stats, ViewStats};
pub use path_data::{path_data, PathBuilder, PathData};
pub use template::template;
#[doc(hidden)]
pub use template::template_with_editor_source;
pub use table_columns::{TableViewColumnBuilder, table_column, table_columns};
#[cfg(feature = "treedatagrid")]
pub use tree_data_grid_columns::{
    TreeDataGridColumnBuilder, tree_data_grid_check_box_column, tree_data_grid_columns,
    tree_data_grid_expander_column, tree_data_grid_row_header_column, tree_data_grid_template_column,
    tree_data_grid_text_column,
};
pub use theme::{
    control_template, control_template_with, control_theme, control_theme_of, resource_dictionary, ControlThemeBuilder,
    ResourceDictionaryBuilder,
};
pub use ferroui_base::input::Key as KeyCode;
pub use values::{
    alt, argb, blur, ctrl, drop_shadow, linear_gradient, meta, rgb, rotate, scale, shadow, shift, skew, translate,
    BoxShadowOptions, KeyGestureModifiers, LinearGradient, Transforms,
};
pub use register_types::{register_types, ASSEMBLY};
#[cfg(feature = "xaml")]
pub use xaml::{load_xaml, load_xaml_uri, use_xaml};
pub use extras::{auto, px, star, GridDefinitionSizes, GridDefinitions, GridDefinitionsText, GridLengths, IntoGridLengths};
pub use ferroui_controls::GridLength;
pub use async_data::{sleep, suspense, use_future, AsyncState};
pub use error_boundary::{error_boundary, ErrorInfo};
pub use router::{
    route, router, try_use_router, typed_route, use_router, RouteDef, RouteMatch, RouteParamError, Router, TypedRoute,
};
pub use reactive::{
    batch, effect, enter_frame_batch, flush_pending_effects, frame_batch, memo, on_cleanup, provide_context, signal,
    untrack, use_context, Memo, Owner, ReactiveFrameBatchGuard, Signal, TwoWay,
};

#[cfg(feature = "desktop-platform")]
pub use app::{launch, launch_themed, launch_themed_with_builder, launch_with, mount_window, open_window};

pub use ferroui_view_macros::{component, path, rsx, template, Route, ViewModel};

/// What the expansion of `#[derive(ViewModel)]` names.
#[doc(hidden)]
pub mod __model {
    pub use ferroui_base::data::model::{Event, INotifyPropertyChanged};
}

/// What the expansion of [`path!`] names.
#[doc(hidden)]
pub mod __path {
    pub use ferroui_base::media::{FillRule, PathCommand, SweepDirection};
    pub use ferroui_base::{Point, Size};
}

/// Everything an application written with the builders or the macro uses.
pub mod prelude {
    pub use crate::{table_column, table_columns};
    pub use crate::generated::builders::*;
    pub use crate::{set_visual_state, visual_state, visual_state_group, ViewState, ViewStateGroup};
    #[cfg(feature = "color-picker")]
    pub use crate::generated::color_picker::*;
    #[cfg(feature = "dialogs")]
    pub use crate::generated::dialogs::*;
    #[cfg(feature = "inking")]
    pub use crate::generated::inking::*;
    #[cfg(feature = "markdown")]
    pub use crate::generated::markdown::*;
    #[cfg(feature = "reactiveui")]
    pub use crate::generated::reactiveui::*;
    #[cfg(feature = "repeater")]
    pub use crate::generated::repeater::*;
    #[cfg(feature = "treedatagrid")]
    pub use crate::generated::treedatagrid::*;
    #[cfg(feature = "treedatagrid")]
    pub use crate::{
        tree_data_grid_check_box_column, tree_data_grid_columns, tree_data_grid_expander_column,
        tree_data_grid_row_header_column, tree_data_grid_template_column, tree_data_grid_text_column,
    };
    pub use crate::{
        animation, batch, component, dynamic, effect, for_each, memo, ms, on_cleanup, provide_context, rerender, rsx, show,
        show_else, style, transition, transitions, use_animation, use_resource, use_resource_as, use_theme_variant,
        signal, template, untrack, use_context, use_data_context, use_effect, use_effect_with, use_hook, use_memo,
        use_signal, Bind, ComponentHost, El, Element, ElementBuilder, GridDefinitions, GridDefinitionsText, IntoChild, IntoChildren, IntoElement, Key, Memo,
        NodeRef, Owner, Signal, TwoWay,
    };
    pub use crate::{
        any, any_of, is_type, nesting, of, style_of, AnySelector, IntoSelector, PseudoClassSelectors, Selector, Selectors,
        TypedSelector,
    };
    pub use crate::{auto, px, star, GridDefinitionSizes, GridLength, GridLengths, IntoGridLengths};
    pub use crate::{path, path_data, PathBuilder, PathData};
    pub use crate::{ModelBinding, ModelProperty, ReadOnlyModelProperty, ViewModel};
    pub use crate::{typed_route, Route, RouteParamError, TypedRoute};
    pub use crate::{use_theme_resource, ResourceKeyFor, ThemeResourceKey};
    pub use crate::{
        control_template, control_template_with, control_theme, control_theme_of, resource_dictionary,
        ControlThemeBuilder, ResourceDictionaryBuilder,
    };
    pub use crate::{
        alt, argb, blur, ctrl, drop_shadow, linear_gradient, meta, rgb, rotate, scale, shadow, shift, skew, translate,
        BoxShadowOptions, KeyCode, KeyGestureModifiers, LinearGradient, Transforms,
    };
    pub use crate::{
        error_boundary, route, router, sleep, suspense, try_use_router, use_future, use_router, AsyncState, ErrorInfo, RouteDef,
        RouteMatch, Router,
    };
    #[cfg(feature = "desktop-platform")]
    pub use crate::{launch, launch_themed, launch_with, mount_window, open_window};
}

#[cfg(test)]
mod default_xml_namespace_tests;
#[cfg(test)]
mod lean_formal_tests;
#[cfg(test)]
mod tests;
