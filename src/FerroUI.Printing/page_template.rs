//! `PrintPageTemplate`: the header and the footer around the body of each page, with the page
//! number and the page count.

use ferroui_base::layout::HorizontalAlignment;
use ferroui_base::{Ref, Thickness};
use ferroui_controls::{Control, Dock, DockPanel, TextBlock};
use std::rc::Rc;

/// What a header or a footer is made for: the page and the document.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PrintPageInfo {
    /// The number of the page, 1-based.
    pub page_number: usize,
    /// The number of pages of the document, once pagination is done; `None` while the document
    /// is still being paginated.
    pub page_count: Option<usize>,
}

/// Makes the header or the footer of a page.
pub type PageDecorationFactory = Rc<dyn Fn(&PrintPageInfo) -> Ref<Control>>;

/// The header and the footer of the pages of a paginated document: the body of each page is
/// what is left of the printable area between them.
///
/// The decorations are made again with the final page count once the document is paginated, so
/// "Page 3 of 12" is right on every page; their height should not depend on the page count, or
/// the body of the pages changes size after pagination.
#[derive(Clone, Default)]
pub struct PrintPageTemplate {
    /// Makes the header of a page, above the body.
    pub header: Option<PageDecorationFactory>,
    /// Makes the footer of a page, below the body.
    pub footer: Option<PageDecorationFactory>,
    /// The space between the header and the body, and between the body and the footer, in DIPs.
    pub spacing: f64,
}

impl PrintPageTemplate {
    /// A template without decorations.
    pub fn new() -> Self {
        Self::default()
    }

    /// The template with a header.
    pub fn with_header(mut self, header: impl Fn(&PrintPageInfo) -> Ref<Control> + 'static) -> Self {
        self.header = Some(Rc::new(header));
        self
    }

    /// The template with a footer.
    pub fn with_footer(mut self, footer: impl Fn(&PrintPageInfo) -> Ref<Control> + 'static) -> Self {
        self.footer = Some(Rc::new(footer));
        self
    }

    /// The template with the space between the decorations and the body.
    pub fn with_spacing(mut self, spacing: f64) -> Self {
        self.spacing = spacing;
        self
    }

    /// A template whose footer is the page number, centered: "Page 3 of 12" once the page
    /// count is known, "Page 3" before.
    pub fn page_numbers() -> Self {
        Self::new().with_spacing(8.0).with_footer(|info| {
            let text = TextBlock::new();
            text.set_text(Some(&Self::page_number_text(info)));
            text.set_horizontal_alignment(HorizontalAlignment::Center);
            text.upcast()
        })
    }

    /// The text of a page number.
    pub fn page_number_text(info: &PrintPageInfo) -> String {
        match info.page_count {
            Some(count) => format!("Page {} of {}", info.page_number, count),
            None => format!("Page {}", info.page_number),
        }
    }

    /// Whether the template has a decoration.
    pub fn has_decorations(&self) -> bool {
        self.header.is_some() || self.footer.is_some()
    }

    /// The page: the decorations of `info` around `body`, or `body` alone without decorations.
    pub fn compose(&self, body: Ref<Control>, info: &PrintPageInfo) -> Ref<Control> {
        if !self.has_decorations() {
            return body;
        }
        let panel = DockPanel::new();
        panel.set_last_child_fill(true);
        let page = PageDecorations::new(panel.clone());
        page.set(self, info, false);
        panel.children().add(body);
        panel.upcast()
    }

    /// Makes the decorations of a page composed by [`compose`](Self::compose) again for `info`:
    /// the final page count. Does nothing for a page without decorations.
    pub fn refresh(&self, page: &Ref<Control>, info: &PrintPageInfo) {
        if !self.has_decorations() {
            return;
        }
        if let Some(panel) = page.cast::<DockPanel>() {
            let has_body = panel.children().count() > 0;
            PageDecorations::new(panel).set(self, info, has_body);
        }
    }
}

/// The decorations of a composed page: the first children of its dock panel, before the body,
/// which is the last child.
struct PageDecorations {
    panel: Ref<DockPanel>,
}

impl PageDecorations {
    fn new(panel: Ref<DockPanel>) -> Self {
        Self { panel }
    }

    /// Replaces the decorations, keeping the body (the last child, when `has_body`) where it is:
    /// the body is not taken out of the panel, which would break the links of a flowing text.
    fn set(&self, template: &PrintPageTemplate, info: &PrintPageInfo, has_body: bool) {
        let children = self.panel.children();
        let decorations = if has_body { children.count().saturating_sub(1) } else { children.count() };
        for _ in 0..decorations {
            children.remove_at(0);
        }
        let mut index = 0;
        if let Some(header) = &template.header {
            let header = header(info);
            DockPanel::set_dock(&header, Dock::Top);
            header.set_margin(Thickness::new(0.0, 0.0, 0.0, template.spacing));
            children.insert(index, header);
            index += 1;
        }
        if let Some(footer) = &template.footer {
            let footer = footer(info);
            DockPanel::set_dock(&footer, Dock::Bottom);
            footer.set_margin(Thickness::new(0.0, template.spacing, 0.0, 0.0));
            children.insert(index, footer);
        }
    }
}
