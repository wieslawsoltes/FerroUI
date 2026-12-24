//! ferroui-controls-wizard
//!
//! Guided workflows with explicit completion evidence:
//!
//! - [`WizardDefinition`]: the steps of a workflow with their requirements and how each is
//!   completed ([`WizardCompletionRule`]): acknowledged, a live condition of the host, or the
//!   receipt of a real host operation. Plain `serde` data.
//! - [`WizardSession`]: the current step, live conditions, scoped [`WizardActionTicket`]s for host
//!   operations and conservative [`WizardCheckpoint`]s. Advancing a guide never runs an operation
//!   or invents its success.
//! - [`Wizard`]: the control that shows a session around the host's own feature controls, and its
//!   parts [`WizardHeader`](primitives::WizardHeader), [`WizardStepView`](primitives::WizardStepView)
//!   and [`WizardFooter`](primitives::WizardFooter), with control themes for the Fluent, Simple and
//!   WinUI themes.
//!
//! The control themes are not part of the base themes: an application that uses the controls
//! includes the styles of the crate for its theme, and one that does not links none of this
//! crate:
//!
//! ```xml
//! <StyleInclude Source="ferres://FerroUI.Controls.Wizard/Themes/WinUI/WinUI.xaml" />
//! ```
//!
//! or, in code, `styles.add(WizardWinUITheme::new().as_style())` (one class per theme), which links that
//! theme's styles alone.
//!
//! The types are in the default XML namespace of FerroUI: `<Wizard>`, `<WizardFooter>`, no
//! prefix. With the feature `view` the crate also has their elements for the declarative API
//! (`ferroui_controls_wizard::view`).

// The compiled markup names the types of the crate by the name of the crate.
extern crate self as ferroui_controls_wizard;

// `compiled_xaml` (the compiled markup of the theme documents) and `compiled_markup` (the loader
// table of the crate and `register()`), which the build script generates.
ferroui_markup_xaml::include_compiled_xaml!();

#[cfg(any(test, feature = "document-assets"))]
mod assets;
mod markup;
mod register_types;
mod rust_paths;
mod themes;
#[cfg(feature = "view")]
pub mod view;
mod wizard;
mod wizard_definition;
mod wizard_parts;
mod wizard_session;

pub use register_types::{register_types, ASSEMBLY};
pub use themes::{WizardFluentTheme, WizardSimpleTheme, WizardWinUITheme};
pub use wizard::Wizard;
pub use wizard_definition::{WizardCompletionRule, WizardDefinition, WizardRequirement, WizardStepDefinition};
pub use wizard_session::{
    WizardActionOutcome, WizardActionTicket, WizardAdvance, WizardCheckpoint, WizardError, WizardSession,
    WizardStatus, WizardStepReadiness,
};

/// The parts of the [`Wizard`] (namespace `FerroUI.Controls.Primitives`), for a host that puts
/// them into its own layout.
pub mod primitives {
    pub use crate::wizard_parts::{WizardFooter, WizardHeader, WizardStepView};
}

#[cfg(test)]
mod tests;
