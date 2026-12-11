//! Not from upstream: the page of the Markdown control of `ferroui-controls-markdown`, the class of
//! `Pages/MarkdownTextBlockPage.xaml`.

use crate::markup::{content_page_class, xaml_class};
use ferroui_base::{ferro_class_info, instantiate, Ref};
use ferroui_controls::{ContentPage, TextBlock, TextBox};
use ferroui_controls_markdown::MarkdownTextBlock;

/// The document the page starts with: one of each element the control shows.
const SAMPLE: &str = r#"# Markdown

Text with *emphasis*, **strong emphasis**, ~~strikethrough~~ and `inline code`.
A web address becomes a link: https://github.com, and so does [a relative one](docs/readme.md).

## Lists

1. First
2. Second
   - Nested
   - [x] A finished task
   - [ ] An open task

## Code

```rust
fn main() {
    println!("Hello, world!");
}
```

## Quotes and alerts

> A quote can hold *formatted* text.

> [!TIP]
> Alerts are quotes with a title.

## Tables

| Element | Shown as | Notes |
|:--------|:--------:|------:|
| Heading | Paragraph | Automation heading level |
| Table | Grid | Up to 64 columns |
| Image | Image | From the application's assets |

---

A sentence with a footnote.[^note]

[^note]: Footnotes are numbered and listed at the end.
"#;

#[repr(C)]
pub struct MarkdownTextBlockPage {
    base: ContentPage,
}

content_page_class!(MarkdownTextBlockPage);
ferro_class_info!(MarkdownTextBlockPage { new: MarkdownTextBlockPage::new });
xaml_class!(MarkdownTextBlockPage, "/Pages/MarkdownTextBlockPage.xaml");

impl MarkdownTextBlockPage {
    pub fn construct() -> Self {
        Self { base: ContentPage::construct() }
    }

    pub fn new() -> Ref<Self> {
        let this = instantiate(Self::construct());
        this.initialize_component();
        if let Some(source) = this.find_control::<TextBox>("MarkdownSource") {
            source.set_text(Some(SAMPLE));
        }
        let view = this.find_control::<MarkdownTextBlock>("MarkdownView").expect("MarkdownTextBlockPage MarkdownView");
        let status = this.find_control::<TextBlock>("LinkStatus").expect("MarkdownTextBlockPage LinkStatus");
        view.link_clicked(move |args| {
            let address = args.navigate_uri.clone().unwrap_or_default();
            let relative = !address.contains(':');
            if relative {
                // A relative address names a page of the application: show it instead of opening it.
                args.set_handled(true);
            }
            let verb = if relative { "Relative link" } else { "Opening" };
            status.set_text(Some(&format!("{verb}: {address}")));
        })
        .detach();
        this
    }
}
