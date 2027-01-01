//! The control: a `RichTextBlock` whose document is built from its Markdown.

use crate::automation::MarkdownTextBlockAutomationPeer;
use crate::builder::{self, heading_scale, BuildOptions, Sizing, Styled};
use crate::highlighting::MarkdownCodeHighlighter;
use ferroui_base::input::ICommand;
use ferroui_base::interactivity::InteractiveImpl;
use ferroui_base::layout::{LayoutableImpl, LayoutableImplExt};
use ferroui_base::media::immutable::ImmutableSolidColorBrush;
use ferroui_base::media::imaging::Bitmap;
use ferroui_base::media::{Color, FontFamily, IBrush, IImage};
use ferroui_base::platform::{AssetLoader, ASSET_SCHEME};
use ferroui_base::reactive::{Disposable, IDisposable, Subscription};
use ferroui_base::utilities::{HandlerList, UriRef};
use ferroui_base::{
    ferro_class, ferro_impl_classes, ferro_properties, instantiate, BoxedValue, FerroObjectImpl, FerroObjectImplExt,
    FerroProperty, FerroPropertyChangedEventArgs, Ref, Size, StyledElementImpl, StyledProperty, VisualImpl, WeakRef,
};
use ferroui_controls::automation::peers::AutomationPeer;
use ferroui_controls::documents::HyperlinkClickEventArgs;
use ferroui_controls::{ControlImpl, RichTextBlock, RichTextBlockImpl};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// Gives the image of an address in the Markdown, or `None` to show its alternative text. The
/// control never loads an address by itself: the text it shows may come from anyone.
pub type MarkdownImageResolver = Rc<dyn Fn(&str) -> Option<Rc<dyn IImage>>>;

/// The monospaced families of code when `CodeFontFamily` is not set.
const CODE_FONT: &str = "Cascadia Code, Consolas, Menlo, monospace";
/// The colours when the theme sets none: readable on the light and the dark themes.
const SUBTLE: Color = Color::from_argb(0xFF, 0x80, 0x80, 0x80);
const CODE_BACKGROUND: Color = Color::from_argb(0x28, 0x80, 0x80, 0x80);
const TABLE_BORDER: Color = Color::from_argb(0x60, 0x80, 0x80, 0x80);
const TABLE_HEADER_BACKGROUND: Color = Color::from_argb(0x18, 0x80, 0x80, 0x80);

fn brush(color: Color) -> Rc<dyn IBrush> {
    Rc::new(ImmutableSolidColorBrush::new(color))
}

/// Shows Markdown as rich text: CommonMark with the extensions of GitHub Flavored Markdown
/// (tables, task lists, strikethrough, footnotes, autolinks and alerts).
///
/// The text is laid out, selected and copied as the text of a `RichTextBlock` is. Headings have
/// their automation heading level, a link raises [`link_clicked`](Self::link_clicked) and runs
/// `LinkCommand` before its address opens, an image is shown through the image resolver or from
/// the assets of the application (`ImageBaseUri`), and a fenced code block is coloured by the code
/// highlighter. The theme documents of the crate set the colours of code, quotes, rules and tables.
#[repr(C)]
pub struct MarkdownTextBlock {
    base: RichTextBlock,
    styled: RefCell<Styled>,
    image_resolver: RefCell<Option<MarkdownImageResolver>>,
    code_highlighter: RefCell<Option<MarkdownCodeHighlighter>>,
    link_handlers: Rc<HandlerList<dyn Fn(&HyperlinkClickEventArgs)>>,
    /// Counts the builds of the document, for the automation peer.
    generation: Cell<u64>,
}

ferro_class!(MarkdownTextBlock: RichTextBlock);
ferroui_base::ferro_class_info!(MarkdownTextBlock {
    new: MarkdownTextBlock::new,
});
ferro_impl_classes!(MarkdownTextBlock: InteractiveImpl, VisualImpl, StyledElementImpl);

#[ferroui_base::ferro_override]
impl FerroObjectImpl for MarkdownTextBlock {
    fn on_property_changed(this: &Self, change: &FerroPropertyChangedEventArgs<'_>) {
        Self::parent_on_property_changed(this, change);
        let property = change.property();
        if property == Self::markdown_property().as_property() || property == Self::image_base_uri_property().as_property() {
            this.rebuild();
        } else if property == Self::code_font_family_property().as_property()
            || property == Self::code_background_property().as_property()
            || property == Self::code_foreground_property().as_property()
            || property == Self::quote_foreground_property().as_property()
            || property == Self::horizontal_rule_brush_property().as_property()
            || property == Self::table_border_brush_property().as_property()
            || property == Self::table_header_background_property().as_property()
            || property.name() == "FontSize"
        {
            this.restyle();
        }
    }
}

