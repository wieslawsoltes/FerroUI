# MarkdownTextBlock

`MarkdownTextBlock` (crate `ferroui-controls-markdown`, #284) shows Markdown as rich text. It is a
`RichTextBlock` whose document is built from its `Markdown` property, so the text is laid out,
selected across blocks, copied and drawn by the same rich text path as every other rich text in
FerroUI, on every backend. Parsing is done by [pulldown-cmark](https://github.com/pulldown-cmark/pulldown-cmark)
0.13 (MIT), with its default features off.

The crate is separate from `ferroui-controls`: an application that does not use the control links
none of it, and hello world does not change.

## 1. What is shown

The control reads CommonMark with the extensions of GitHub Flavored Markdown that the parser has,
plus the autolinks extension, which the control adds:

| Markdown | Shown as |
|---|---|
| Paragraphs, soft and hard breaks | `Paragraph`, `Run`, `LineBreak` |
| Headings 1 to 6 | `Paragraph` at 2, 1.5, 1.25, 1.125, 1 and 0.875 times the font size, semibold, with the automation heading level |
| Emphasis, strong emphasis, strikethrough | `Italic`, `Bold`, `Span` with a strikethrough decoration |
| Links and images in links | `Hyperlink` (see section 4) |
| Autolinks: `<https://...>`, and bare `https://`, `http://`, `www.` and mail addresses | `Hyperlink`, following the rules of the GitHub extension |
| Ordered, bullet and task lists | Paragraphs with a number, a bullet or a check mark, indented by depth |
| Block quotes and alerts (`> [!NOTE]`, `TIP`, `IMPORTANT`, `WARNING`, `CAUTION`) | Indented paragraphs in the quote foreground; an alert has its title |
| Inline code and code blocks | Runs in the code font on the code background; fenced blocks coloured by the code highlighter |
| Tables with column alignment | A `Grid` of `RichTextBlock` cells with borders, the head row on its own background |
| Footnotes (`[^label]`) | A superscript `[n]` at the reference, the notes numbered after a thematic break at the end |
| Thematic breaks | A rule as wide as the control |
| Images | `Image` in an `InlineUIContainer`, at most as wide as the control, named by its alternative text (see section 5) |
| HTML | The text of the HTML, never interpreted |

## 2. XAML

The control is in the default XML namespace, without a prefix:

```xml
<MarkdownTextBlock Markdown="{Binding ReadMe}" LinkCommand="{Binding OpenLink}" />
```

Its control theme comes from the crate, one document for each theme of FerroUI. An application
includes the one of its theme:

```xml
<StyleInclude Source="ferres://FerroUI.Controls.Markdown/Themes/WinUI/WinUI.xaml" />
```

The documents are `Themes/Fluent/Fluent.xaml`, `Themes/Simple/Simple.xaml`,
`Themes/WinUI/WinUI.xaml`, `Themes/MacOS/MacOS.xaml` and `Themes/Material/Material.xaml`. Each
sets `TextWrapping` and the brushes of section 3 from the resources of its theme, so code, quotes,
rules and tables follow the theme's light, dark and other variants. In code, the classes
`MarkdownTextBlockFluentTheme`, `MarkdownTextBlockSimpleTheme`, `MarkdownTextBlockWinUITheme`,
`MarkdownTextBlockMacOSTheme` and `MarkdownTextBlockMaterialTheme` build one document each
(`application.styles().add(MarkdownTextBlockWinUITheme::new().as_style())`) and link that theme
alone (docs/xaml-themes.md, section 4.7). Without a theme document the control uses mid greys that
read on light and dark backgrounds.

## 3. Properties

Besides the properties of `RichTextBlock` (`FontSize`, `Foreground`, `TextWrapping`,
`IsTextSelectionEnabled` and the others):

| Property | Type | Purpose |
|---|---|---|
| `Markdown` | `Option<String>` | The text the control shows. |
| `LinkCommand` | `Option<Rc<dyn ICommand>>` | Runs with the address of a clicked link, after the `link_clicked` handlers. |
| `ImageBaseUri` | `Option<String>` | The `ferres://` address that relative image addresses resolve against. |
| `CodeFontFamily` | `Option<FontFamily>` | The font of code; a monospaced list when not set. |
| `CodeBackground`, `CodeForeground` | `Option<Rc<dyn IBrush>>` | Inline code and code blocks. |
| `QuoteForeground` | `Option<Rc<dyn IBrush>>` | Quotes, alerts and footnotes. |
| `HorizontalRuleBrush` | `Option<Rc<dyn IBrush>>` | Thematic breaks. |
| `TableBorderBrush`, `TableHeaderBackground` | `Option<Rc<dyn IBrush>>` | Tables. |

A change of a brush, the code font or the font size restyles the document without parsing the
text again; a change of `Markdown` or `ImageBaseUri` builds it again.

Methods:

- `link_clicked(handler) -> Subscription`: a link was clicked. A handler that sets `Handled`
  keeps `LinkCommand` and the opening of the address from happening.
- `set_image_resolver(Option<MarkdownImageResolver>)`: what loads images (section 5).
- `set_code_highlighter(Option<MarkdownCodeHighlighter>)`: what colours fenced code blocks
  (section 6).

## 4. Links

A link opens its address only for `http`, `https` and `mailto`. Any other scheme (`file:`,
`javascript:`, an application's own scheme) stays plain text, because the Markdown may come from
anyone. A relative address (`docs/page.md`, `#part`) is a link that reaches the `link_clicked`
handlers and `LinkCommand`, and is not launched: an application uses it to navigate.

The order on a click is: the `link_clicked` handlers; then, unless one handled it, `LinkCommand`
with the address as its parameter when it can execute (which handles the click); then, unless the
click is handled, the hyperlink opens a web or mail address through the launcher of the top level.

## 5. Images

The control never loads an address by itself. An image is shown when:

- the application set a resolver (`MarkdownImageResolver`, `Rc<dyn Fn(&str) -> Option<Rc<dyn IImage>>>`),
  which gets the address and gives the image or `None`; or
- without a resolver, the address is an asset of the application: an absolute `ferres://`
  address, or a relative address with a `ferres://` `ImageBaseUri`. The asset is decoded as a
  bitmap through the platform's render interface.

Otherwise the image is its alternative text. A file or web address is never read without a
resolver.

## 6. Code highlighting

A fenced code block (```` ```rust ````) passes its language and its code to the code highlighter
(`MarkdownCodeHighlighter`, `Rc<dyn Fn(&str, &str) -> Vec<MarkdownCodeToken>>`). A token is a
byte range of the code with an optional colour and bold or italic; tokens that overlap or do not
fall on character boundaries are left out, and at most 20,000 tokens of a block are used. Without
a highlighter, or for a language the highlighter does not know, the block is plain.

With the feature `textmate`, `TextMateCodeHighlighter` highlights with the TextMate grammars and
themes of `ferroui-textmate`:

```rust
let catalog = ferroui_textmate::BundledCatalog::new()?;
let theme = catalog.theme(ferroui_textmate::ThemeName::DarkPlus)?;
let highlighter = TextMateCodeHighlighter::from_catalog(&catalog, theme)?;
markdown.set_code_highlighter(Some(highlighter.into_highlighter()));
```

The language of a fence is looked up by the identifier, an alias or a file extension of a
language of the catalog; `add_language` maps other names. Without the feature the crate links no
grammar engine.

## 7. Declarative Rust

`ferroui-view` has the builder of the control behind its feature `markdown`:

```rust
use ferroui_view::prelude::*;

let text = signal(Some("# Notes".to_string()));
markdown_text_block().markdown(move || text.get())
```

Every property of section 3 has its setter (`link_command`, `code_background`, ...).

## 8. Automation

The automation peer of the control (`MarkdownTextBlockAutomationPeer`) is the peer of a rich text
block, with its text pattern, links and embedded controls, and adds one child for each heading
(`MarkdownHeadingAutomationPeer`): text with the heading level of the heading, its text as its
name and the lines of the heading as its bounds, so that a screen reader moves from heading to
heading. Each heading paragraph also carries `AutomationProperties.HeadingLevel`. An image is
named by its alternative text.

## 9. Untrusted text

Nothing in the builder recurses over the input:

- spans nest to 16 levels; a deeper one adds its text to the span around it;
- indentation stops at 12 levels of lists and quotes;
- a table shows at most 64 columns and 2,000 rows, with a line saying how many rows were left
  out;
- at most 1,000 footnotes are numbered; the definitions past them are left out;
- HTML is text, links and images follow sections 4 and 5.

## 10. Limits

- A wrapped list item does not hang under its text: the rich text paragraph has no negative
  first-line indent.
- A footnote reference is not a link to its note.
- Heading anchors (`#heading-text` links to a heading of the same document) reach the application
  as relative links; the control does not scroll to them.
- Images are bitmaps; an SVG image needs a resolver that gives an `IImage` for it.
- The extensions that are not GitHub's (math, definition lists, superscript and subscript, wiki
  links, metadata blocks, smart punctuation) are not turned on.

## 11. Tests

- `src/FerroUI.Controls.Markdown/tests.rs`: the document of each element, the autolink rules,
  footnotes, alerts, HTML as text, the code highlighter, link handlers and `LinkCommand`, the
  heading peers, the brushes, every theme document, the limits with hostile input.
- `tests/FerroUI.Controls.Markdown.DefaultNamespace.Tests`: the control from the default XML
  namespace, compiled and with the run-time loader.
- `src/FerroUI.View/tests/markdown_tests.rs` (feature `markdown`): the builder following a signal.
- The ControlCatalog page MarkdownTextBlock (Text section): live editing next to the document.
