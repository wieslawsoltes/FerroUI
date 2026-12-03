//! ferroui-controls-markdown
//!
//! [`MarkdownTextBlock`] shows Markdown with the rich text elements of FerroUI, so its text is
//! laid out, selected and drawn as the text of a `RichTextBlock` is. It reads CommonMark with the
//! extensions of GitHub Flavored Markdown: tables, task lists, strikethrough, footnotes, autolinks
//! and alerts. An application that does not use the control links none of this crate.
//!
//! ```xml
//! <MarkdownTextBlock Markdown="{Binding ReadMe}" LinkCommand="{Binding OpenLink}" />
//! ```
//!
//! The control theme is part of this crate, one document for each theme of FerroUI; an
//! application includes the one of its theme:
//!
//! ```xml
//! <StyleInclude Source="ferres://FerroUI.Controls.Markdown/Themes/Fluent/Fluent.xaml" />
//! ```
//!
//! or, in code, `styles.add(MarkdownTextBlockFluentTheme::new().as_style())`
//! ([`MarkdownTextBlockFluentTheme`], [`MarkdownTextBlockSimpleTheme`],
//! [`MarkdownTextBlockWinUITheme`], [`MarkdownTextBlockMacOSTheme`],
//! [`MarkdownTextBlockMaterialTheme`]), which links that theme alone.
//!
//! The text is treated as untrusted input: HTML is shown as text, a link opens only with an
//! `http`, `https` or `mailto` address, and an image is loaded only by the resolver the
//! application sets ([`MarkdownTextBlock::set_image_resolver`]) or from the assets of the
//! application (`ImageBaseUri`); otherwise its alternative text is shown. Fenced code blocks are
//! coloured by the highlighter the application sets ([`MarkdownTextBlock::set_code_highlighter`];
//! with the feature `textmate`, [`TextMateCodeHighlighter`]).

// The markup of other crates and the compiled markup of this one name the types of this crate by
// the name of the crate.
extern crate self as ferroui_controls_markdown;

// `compiled_xaml` (the compiled markup of the theme documents) and `compiled_markup` (the loader
// table of the crate and `register()`), which the build script generates.
ferroui_markup_xaml::include_compiled_xaml!();

#[cfg(any(test, feature = "document-assets"))]
mod assets;
mod autolink;
mod automation;
mod builder;
mod highlighting;
mod markdown_text_block;
mod register_types;
mod rust_paths;
mod themes;
#[cfg(feature = "textmate")]
mod textmate;

pub use automation::{MarkdownHeadingAutomationPeer, MarkdownTextBlockAutomationPeer};
pub use highlighting::{MarkdownCodeHighlighter, MarkdownCodeToken};
pub use markdown_text_block::{MarkdownImageResolver, MarkdownTextBlock};
pub use register_types::{register_classes, register_types, ASSEMBLY};
pub use themes::{
    MarkdownTextBlockFluentTheme, MarkdownTextBlockMacOSTheme, MarkdownTextBlockMaterialTheme, MarkdownTextBlockSimpleTheme,
    MarkdownTextBlockWinUITheme,
};
#[cfg(feature = "textmate")]
pub use textmate::TextMateCodeHighlighter;

#[cfg(test)]
mod tests;