#[ferroui_base::ferro_override]
impl ControlImpl for MarkdownTextBlock {
    fn on_create_automation_peer(this: &Self) -> Ref<AutomationPeer> {
        MarkdownTextBlockAutomationPeer::new(this).upcast()
    }
}
#[ferroui_base::ferro_override]
impl RichTextBlockImpl for MarkdownTextBlock {}
#[ferroui_base::ferro_override]
impl ferroui_base::input::InputElementImpl for MarkdownTextBlock {}

#[ferroui_base::ferro_override]
impl LayoutableImpl for MarkdownTextBlock {
    fn measure_override(this: &Self, available_size: Size) -> Size {
        let width = available_size.width;
        if width.is_finite() {
            let padding = this.padding();
            let width = (width - padding.left - padding.right).max(0.0);
            for (control, sizing) in this.styled.borrow().sized.iter() {
                match sizing {
                    Sizing::Width => control.set_width(width),
                    Sizing::MaxWidth => control.set_max_width(width),
                }
            }
        }
        Self::parent_measure_override(this, available_size)
    }
}

ferro_properties! {
    impl MarkdownTextBlock {
        /// Defines the `Markdown` property: the text the control shows.
        pub fn markdown_property() -> StyledProperty<Option<String>> {
            FerroProperty::register::<MarkdownTextBlock, _>("Markdown", None)
        }
        /// Defines the `LinkCommand` property: runs with the address of a clicked link as its
        /// parameter, after the `link_clicked` handlers, unless one of them handled the click.
        pub fn link_command_property() -> StyledProperty<Option<Rc<dyn ICommand>>> {
            FerroProperty::register::<MarkdownTextBlock, _>("LinkCommand", None)
        }
        /// Defines the `ImageBaseUri` property: the `ferres://` address that relative image
        /// addresses are resolved against when no image resolver is set.
        pub fn image_base_uri_property() -> StyledProperty<Option<String>> {
            FerroProperty::register::<MarkdownTextBlock, _>("ImageBaseUri", None)
        }
        /// Defines the `CodeFontFamily` property: the font of inline code and code blocks.
        pub fn code_font_family_property() -> StyledProperty<Option<FontFamily>> {
            FerroProperty::register::<MarkdownTextBlock, _>("CodeFontFamily", None)
        }
        /// Defines the `CodeBackground` property.
        pub fn code_background_property() -> StyledProperty<Option<Rc<dyn IBrush>>> {
            FerroProperty::register::<MarkdownTextBlock, _>("CodeBackground", None)
        }
        /// Defines the `CodeForeground` property; the text of code keeps the foreground of the
        /// control when it is not set.
        pub fn code_foreground_property() -> StyledProperty<Option<Rc<dyn IBrush>>> {
            FerroProperty::register::<MarkdownTextBlock, _>("CodeForeground", None)
        }
        /// Defines the `QuoteForeground` property: quotes, alerts and footnotes.
        pub fn quote_foreground_property() -> StyledProperty<Option<Rc<dyn IBrush>>> {
            FerroProperty::register::<MarkdownTextBlock, _>("QuoteForeground", None)
        }
        /// Defines the `HorizontalRuleBrush` property: thematic breaks.
        pub fn horizontal_rule_brush_property() -> StyledProperty<Option<Rc<dyn IBrush>>> {
            FerroProperty::register::<MarkdownTextBlock, _>("HorizontalRuleBrush", None)
        }
        /// Defines the `TableBorderBrush` property: the lines of tables.
        pub fn table_border_brush_property() -> StyledProperty<Option<Rc<dyn IBrush>>> {
            FerroProperty::register::<MarkdownTextBlock, _>("TableBorderBrush", None)
        }
        /// Defines the `TableHeaderBackground` property: the head row of tables.
        pub fn table_header_background_property() -> StyledProperty<Option<Rc<dyn IBrush>>> {
            FerroProperty::register::<MarkdownTextBlock, _>("TableHeaderBackground", None)
        }
    }
}

impl MarkdownTextBlock {
    /// Creates the class data; see [`ferroui_base::FerroObject::construct`].
    #[ferroui_base::constructor]
    pub fn construct() -> Self {
        Self {
            base: RichTextBlock::construct(),
            styled: RefCell::new(Styled::default()),
            image_resolver: RefCell::new(None),
            code_highlighter: RefCell::new(None),
            link_handlers: Rc::new(HandlerList::new()),
            generation: Cell::new(0),
        }
    }

    /// Creates an empty control.
    pub fn new() -> Ref<Self> {
        instantiate!(Self::construct())
    }

