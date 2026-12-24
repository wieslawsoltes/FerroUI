//! `Controls/SemanticZoom.xaml`, converted from XAML by `scripts/themes/xaml_to_rust.py` (#988).
//!
//! Generated: change the document or the converter and run the converter again
//! (docs/xaml-themes.md, section 10). The header of the document:
//!
//! Ported from microsoft-ui-xaml (https://github.com/microsoft/microsoft-ui-xaml),
//! commit 7e4b0c2096be402f51cc8f7d203ebf67cff183d0:
//!   dxaml/xcp/dxaml/themes/generic.xaml (the implicit style of SemanticZoom; its resources are in
//!   Resources/Generic.xaml)
//! Copyright (c) Microsoft Corporation. Licensed under the MIT License (see NOTICE.md of the crate).
//!
//! The template of WinUI's SemanticZoom, which FerroUI ports as a control (ferroui-controls,
//! docs/porting/winui-controls.md, section 10.20); the Fluent theme has no document for it.
//! Translation notes (docs/porting/winui-theme.md, section 4):
//! - The ScrollViewer of DirectManipulation (its scroll and zoom modes, rails and the zoom factors
//!   0.5 to 1) is left out with the pinch it serves; the Grid it holds, with the padding, the
//!   background and the border of the control, is a Border around the two presenters. The
//!   CompositeTransforms of the presenters are left out: the control zooms the presenters'
//!   composition visuals (section 10.20).
//! - SemanticZoomStates: ZoomOutView is the :zoomed-out pseudo-class. Its storyboards
//!   (FadeInThemeAnimation, FadeOutThemeAnimation of the presenters) are the cross-fade the
//!   control runs on the compositor; at rest the control sets the opacity and the hit testing of
//!   the presenters itself, so the states set nothing here.
//! - ZoomOutButtonStates: ZoomOutButtonVisible is the :zoom-out-button-visible pseudo-class; the
//!   hidden state (opacity 0, IsHitTestVisible False) is the button's own setters. The delay of the
//!   transition to the hidden state (BeginTime 0:0:3) is the control's; the fades are not ported.
//! - UseSystemFocusVisuals is FerroUI's focus visual of the button; IsTabStop False is Focusable
//!   False.

#![allow(unused_imports, clippy::all)]

use crate::rust_theme::prelude::*;
use ferroui_base::controls::ResourceDictionary;
use ferroui_base::input::InputElement;
use ferroui_base::input::KeyboardNavigation;
use ferroui_base::input::KeyboardNavigationMode;
use ferroui_base::layout::HorizontalAlignment;
use ferroui_base::layout::Layoutable;
use ferroui_base::layout::VerticalAlignment;
use ferroui_base::media::Brush;
use ferroui_base::Thickness;
use ferroui_base::Visual;
use ferroui_controls::presenters::ContentPresenter;
use ferroui_controls::primitives::TemplatedControl;
use ferroui_controls::Border;
use ferroui_controls::Button;
use ferroui_controls::ContentControl;
use ferroui_controls::Control;
use ferroui_controls::Decorator;
use ferroui_controls::Grid;
use ferroui_controls::SemanticZoom;
use ferroui_markup_xaml::rust_theme::class;
use ferroui_markup_xaml::rust_theme::named;
use ferroui_markup_xaml::rust_theme::type_key;

/// Adds the resources of the document to `resources`.
pub(crate) fn merge(resources: &Resources) -> Result {
    resources.control_theme(type_key::<SemanticZoom>(), semantic_zoom_theme);
    Ok(())
}

/// The resource dictionary of the document, declared in `scope`: the document included
/// (`ResourceInclude`) rather than merged.
#[allow(dead_code)]
pub(crate) fn build(scope: &Scope) -> Result<Ref<ResourceDictionary>> {
    let dictionary = ResourceDictionary::new();
    merge(&Resources::new(&dictionary, scope))?;
    Ok(dictionary)
}

/// The template of `SemanticZoom` of `semantic_zoom_theme`.
fn semantic_zoom_theme_template(t: &Template<SemanticZoom>) -> Result<Ref<Control>> {
    Ok(t.make(Grid::new())
        .children([
            t.make(Border::new())
                .template_bind(Decorator::padding_property(), TemplatedControl::padding_property())
                .template_bind(Border::background_property(), TemplatedControl::background_property())
                .template_bind(
                    Border::border_brush_property(),
                    TemplatedControl::border_brush_property(),
                )
                .template_bind(
                    Border::border_thickness_property(),
                    TemplatedControl::border_thickness_property(),
                )
                .child(
                    Decorator::child_property(),
                    t.make(Grid::new()).children([
                        t.make(ContentPresenter::new())
                            .name("ZoomedInPresenter")?
                            .template_bind(
                                ContentPresenter::content_property(),
                                SemanticZoom::zoomed_in_view_property(),
                            )
                            .control(),
                        t.make(ContentPresenter::new())
                            .name("ZoomedOutPresenter")?
                            .template_bind(
                                ContentPresenter::content_property(),
                                SemanticZoom::zoomed_out_view_property(),
                            )
                            .set(InputElement::is_hit_test_visible_property(), false)
                            .set(Visual::opacity_property(), 0.0)
                            .control(),
                    ]),
                )
                .control(),
            t.make(Button::new())
                .name("ZoomOutButton")?
                .set(InputElement::focusable_property(), false)
                .set(Layoutable::margin_property(), Thickness::new(0.0, 0.0, 19.0, 19.0))
                .set(Layoutable::horizontal_alignment_property(), HorizontalAlignment::Right)
                .set(Layoutable::vertical_alignment_property(), VerticalAlignment::Bottom)
                .dynamic(TemplatedControl::font_family_property(), "SymbolThemeFontFamily")
                .set(TemplatedControl::font_size_property(), 4.0)
                .set(
                    ContentControl::content_property(),
                    Some(value("".to_string()).expect("a value")),
                )
                .set(Layoutable::width_property(), 12.0)
                .set(Layoutable::height_property(), 12.0)
                .set(TemplatedControl::padding_property(), Thickness::uniform(0.0))
                .set(Visual::opacity_property(), 0.0)
                .set(InputElement::is_hit_test_visible_property(), false)
                .control(),
        ])
        .control())
}

/// The default control theme of `SemanticZoom`.
fn semantic_zoom_theme(theme: &StyleBuilder) -> Result {
    theme.target::<SemanticZoom>();
    theme.set(
        TemplatedControl::background_property(),
        Some(literal(Brush::parse("Transparent"))?),
    );
    theme.set(TemplatedControl::border_thickness_property(), Thickness::uniform(0.0));
    theme.set(InputElement::is_tab_stop_property(), false);
    theme.set(
        KeyboardNavigation::tab_navigation_property(),
        KeyboardNavigationMode::Once,
    );
    theme.set(SemanticZoom::is_zoom_out_button_enabled_property(), false);
    theme.template(semantic_zoom_theme_template);
    theme.style(
        nesting()
            .class(":zoom-out-button-visible")
            .template()
            .of::<Button>()
            .name("ZoomOutButton"),
        |style| {
            style.set(Visual::opacity_property(), 1.0);
            style.set(InputElement::is_hit_test_visible_property(), true);
            Ok(())
        },
    )?;
    Ok(())
}
