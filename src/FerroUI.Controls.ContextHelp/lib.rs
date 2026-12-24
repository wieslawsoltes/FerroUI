//! ferroui-controls-context-help
//!
//! Contextual help that explains the controls of an application without owning their actions:
//!
//! - [`HelpCatalog`]: validated [`HelpTopic`]s with their anchors (the names of the controls they
//!   explain), search and related links; plain `serde` data a host builds or loads.
//! - [`HelpSession`]: what is shown, the back and forward history and inspect mode, with
//!   persistable [`HelpSessionSnapshot`]s.
//! - [`HelpCalloutLayout`]: where a card goes beside its control inside a viewport, the
//!   spotlight on the visible part of the control and the dimmed rest.
//! - [`HelpCard`] and [`HelpOverlay`]: the controls that show a topic and place it beside its
//!   control, with control themes for the Fluent, Simple and WinUI themes.
//!
//! The control themes are not part of the base themes: an application that uses the controls
//! includes the styles of the crate for its theme, and one that does not links none of this
//! crate:
//!
//! ```xml
//! <StyleInclude Source="ferres://FerroUI.Controls.ContextHelp/Themes/WinUI/WinUI.xaml" />
//! ```
//!
//! or, in code, `styles.add(ContextHelpWinUITheme::new().as_style())` (one class per theme), which links that
//! theme's styles alone.
//!
//! The types are in the default XML namespace of FerroUI: `<HelpOverlay>`, `<HelpCard>`, no
//! prefix. With the feature `view` the crate also has their elements for the declarative API
//! (`ferroui_controls_context_help::view`).

// The compiled markup names the types of the crate by the name of the crate.
extern crate self as ferroui_controls_context_help;

// `compiled_xaml` (the compiled markup of the theme documents) and `compiled_markup` (the loader
// table of the crate and `register()`), which the build script generates.
ferroui_markup_xaml::include_compiled_xaml!();

#[cfg(any(test, feature = "document-assets"))]
mod assets;
mod help_callout_layout;
mod help_card;
mod help_catalog;
mod help_overlay;
mod help_session;
mod markup;
mod register_types;
mod rust_paths;
mod themes;
#[cfg(feature = "view")]
pub mod view;

pub use help_callout_layout::{HelpAnchorVisibility, HelpCalloutLayout, HelpCalloutOptions, HelpPlacementMode};
pub use help_card::{HelpCard, HelpTopicRequestedEventArgs};
pub use help_catalog::{HelpCatalog, HelpCatalogError, HelpSearchResult, HelpSection, HelpShortcut, HelpTopic};
pub use help_overlay::HelpOverlay;
pub use help_session::{HelpMode, HelpSession, HelpSessionError, HelpSessionSnapshot};
pub use register_types::{register_types, ASSEMBLY};
pub use themes::{ContextHelpFluentTheme, ContextHelpSimpleTheme, ContextHelpWinUITheme};

#[cfg(test)]
mod tests;