    /// The Markdown the control shows.
    pub fn markdown(&self) -> Option<String> {
        self.get_value(Self::markdown_property())
    }

    pub fn set_markdown(&self, value: Option<&str>) {
        self.set_value(Self::markdown_property(), value.map(str::to_owned));
    }

    pub fn link_command(&self) -> Option<Rc<dyn ICommand>> {
        self.get_value(Self::link_command_property())
    }

    pub fn set_link_command(&self, value: Option<Rc<dyn ICommand>>) {
        self.set_value(Self::link_command_property(), value);
    }

    pub fn image_base_uri(&self) -> Option<String> {
        self.get_value(Self::image_base_uri_property())
    }

    pub fn set_image_base_uri(&self, value: Option<&str>) {
        self.set_value(Self::image_base_uri_property(), value.map(str::to_owned));
    }

    pub fn code_font_family(&self) -> Option<FontFamily> {
        self.get_value(Self::code_font_family_property())
    }

    pub fn set_code_font_family(&self, value: Option<FontFamily>) {
        self.set_value(Self::code_font_family_property(), value);
    }

    pub fn code_background(&self) -> Option<Rc<dyn IBrush>> {
        self.get_value(Self::code_background_property())
    }

    pub fn set_code_background(&self, value: Option<Rc<dyn IBrush>>) {
        self.set_value(Self::code_background_property(), value);
    }

    pub fn code_foreground(&self) -> Option<Rc<dyn IBrush>> {
        self.get_value(Self::code_foreground_property())
    }

    pub fn set_code_foreground(&self, value: Option<Rc<dyn IBrush>>) {
        self.set_value(Self::code_foreground_property(), value);
    }

    pub fn quote_foreground(&self) -> Option<Rc<dyn IBrush>> {
        self.get_value(Self::quote_foreground_property())
    }

    pub fn set_quote_foreground(&self, value: Option<Rc<dyn IBrush>>) {
        self.set_value(Self::quote_foreground_property(), value);
    }

    pub fn horizontal_rule_brush(&self) -> Option<Rc<dyn IBrush>> {
        self.get_value(Self::horizontal_rule_brush_property())
    }

    pub fn set_horizontal_rule_brush(&self, value: Option<Rc<dyn IBrush>>) {
        self.set_value(Self::horizontal_rule_brush_property(), value);
    }

    pub fn table_border_brush(&self) -> Option<Rc<dyn IBrush>> {
        self.get_value(Self::table_border_brush_property())
    }

    pub fn set_table_border_brush(&self, value: Option<Rc<dyn IBrush>>) {
        self.set_value(Self::table_border_brush_property(), value);
    }

    pub fn table_header_background(&self) -> Option<Rc<dyn IBrush>> {
        self.get_value(Self::table_header_background_property())
    }

    pub fn set_table_header_background(&self, value: Option<Rc<dyn IBrush>>) {
        self.set_value(Self::table_header_background_property(), value);
    }

    /// Sets what loads the images of the Markdown, and builds the document again. Without a
    /// resolver an image is loaded only from the assets of the application (`ImageBaseUri`), or
    /// is its alternative text.
    pub fn set_image_resolver(&self, resolver: Option<MarkdownImageResolver>) {
        *self.image_resolver.borrow_mut() = resolver;
        self.rebuild();
    }

    /// Sets what colours the fenced code blocks, and builds the document again.
    pub fn set_code_highlighter(&self, highlighter: Option<MarkdownCodeHighlighter>) {
        *self.code_highlighter.borrow_mut() = highlighter;
        self.rebuild();
    }

    /// Occurs when a link is clicked, before `LinkCommand` runs and the address is opened. A
    /// handler that sets `Handled` keeps both from happening.
    pub fn link_clicked(&self, handler: impl Fn(&HyperlinkClickEventArgs) + 'static) -> Subscription {
        let handlers = self.link_handlers.clone();
        let token = handlers.add(Rc::new(handler));
        let disposable: Rc<dyn IDisposable> = Disposable::create(move || {
            handlers.remove(token);
        });
        Subscription::new(disposable)
    }

    /// The headings of the document and their levels, in order.
    pub(crate) fn headings(&self) -> Vec<(Ref<ferroui_controls::documents::Paragraph>, u8)> {
        self.styled.borrow().headings.clone()
    }

    /// Counts the builds of the document.
    pub(crate) fn generation(&self) -> u64 {
        self.generation.get()
    }

    /// The image resolver of an application that set none: the assets of the application (`ferres:`),
    /// plus `data:` URIs and web/custom schemes handled by an explicitly registered
    /// [`ferroui_base::platform::IWebResourceLoader`] (loaded asynchronously via
    /// [`ferroui_base::media::imaging::AsyncBitmapImage`]).
    fn asset_image_resolver(&self) -> Option<MarkdownImageResolver> {
        let base = self.image_base_uri().and_then(|base| UriRef::parse_absolute(&base).ok());
        Some(Rc::new(move |address: &str| {
            let address = address.trim();
            let uri = UriRef::parse(address).ok()?;
            let resolved_scheme = match &uri {
                UriRef::Absolute(url) => Some(url.scheme().to_ascii_lowercase()),
                UriRef::Relative(_) => base.as_ref().map(|b| b.scheme().to_ascii_lowercase()),
            };
            if resolved_scheme.as_deref() == Some(ASSET_SCHEME) {
                let mut stream = AssetLoader::open(&uri, base.as_ref()).ok()?;
                let bitmap = Bitmap::from_stream(&mut stream).ok()?;
                return Some(Rc::new(bitmap) as Rc<dyn IImage>);
            }
            if resolved_scheme.as_deref() == Some("file") {
                return None;
            }
            let req = ferroui_base::platform::WebResourceRequest::new(uri)
                .with_base_uri(base.clone())
                .with_destination(ferroui_base::platform::ResourceDestination::Image);
            let is_data = resolved_scheme.as_deref() == Some("data");
            let async_ok = is_data
                || ferroui_base::platform::WebResourceLoader::try_current()
                    .is_some_and(|loader| loader.can_load(&req));
            if async_ok {
                let img = ferroui_base::media::imaging::AsyncBitmapImage::from_request(
                    req,
                    ferroui_base::media::imaging::AsyncImageOptions::default(),
                );
                return Some(img as Rc<dyn IImage>);
            }
            None
        }))
    }

    /// A link was clicked: the handlers, then the command.
    fn on_link_clicked(&self, args: &HyperlinkClickEventArgs) {
        for (_, handler) in self.link_handlers.snapshot().iter() {
            handler(args);
        }
        if args.handled() {
            return;
        }
        if let (Some(command), Some(address)) = (self.link_command(), args.navigate_uri.clone()) {
            let parameter: BoxedValue = Rc::new(address);
            if command.can_execute(Some(&parameter)) {
                command.execute(Some(&parameter));
                args.set_handled(true);
            }
        }
    }

    fn rebuild(&self) {
        let blocks = self.blocks();
        blocks.clear();
        let markdown = self.markdown();
        let image_resolver = self.image_resolver.borrow().clone().or_else(|| self.asset_image_resolver());
        let weak: WeakRef<Self> = self.to_ref().downgrade();
        let options = BuildOptions {
            image_resolver,
            code_highlighter: self.code_highlighter.borrow().clone(),
            on_link: Rc::new(move |args: &HyperlinkClickEventArgs| {
                if let Some(this) = weak.upgrade() {
                    this.on_link_clicked(args);
                }
            }),
        };
        let built = builder::build(markdown.as_deref().unwrap_or_default(), &options);
        for block in built.blocks {
            blocks.add(block);
        }
        *self.styled.borrow_mut() = built.styled;
        self.generation.set(self.generation.get().wrapping_add(1));
        self.restyle();
        self.invalidate_measure();
    }

    /// Gives the elements of the document the look the properties of the control set.
    fn restyle(&self) {
        let styled = self.styled.borrow();
        let code_font = self.code_font_family().or_else(|| FontFamily::parse(CODE_FONT).ok());
        let code_background = self.code_background().unwrap_or_else(|| brush(CODE_BACKGROUND));
        let code_foreground = self.code_foreground();
        for (element, takes_foreground) in &styled.code {
            if let Some(family) = &code_font {
                element.set_font_family(family.clone());
            }
            element.set_background(Some(code_background.clone()));
            if *takes_foreground {
                element.set_foreground(code_foreground.clone());
            }
        }
        let quote = self.quote_foreground().unwrap_or_else(|| brush(SUBTLE));
        for paragraph in &styled.quotes {
            paragraph.set_foreground(Some(quote.clone()));
        }
        let rule = self.horizontal_rule_brush().unwrap_or_else(|| brush(SUBTLE));
        for border in &styled.rules {
            border.set_background(Some(rule.clone()));
        }
        let table_border = self.table_border_brush().unwrap_or_else(|| brush(TABLE_BORDER));
        let header = self.table_header_background().unwrap_or_else(|| brush(TABLE_HEADER_BACKGROUND));
        for (cell, is_head) in &styled.table_cells {
            cell.set_border_brush(Some(table_border.clone()));
            if *is_head {
                cell.set_background(Some(header.clone()));
            }
        }
        let size = self.font_size();
        for (paragraph, level) in &styled.headings {
            paragraph.set_font_size(size * heading_scale(*level));
        }
    }
}
