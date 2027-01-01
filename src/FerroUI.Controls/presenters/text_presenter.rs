use crate::documents::{TextElement, Typography};
use crate::primitives::{TextSelectionHandleCanvas, TextSelectorLayer};
use crate::{Border, Control, ControlImpl, TextBlock, TextBox, TextBoxTextInputMethodClient};
use ferroui_base::diagnostics::DesignTextEnvironment;
use ferroui_base::input::{InputElementImpl, InputElementImplExt, PointerPressedEventArgs, PointerType, TappedEventArgs};
use ferroui_base::interactivity::InteractiveImpl;
use ferroui_base::layout::{LayoutableImpl, LayoutableImplExt, VerticalAlignment};
use ferroui_base::media::immutable::{ImmutablePen, ImmutableSolidColorBrush};
use ferroui_base::media::text_formatting::{
    FormattedTextSource, GenericTextParagraphProperties, GenericTextRunProperties, LogicalDirection,
    TextLayout, TextParagraphStyles, TextRunCache, TextRunProperties,
};
use ferroui_base::media::{
    BaselineAlignment, BrushExtensions, Brushes, CharacterHit, Color, DrawingContext, FlowDirection, FontFamily,
    FontFeatureCollection, FontStretch, FontStyle, FontVariationSettings, FontWeight, IBrush, IImmutableBrush, IPen,
    TextAlignment, TextWrapping, Typeface,
};
use ferroui_base::media::{Geometry, StreamGeometry};
use ferroui_base::platform::{IGeometryContext, SpellingError};
use ferroui_base::reactive::{Disposable, Subscription};
use ferroui_base::threading::{Dispatcher, DispatcherPriority, DispatcherTimer};
use ferroui_base::utilities::{HandlerList, MathUtilities, ReadOnlyMemory, ValueSpan};
use ferroui_base::{
    ferro_class, ferro_property, instantiate, AttachedProperty, FerroObjectImpl, FerroObjectImplExt,
    FerroProperty, FerroPropertyChangedEventArgs, PixelRect, Point, Rect, Ref, Size, StyledElementImpl,
    StyledProperty, StyledPropertyMetadata, Visual, VisualImpl, VisualImplExt,
    VisualTreeAttachmentEventArgs, WeakRef,
};
use ferroui_base::cell::RefCell;
use std::cell::Cell;
use std::rc::{Rc, Weak};
use std::time::Duration;

/// Immutable range formatting for the same UTF-16 positions used by
/// [`TextLayout`], the caret, selection and input methods. Replace the collection
/// when its ranges or run properties change. A span supplies complete run
/// properties; unspanned text uses the control's defaults.
pub type TextStyleOverrides = Rc<[ValueSpan<Rc<dyn TextRunProperties>>]>;

/// The colour of the wavy underline of a misspelled word (the red of the proofing marks of
/// WinUI's text controls).
const SPELLING_ERROR_COLOR: Color = Color::from_rgb(0xE8, 0x11, 0x23);

/// The wavy line under each rectangle of misspelled text (its bottom edge, one pixel up), in a
/// period of four device-independent pixels; `None` when there is none.
pub(crate) fn spelling_error_geometry(rects: &[Rect], origin: Point) -> Option<Ref<Geometry>> {
    const AMPLITUDE: f64 = 1.0;
    const HALF_PERIOD: f64 = 2.0;
    let rects: Vec<&Rect> = rects.iter().filter(|rect| rect.width > 0.0).collect();
    if rects.is_empty() {
        return None;
    }
    let geometry = StreamGeometry::new();
    {
        let mut context = geometry.open();
        for rect in rects {
            let left = origin.x + rect.x;
            let right = left + rect.width;
            let y = origin.y + rect.bottom() - AMPLITUDE - 1.0;
            context.begin_figure(Point::new(left, y), false);
            let mut x = left;
            let mut up = true;
            while x < right {
                x = (x + HALF_PERIOD).min(right);
                context.line_to(Point::new(x, if up { y - AMPLITUDE } else { y + AMPLITUDE }), true);
                up = !up;
            }
            context.end_figure(false);
        }
    }
    Some(geometry.upcast())
}

/// The control that displays the text of a text box: the text, the
/// selection, the pre-edit text of an input method and the caret.
///
/// Every text position (`CaretIndex`, `SelectionStart`, `SelectionEnd`, the
/// positions of [`CharacterHit`]) is a UTF-16 code unit index.
#[repr(C)]
pub struct TextPresenter {
    base: Control,
    // Not upstream (docs/porting/desktop-performance.md, section 9.107): what editing reads, in a
    // box of its own beside the layout of the text. In the element it was 240 bytes, which kept
    // the presenter in a block of 1,280.
    editing: Box<TextPresenterEditing>,
    // Dropped by `invalidate_text_layout` and `invalidate_text_layout_keep_cache`
    // when a property that affects the text changes, by `measure_override`
    // against a new constraint, and by `arrange_override` when the final
    // width differs from the measured one.
    text_layout: RefCell<Option<Rc<TextLayout>>>,
    text_run_cache: RefCell<Option<Rc<TextRunCache>>>,
    constraint: Cell<Size>,
    /// The UTF-16 form of `Text` (the outer `None`: not transcoded since the
    /// text changed; the inner one: the text is null).
    utf16_text: RefCell<Option<Option<ReadOnlyMemory<u16>>>>,
}

/// What a text presenter keeps for editing: the caret, the selection handles, the input method
/// client and the subscriptions (`TextPresenter::editing`).
struct TextPresenterEditing {
    caret_timer: RefCell<Option<Rc<DispatcherTimer>>>,
    /// The subscription of `caret_timer_tick` to the tick of `caret_timer`.
    caret_timer_tick: RefCell<Option<Subscription>>,
    caret_blink: Cell<bool>,

    last_character_hit: Cell<CharacterHit>,
    caret_bounds: Cell<Rect>,
    caret_bounds_dirty: Cell<bool>,
    pending_caret_text_position: Cell<Option<i32>>,
    navigation_position: Cell<Point>,
    previous_offset: Cell<Option<Point>>,
    /// The text selector layer the handle canvas was last added to (a layer
    /// of the top level: referred to weakly).
    layer: RefCell<Option<WeakRef<TextSelectorLayer>>>,
    text_selection_handle_canvas: RefCell<Option<Ref<TextSelectionHandleCanvas>>>,
    /// Whether the caret is shown and the selection handles are not made yet (`make_due_handles`).
    handles_are_due: Cell<bool>,
    caret_bounds_changed: HandlerList<dyn Fn()>,
    current_im_client: RefCell<Option<Weak<TextBoxTextInputMethodClient>>>,
    /// The subscription to the changes of the `FontFeatures` collection.
    font_features_subscription: RefCell<Option<Subscription>>,
    /// Whether a measure was asked for since the layout was made: the next one makes a new layout,
    /// for what changed without a property of the presenter.
    layout_is_stale: Cell<bool>,
    /// While the layout is invalidated for a change of parts of the text or of their style: the
    /// paragraphs that stay as they are keep their shaped runs (`TextRunCache::retire`).
    keeps_paragraphs: Cell<bool>,
    /// The misspelled words of `Text` the presenter underlines (#1261): set by the text box
    /// that checks its spelling, `None` while it does not.
    spelling_errors: RefCell<Option<Rc<[SpellingError]>>>,
}

impl Drop for TextPresenter {
    fn drop(&mut self) {
        if let Some(subscription) = self.editing.font_features_subscription.get_mut().take() {
            subscription.dispose();
        }
    }
}

ferro_class! {
    TextPresenter: Control, virtuals TextPresenterImpl: ControlImpl {
        /// Creates the `TextLayout` used to render the text.
        fn create_text_layout(this) -> Rc<TextLayout>;
        /// Drops the text layout and the shaped runs it was built from.
        fn invalidate_text_layout(this);
    }
}
ferroui_base::ferro_class_info!(TextPresenter { new: TextPresenter::new });

ferroui_base::ferro_impl_classes!(TextPresenter: InteractiveImpl);
ferroui_base::ferro_impl_classes!(TextPresenter: ControlImpl);
ferroui_base::ferro_impl_classes!(TextPresenter: StyledElementImpl);

ferroui_base::ferro_overrides! { impl FerroObjectImpl for TextPresenter {
    // What the handler below compares with. A name added to the handler is added here.
    binding_reactions: |property| {
        (matches!(
            property.name(),
            "Text" | "CaretIndex" | "CaretBlinkInterval" | "PreeditText" | "PreeditTextCursorPosition"
                | "FontFeatures" | "FontSize" | "FontStyle" | "FontWeight" | "FontFamily" | "FontStretch"
                | "FontVariations" | "LetterSpacing" | "PasswordChar" | "RevealPassword" | "FlowDirection"
                | "TextStyleOverrides" | "TextParagraphStyles" | "ShowSelectionHighlight"
                | "DesignTextEnvironment" | "Foreground" | "SelectionForegroundBrush" | "TextAlignment"
                | "TextWrapping" | "LineHeight" | "SelectionStart" | "SelectionEnd"
        ) || Typography::is_property(property))
        .into()
    };

    fn on_property_changed(this: &Self, change: &FerroPropertyChangedEventArgs<'_>) {
        let property = change.property();

        if property == Self::text_property().as_property() {
            *this.utf16_text.borrow_mut() = None;
        }

        Self::parent_on_property_changed(this, change);

        if property == Self::caret_index_property().as_property() {
            this.move_caret_to_text_position(change.get_new_value::<i32>(), false);
        }

        if (property == Self::text_property().as_property() || property == Self::caret_index_property().as_property())
            && this.preedit_text().is_some_and(|preedit_text| !preedit_text.is_empty())
        {
            this.set_current_value(Self::preedit_text_property(), None);
        }

        if property == Self::caret_blink_interval_property().as_property() {
            this.reset_caret_timer();
        }

        if property.name() == "FontFeatures" {
            this.refresh_font_features_subscription();
        }
        // WinUI's Typography attached properties shape the text (an addition,
        // DEVIATIONS.md, Text block).
        if Typography::is_property(property) {
            this.invalidate_text_layout();
        }

        match property.name() {
            // Properties that affect shaping: invalidate the run cache + layout.
            "FontSize" | "FontStyle" | "FontWeight" | "FontFamily" | "FontStretch"
            | "FontVariations" | "LetterSpacing" | "PasswordChar" | "RevealPassword" | "FlowDirection"
            | "FontFeatures" | "TextParagraphStyles" | "DesignTextEnvironment" => {
                this.invalidate_text_layout();
            }
            // The text, or the style of parts of it: the paragraphs that stay as they are keep
            // their shaped runs.
            "Text" | "PreeditText" | "TextStyleOverrides" | "ShowSelectionHighlight" => {
                this.invalidate_text_layout_of_parts();
            }
            // Color-only brush changes: shaped runs and measure size stay identical.
            "Foreground" | "SelectionForegroundBrush" => {
                this.invalidate_text_layout_for_color(property.name() == "SelectionForegroundBrush");
            }
            // Properties that do not affect shaping: preserve the run cache.
            "TextAlignment" | "TextWrapping" | "LineHeight" => {
                this.invalidate_text_layout_keep_cache();
            }
            "SelectionStart" | "SelectionEnd" => {
                if this.selection_foreground_brush().is_some() {
                    this.invalidate_text_layout_of_parts();
                } else {
                    this.invalidate_text_layout_keep_cache();
                }
            }
            _ => {}
        }

        // After the invalidation above, so the caret is computed against a
        // layout that already contains the new preedit text; the stale layout
        // does not cover the preedit-shifted caret index.
        if property == Self::preedit_text_property().as_property() {
            let preedit_text = change.get_new_value::<Option<String>>();
            this.on_preedit_changed(preedit_text.as_deref(), this.preedit_text_cursor_position());
        }

        if property == Self::preedit_text_cursor_position_property().as_property() {
            let preedit_text = this.preedit_text();
            this.on_preedit_changed(preedit_text.as_deref(), this.preedit_text_cursor_position());
        }
    }
} }

#[ferroui_base::ferro_override]
impl VisualImpl for TextPresenter {
    /// Renders the `TextPresenter` to a drawing context.
    ///
    /// This member is sealed.
    #[optimize(speed)]
    fn render(this: &Self, context: &mut DrawingContext) {
        let selection_start = this.selection_start();
        let selection_end = this.selection_end();
        let selection_brush = this.selection_brush();

        if let Some(selection_brush) = selection_brush {
            if this.show_selection_highlight() && selection_start != selection_end {
                let start = selection_start.min(selection_end);
                let length = selection_start.max(selection_end) - start;

                let rects = this.text_layout().hit_test_text_range(start, length);

                for rect in rects {
                    context.fill_rectangle(&selection_brush, PixelRect::from_rect(rect, 1.0).to_rect(1.0), 0.0);
                }
            }
        }

        if let Some(root) = this.visual_root() {
            let offset = this.translate_point(this.bounds().position(), &root);

            if this.editing.previous_offset.get() != offset {
                this.editing.previous_offset.set(offset);
            }
        }

        this.render_internal(context);

        if selection_start != selection_end || !this.editing.caret_blink.get() {
            return;
        }

        let caret_brush: Rc<dyn IImmutableBrush> = match this.caret_brush() {
            Some(caret_brush) => BrushExtensions::to_immutable(&caret_brush),
            None => {
                let background_color = this
                    .background()
                    .and_then(|background| background.as_solid_color_brush().map(|brush| brush.color()));

                match background_color {
                    Some(background_color) => {
                        let red = !background_color.r;
                        let green = !background_color.g;
                        let blue = !background_color.b;

                        Rc::new(ImmutableSolidColorBrush::new(Color::from_rgb(red, green, blue)))
                    }
                    None => Brushes::black(),
                }
            }
        };

        let (p1, p2) = this.get_caret_points();

        let pen: Rc<dyn IPen> = Rc::new(ImmutablePen::with_brush(Some(caret_brush), 1.0));

        context.draw_line(&pen, p1, p2);
    }

    fn bypass_flow_direction_policies(_this: &Self) -> bool {
        true
    }

    fn on_attached_to_visual_tree(this: &Self, e: &VisualTreeAttachmentEventArgs) {
        Self::parent_on_attached_to_visual_tree(this, e);

        this.reset_caret_timer();
    }

    fn on_detached_from_visual_tree(this: &Self, e: &VisualTreeAttachmentEventArgs) {
        Self::parent_on_detached_from_visual_tree(this, e);

        this.remove_text_selection_canvas();

        let caret_timer = this.editing.caret_timer.borrow().clone();

        if let Some(caret_timer) = caret_timer {
            caret_timer.stop();
            this.unsubscribe_caret_timer_tick();
        }
    }
}

#[ferroui_base::ferro_override]
impl InputElementImpl for TextPresenter {
    fn on_pointer_pressed(this: &Self, e: &PointerPressedEventArgs) {
        Self::parent_on_pointer_pressed(this, e);

        if e.pointer().type_() != PointerType::Mouse {
            if let Some(handles) = this.make_due_handles() {
                handles.presenter_pressed(e);
            }
        }
    }

    fn on_tapped(this: &Self, e: &TappedEventArgs) {
        Self::parent_on_tapped(this, e);

        if e.pointer().type_() != PointerType::Mouse {
            if let Some(handles) = this.make_due_handles() {
                handles.presenter_tapped(e);
            }
        }
    }
}

#[ferroui_base::ferro_override]
impl LayoutableImpl for TextPresenter {
    fn on_measure_invalidated(this: &Self) {
        this.editing.layout_is_stale.set(true);

        Self::parent_on_measure_invalidated(this);
    }

    #[optimize(speed)]
    fn measure_override(this: &Self, available_size: Size) -> Size {
        this.set_text_layout_constraint(available_size);

        this.invalidate_arrange();

        let text_layout = this.text_layout();

        // The text width used here is matching that TextBlock uses to
        // measure the text.
        let size = Size::new(text_layout.width_including_trailing_whitespace(), text_layout.height());

        this.ensure_caret_bounds();

        size
    }

    #[optimize(speed)]
    fn arrange_override(this: &Self, mut final_size: Size) -> Size {
        let final_width = final_size.width;

        let text_width = this.text_layout().width_including_trailing_whitespace().ceil();

        if final_size.width < text_width {
            final_size = final_size.with_width(text_width);
        }

        // Check if the constraint has changed since the last measure, if so
        // recalculate the text layout according to the new size.
        // NOTE: It is important to check this against the actual final size
        // (excluding the trailing whitespace) to avoid text layout overflow.
        if !MathUtilities::are_close(this.constraint.get().width, final_width) {
            this.set_text_layout_constraint(Size::new(final_width.ceil(), f64::INFINITY));

            // The layout of the arranged width, and the caret updated
            // against exactly the same layout that will be rendered.
            let _ = this.text_layout();
            this.ensure_caret_bounds();
        }

        final_size
    }
}

#[ferroui_base::ferro_override]
impl TextPresenterImpl for TextPresenter {
    fn create_text_layout(this: &Self) -> Rc<TextLayout> {
        let caret_index = this.caret_index();
        let preedit_text = this.preedit_text().filter(|preedit_text| !preedit_text.is_empty());
        let preedit_text = preedit_text.map(|preedit_text| ReadOnlyMemory::<u16>::from_str(&preedit_text));
        let text = Self::get_combined_text(this.utf16_text(), caret_index, preedit_text.as_ref());
        // The scale of a design preview first, then the text size and bold text settings of the
        // system (#1829).
        let environment = DesignTextEnvironment::get(this);
        let font_size = this.font_size();
        let font_size = environment.as_ref().map_or(font_size, |settings| settings.scale_font(font_size));
        let (font_size, font_weight) = crate::text_scaling::apply(this, font_size, this.font_weight());
        let typeface = Typeface::with_style(this.font_family(), this.font_style(), font_weight, this.font_stretch());
        let typeface = TextElement::with_font_variations_of(typeface, this);
        let selection_start = this.selection_start();
        let selection_end = this.selection_end();
        let start = selection_start.min(selection_end);
        let length = selection_start.max(selection_end) - start;

        let defaults: Rc<dyn TextRunProperties> = Rc::new(GenericTextRunProperties::with_all(
            typeface,
            font_size,
            None, this.foreground(), None, BaselineAlignment::Baseline,
            environment.as_ref().and_then(DesignTextEnvironment::locale).cloned(),
            Typography::effective_font_features(this),
        ));
        let styles = this.text_style_overrides();
        let removed = this.editing.current_im_client.borrow().as_ref().and_then(Weak::upgrade)
            .and_then(|client| client.preedit_removed_style_range(styles.as_ref()));
        let committed_length = this.utf16_text().as_ref().map_or(0, |text| text.len() as i32);
        let selected_foreground = (this.show_selection_highlight() && length > 0)
            .then(|| this.selection_foreground_brush()).flatten()
            .map(|brush| (start, length, brush));
        let text_style_overrides = super::text_presenter_styles::compose(
            defaults.clone(), styles, committed_length, removed, caret_index,
            preedit_text.as_ref().map_or(0, |text| text.len() as i32), selected_foreground,
        );
        let paragraph_styles = this.text_paragraph_styles();
        let (paragraph_source, paragraph_removed) = this.editing.current_im_client.borrow().as_ref().and_then(Weak::upgrade)
            .and_then(|client| client.preedit_paragraph_source(paragraph_styles.as_ref()))
            .map(|(source, removed)| (Some(source), removed))
            .unwrap_or_else(|| (this.utf16_text(), caret_index.max(0) as usize..caret_index.max(0) as usize));
        let paragraph_styles = super::text_presenter_paragraphs::compose(paragraph_styles,
            paragraph_source.as_ref().map_or(&[], |text| text.span()),
            text.as_ref().map_or(&[], |text| text.span()), paragraph_removed, caret_index.max(0) as usize,
            preedit_text.as_ref().map_or(0, |text| text.len()));

        let password_char = this.password_char();

        if password_char != '\0' && !this.reveal_password() {
            let length = text.as_ref().map_or(0, ReadOnlyMemory::len);
            let mut units = [0u16; 2];
            let units = password_char.encode_utf16(&mut units);
            let mut password = Vec::with_capacity(length * units.len());

            for _ in 0..length {
                password.extend_from_slice(units);
            }

            this.create_text_layout_internal(
                this.constraint.get(),
                Some(ReadOnlyMemory::from_vec(password)),
                defaults,
                text_style_overrides,
                None,
            )
        } else {
            this.create_text_layout_internal(this.constraint.get(), text, defaults, text_style_overrides, paragraph_styles)
        }
    }

    fn invalidate_text_layout(this: &Self) {
        let text_run_cache = this.text_run_cache.borrow().clone();

        if let Some(text_run_cache) = text_run_cache {
            if this.editing.keeps_paragraphs.get() {
                text_run_cache.retire();
            } else {
                text_run_cache.invalidate();
            }
        }

        this.dispose_text_layout();

        this.invalidate_visual();
        this.invalidate_measure();
    }
}

ferroui_base::ferro_properties! { impl TextPresenter {
    ferro_property!(
        /// Defines the `TextParagraphStyles` property.
        pub fn text_paragraph_styles_property() -> StyledProperty<Option<TextParagraphStyles>> {
            TextBox::text_paragraph_styles_property().add_owner::<TextPresenter>()
        }
    );
    ferro_property!(
        /// Defines the `TextStyleOverrides` property.
        pub fn text_style_overrides_property() -> StyledProperty<Option<TextStyleOverrides>> {
            TextBox::text_style_overrides_property().add_owner::<TextPresenter>()
        }
    );

    ferro_property!(
        /// Defines the `ShowSelectionHighlight` property.
        pub fn show_selection_highlight_property() -> StyledProperty<bool> {
            FerroProperty::register::<TextPresenter, _>("ShowSelectionHighlight", true)
        }
    );

    ferro_property!(
        /// Defines the `CaretIndex` property.
        pub fn caret_index_property() -> StyledProperty<i32> {
            TextBox::caret_index_property()
                .add_owner_with::<TextPresenter>(StyledPropertyMetadata::new(None).with_coerce(TextBox::coerce_caret_index))
        }
    );

    ferro_property!(
        /// Defines the `RevealPassword` property.
        pub fn reveal_password_property() -> StyledProperty<bool> {
            FerroProperty::register::<TextPresenter, _>("RevealPassword", false)
        }
    );

    ferro_property!(
        /// Defines the `PasswordChar` property.
        pub fn password_char_property() -> StyledProperty<char> {
            FerroProperty::register::<TextPresenter, _>("PasswordChar", '\0')
        }
    );

    ferro_property!(
        /// Defines the `SelectionBrush` property.
        pub fn selection_brush_property() -> StyledProperty<Option<Rc<dyn IBrush>>> {
            FerroProperty::register::<TextPresenter, _>("SelectionBrush", None)
        }
    );

    ferro_property!(
        /// Defines the `SelectionForegroundBrush` property.
        pub fn selection_foreground_brush_property() -> StyledProperty<Option<Rc<dyn IBrush>>> {
            FerroProperty::register::<TextPresenter, _>("SelectionForegroundBrush", None)
        }
    );

    ferro_property!(
        /// Defines the `CaretBrush` property.
        pub fn caret_brush_property() -> StyledProperty<Option<Rc<dyn IBrush>>> {
            FerroProperty::register::<TextPresenter, _>("CaretBrush", None)
        }
    );

    ferro_property!(
        /// Defines the `CaretBlinkInterval` property.
        pub fn caret_blink_interval_property() -> StyledProperty<Duration> {
            TextBox::caret_blink_interval_property().add_owner::<TextPresenter>()
        }
    );

    ferro_property!(
        /// Defines the `SelectionStart` property.
        pub fn selection_start_property() -> StyledProperty<i32> {
            TextBox::selection_start_property()
                .add_owner_with::<TextPresenter>(StyledPropertyMetadata::new(None).with_coerce(TextBox::coerce_caret_index))
        }
    );

    ferro_property!(
        /// Defines the `SelectionEnd` property.
        pub fn selection_end_property() -> StyledProperty<i32> {
            TextBox::selection_end_property()
                .add_owner_with::<TextPresenter>(StyledPropertyMetadata::new(None).with_coerce(TextBox::coerce_caret_index))
        }
    );

    ferro_property!(
        /// Defines the `Text` property.
        pub fn text_property() -> StyledProperty<Option<String>> {
            TextBlock::text_property()
                .add_owner_with::<TextPresenter>(StyledPropertyMetadata::new(Some(Some(String::new()))))
        }
    );

    ferro_property!(
        /// Defines the `PreeditText` property.
        pub fn preedit_text_property() -> StyledProperty<Option<String>> {
            FerroProperty::register::<TextPresenter, _>("PreeditText", None)
        }
    );

    ferro_property!(
        /// Defines the `PreeditTextCursorPosition` property.
        pub fn preedit_text_cursor_position_property() -> StyledProperty<Option<i32>> {
            FerroProperty::register::<TextPresenter, _>("PreeditTextCursorPosition", None)
        }
    );

    ferro_property!(
        /// Defines the `TextAlignment` property.
        pub fn text_alignment_property() -> AttachedProperty<TextAlignment> {
            TextBlock::text_alignment_property().add_owner::<TextPresenter>()
        }
    );

    ferro_property!(
        /// Defines the `TextWrapping` property.
        pub fn text_wrapping_property() -> AttachedProperty<TextWrapping> {
            TextBlock::text_wrapping_property().add_owner::<TextPresenter>()
        }
    );

    ferro_property!(
        /// Defines the `LineHeight` property.
        pub fn line_height_property() -> AttachedProperty<f64> {
            TextBlock::line_height_property().add_owner::<TextPresenter>()
        }
    );

    ferro_property!(
        /// Defines the `LetterSpacing` property.
        pub fn letter_spacing_property() -> AttachedProperty<f64> {
            TextElement::letter_spacing_property().add_owner::<TextPresenter>()
        }
    );

    ferro_property!(
        /// Defines the `Background` property.
        pub fn background_property() -> StyledProperty<Option<Rc<dyn IBrush>>> {
            Border::background_property().add_owner::<TextPresenter>()
        }
    );
} }

impl TextPresenter {
    fn static_constructor() {
        Visual::affects_render::<TextPresenter>(&[
            // Its drawing records its position in the root (`previous_offset`): it records the
            // drawing again when it moves (desktop-performance.md section 9.13).
            Visual::bounds_property().as_property(),
            Self::caret_brush_property().as_property(),
            Self::selection_brush_property().as_property(),
            Self::selection_foreground_brush_property().as_property(),
            TextElement::foreground_property().as_property(),
            Self::show_selection_highlight_property().as_property(),
        ]);
    }

    /// Creates the class data; see [`ferroui_base::FerroObject::construct`].
    #[ferroui_base::constructor]
    pub fn construct() -> Self {
        Self {
            base: Control::construct(),
            editing: Box::new(TextPresenterEditing {
                caret_timer: RefCell::new(None),
                caret_timer_tick: RefCell::new(None),
                caret_blink: Cell::new(false),
                last_character_hit: Cell::new(CharacterHit::default()),
                caret_bounds: Cell::new(Rect::default()),
                caret_bounds_dirty: Cell::new(false),
                pending_caret_text_position: Cell::new(None),
                navigation_position: Cell::new(Point::default()),
                previous_offset: Cell::new(None),
                layer: RefCell::new(None),
                text_selection_handle_canvas: RefCell::new(None),
                handles_are_due: Cell::new(false),
                caret_bounds_changed: HandlerList::new(),
                current_im_client: RefCell::new(None),
                font_features_subscription: RefCell::new(None),
                layout_is_stale: Cell::new(false),
                keeps_paragraphs: Cell::new(false),
                spelling_errors: RefCell::new(None),
            }),
            text_layout: RefCell::new(None),
            text_run_cache: RefCell::new(None),
            constraint: Cell::new(Size::default()),
            utf16_text: RefCell::new(None),
        }
    }

    /// Deviation (DEVIATIONS.md, Text block): upstream does not lay the text out again
    /// when the `FontFeatures` collection it has changes; the presenter follows it.
    fn refresh_font_features_subscription(&self) {
        let previous = self.editing.font_features_subscription.borrow_mut().take();
        if let Some(previous) = previous {
            previous.dispose();
        }
        let subscription = self.font_features().map(|features| {
            let weak = self.to_ref().downgrade();
            features.collection_changed(move |_| {
                if let Some(this) = weak.upgrade() {
                    this.invalidate_text_layout();
                }
            })
        });
        *self.editing.font_features_subscription.borrow_mut() = subscription;
    }

    /// Initializes a new instance of the `TextPresenter` class.
    pub fn new() -> Ref<Self> {
        instantiate!(Self::construct())
    }

    /// Occurs when the bounds of the caret change.
    ///
    /// Dropping the returned guard removes the handler;
    /// [`Subscription::detach`] keeps it for the life of the presenter.
    pub fn caret_bounds_changed(&self, handler: impl Fn() + 'static) -> Subscription {
        let token = self.editing.caret_bounds_changed.add(Rc::new(handler));
        let weak = self.to_ref().downgrade();
        Subscription::new(Disposable::create(move || {
            if let Some(this) = weak.upgrade() {
                this.editing.caret_bounds_changed.remove(token);
            }
        }))
    }

    /// A brush used to paint the control's background.
    pub fn background(&self) -> Option<Rc<dyn IBrush>> {
        self.get_value(Self::background_property())
    }

    pub fn set_background(&self, value: Option<Rc<dyn IBrush>>) {
        self.set_value(Self::background_property(), value)
    }

    /// Whether the presenter shows a selection highlight.
    pub fn show_selection_highlight(&self) -> bool {
        self.get_value(Self::show_selection_highlight_property())
    }

    pub fn set_show_selection_highlight(&self, value: bool) {
        self.set_value(Self::show_selection_highlight_property(), value)
    }

    /// The text.
    pub fn text(&self) -> Option<String> {
        self.get_value(Self::text_property())
    }

    pub fn set_text(&self, value: Option<&str>) {
        self.set_value(Self::text_property(), value.map(str::to_owned))
    }

    /// The text an input method is composing, displayed at the caret.
    pub fn preedit_text(&self) -> Option<String> {
        self.get_value(Self::preedit_text_property())
    }

    pub fn set_preedit_text(&self, value: Option<&str>) {
        self.set_value(Self::preedit_text_property(), value.map(str::to_owned))
    }

    /// The position of the cursor within the pre-edit text.
    pub fn preedit_text_cursor_position(&self) -> Option<i32> {
        self.get_value(Self::preedit_text_cursor_position_property())
    }

    pub fn set_preedit_text_cursor_position(&self, value: Option<i32>) {
        self.set_value(Self::preedit_text_cursor_position_property(), value)
    }

    /// Complete run properties at UTF-16 ranges of committed `Text`.
    pub fn text_style_overrides(&self) -> Option<TextStyleOverrides> {
        self.get_value(Self::text_style_overrides_property())
    }

    pub fn text_paragraph_styles(&self) -> Option<TextParagraphStyles> {
        self.get_value(Self::text_paragraph_styles_property())
    }

    pub fn set_text_paragraph_styles(&self, value: Option<TextParagraphStyles>) {
        self.set_value(Self::text_paragraph_styles_property(), value)
    }

    /// Selection colors and IME decorations preserve these properties. The
    /// collection is immutable; assign a new one after editing the text.
    pub fn set_text_style_overrides(&self, value: Option<TextStyleOverrides>) {
        self.set_value(Self::text_style_overrides_property(), value)
    }

    /// The font family.
    pub fn font_family(&self) -> FontFamily {
        TextElement::get_font_family(self)
    }

    pub fn set_font_family(&self, value: FontFamily) {
        TextElement::set_font_family_on(self, value)
    }

    /// The font features.
    pub fn font_features(&self) -> Option<FontFeatureCollection> {
        TextElement::get_font_features(self)
    }

    pub fn set_font_features(&self, value: Option<FontFeatureCollection>) {
        TextElement::set_font_features_on(self, value)
    }

    /// The values of the variation axes of a variable font.
    pub fn font_variations(&self) -> Option<FontVariationSettings> {
        TextElement::get_font_variations(self)
    }

    pub fn set_font_variations(&self, value: Option<FontVariationSettings>) {
        TextElement::set_font_variations_on(self, value)
    }

    /// The font size.
    pub fn font_size(&self) -> f64 {
        TextElement::get_font_size(self)
    }

    pub fn set_font_size(&self, value: f64) {
        TextElement::set_font_size_on(self, value)
    }

    /// The font style.
    pub fn font_style(&self) -> FontStyle {
        TextElement::get_font_style(self)
    }

    pub fn set_font_style(&self, value: FontStyle) {
        TextElement::set_font_style_on(self, value)
    }

    /// The font weight.
    pub fn font_weight(&self) -> FontWeight {
        TextElement::get_font_weight(self)
    }

    pub fn set_font_weight(&self, value: FontWeight) {
        TextElement::set_font_weight_on(self, value)
    }

    /// The font stretch.
    pub fn font_stretch(&self) -> FontStretch {
        TextElement::get_font_stretch(self)
    }

    pub fn set_font_stretch(&self, value: FontStretch) {
        TextElement::set_font_stretch_on(self, value)
    }

    /// A brush used to paint the text.
    pub fn foreground(&self) -> Option<Rc<dyn IBrush>> {
        TextElement::get_foreground(self)
    }

    pub fn set_foreground(&self, value: Option<Rc<dyn IBrush>>) {
        TextElement::set_foreground_on(self, value)
    }

    /// The control's text wrapping mode.
    pub fn text_wrapping(&self) -> TextWrapping {
        self.get_value(Self::text_wrapping_property())
    }

    pub fn set_text_wrapping(&self, value: TextWrapping) {
        self.set_value(Self::text_wrapping_property(), value)
    }

    /// The line height. By default, this is set to NaN, which determines the
    /// appropriate height automatically.
    pub fn line_height(&self) -> f64 {
        self.get_value(Self::line_height_property())
    }

    pub fn set_line_height(&self, value: f64) {
        self.set_value(Self::line_height_property(), value)
    }

    /// The letter spacing.
    pub fn letter_spacing(&self) -> f64 {
        self.get_value(Self::letter_spacing_property())
    }

    pub fn set_letter_spacing(&self, value: f64) {
        self.set_value(Self::letter_spacing_property(), value)
    }

    /// The text alignment.
    pub fn text_alignment(&self) -> TextAlignment {
        self.get_value(Self::text_alignment_property())
    }

    pub fn set_text_alignment(&self, value: TextAlignment) {
        self.set_value(Self::text_alignment_property(), value)
    }

    /// The `TextLayout` used to render the text.
    pub fn text_layout(&self) -> Rc<TextLayout> {
        if let Some(text_layout) = self.text_layout.borrow().as_ref() {
            return text_layout.clone();
        }

        self.editing.layout_is_stale.set(false);
        let text_layout = self.create_text_layout();
        *self.text_layout.borrow_mut() = Some(text_layout.clone());

        // The caret is measured against the new layout by
        // `ensure_caret_bounds`, which the measure pass runs once the layout
        // is stored. Doing it here would let a `caret_bounds_changed` handler
        // invalidate the layout this getter is returning.
        self.editing.caret_bounds_dirty.set(true);

        text_layout
    }

    pub fn caret_index(&self) -> i32 {
        self.get_value(Self::caret_index_property())
    }

    pub fn set_caret_index(&self, value: i32) {
        self.set_value(Self::caret_index_property(), value)
    }

    /// The caret rectangle relative to this presenter.
    ///
    /// The rectangle has zero width. Its X/Y position and height describe the
    /// caret location within the presenter's text layout coordinates.
    pub fn cursor_rectangle(&self) -> Rect {
        self.ensure_caret_bounds();

        self.editing.caret_bounds.get()
    }

    /// The character displayed in place of every character of the text
    /// (`'\0'`: none).
    pub fn password_char(&self) -> char {
        self.get_value(Self::password_char_property())
    }

    pub fn set_password_char(&self, value: char) {
        self.set_value(Self::password_char_property(), value)
    }

    pub fn reveal_password(&self) -> bool {
        self.get_value(Self::reveal_password_property())
    }

    pub fn set_reveal_password(&self, value: bool) {
        self.set_value(Self::reveal_password_property(), value)
    }

    pub fn selection_brush(&self) -> Option<Rc<dyn IBrush>> {
        self.get_value(Self::selection_brush_property())
    }

    pub fn set_selection_brush(&self, value: Option<Rc<dyn IBrush>>) {
        self.set_value(Self::selection_brush_property(), value)
    }

    pub fn selection_foreground_brush(&self) -> Option<Rc<dyn IBrush>> {
        self.get_value(Self::selection_foreground_brush_property())
    }

    pub fn set_selection_foreground_brush(&self, value: Option<Rc<dyn IBrush>>) {
        self.set_value(Self::selection_foreground_brush_property(), value)
    }

    pub fn caret_brush(&self) -> Option<Rc<dyn IBrush>> {
        self.get_value(Self::caret_brush_property())
    }

    pub fn set_caret_brush(&self, value: Option<Rc<dyn IBrush>>) {
        self.set_value(Self::caret_brush_property(), value)
    }

    /// The caret blink rate.
    pub fn caret_blink_interval(&self) -> Duration {
        self.get_value(Self::caret_blink_interval_property())
    }

    pub fn set_caret_blink_interval(&self, value: Duration) {
        self.set_value(Self::caret_blink_interval_property(), value)
    }

    pub fn selection_start(&self) -> i32 {
        self.get_value(Self::selection_start_property())
    }

    pub fn set_selection_start(&self, value: i32) {
        self.set_value(Self::selection_start_property(), value)
    }

    pub fn selection_end(&self) -> i32 {
        self.get_value(Self::selection_end_property())
    }

    pub fn set_selection_end(&self, value: i32) {
        self.set_value(Self::selection_end_property(), value)
    }

    /// The canvas of the touch selection handles of the presenter, once
    /// they have been asked for. It lives in the text selector layer of the
    /// top level.
    pub(crate) fn text_selection_handle_canvas(&self) -> Option<Ref<TextSelectionHandleCanvas>> {
        self.editing.text_selection_handle_canvas.borrow().clone()
    }

    /// The input method client that currently edits the text of the
    /// presenter. The client refers to the presenter, so the presenter
    /// refers to it weakly.
    pub fn current_im_client(&self) -> Option<Rc<TextBoxTextInputMethodClient>> {
        self.editing.current_im_client.borrow().as_ref().and_then(Weak::upgrade)
    }

    pub fn set_current_im_client(&self, value: Option<Rc<TextBoxTextInputMethodClient>>) {
        *self.editing.current_im_client.borrow_mut() = value.as_ref().map(Rc::downgrade);
    }


    /// The UTF-16 form of `Text`, transcoded once per text.
    fn utf16_text(&self) -> Option<ReadOnlyMemory<u16>> {
        if let Some(utf16_text) = self.utf16_text.borrow().as_ref() {
            return utf16_text.clone();
        }

        let utf16_text = self.text().map(|text| ReadOnlyMemory::<u16>::from_str(&text));
        *self.utf16_text.borrow_mut() = Some(utf16_text.clone());
        utf16_text
    }

    /// Creates the `TextLayout` used to render the text.
    ///
    /// * `constraint` — the constraint of the text.
    /// * `text` — the text to format.
    fn create_text_layout_internal(
        &self,
        constraint: Size,
        text: Option<ReadOnlyMemory<u16>>,
        defaults: Rc<dyn TextRunProperties>,
        text_style_overrides: Option<Rc<[ValueSpan<Rc<dyn TextRunProperties>>]>>,
        paragraph_styles: Option<TextParagraphStyles>,
    ) -> Rc<TextLayout> {
        let max_width = if MathUtilities::is_zero(constraint.width) { f64::INFINITY } else { constraint.width };
        let max_height = if MathUtilities::is_zero(constraint.height) { f64::INFINITY } else { constraint.height };

        let text_run_cache = self.text_run_cache.borrow_mut().get_or_insert_with(|| Rc::new(TextRunCache::new())).clone();
        if text_style_overrides.is_none() {
            text_run_cache.apply_style_change(|| (self.foreground(), None));
        }

        let source = Rc::new(FormattedTextSource::new(
            text.unwrap_or_default(), defaults.clone(), text_style_overrides,
        ));
        let paragraph = Rc::new(GenericTextParagraphProperties::with_all(
            self.flow_direction(), self.text_alignment(), true, false, defaults,
            self.text_wrapping(), self.line_height(), 0.0, self.letter_spacing(),
        ));
        Rc::new(TextLayout::from_text_source_with_paragraph_styles(
            source, paragraph, None, max_width, max_height, 0, Some(text_run_cache),
            paragraph_styles,
        ))
    }

    /// Renders the `TextPresenter` to a drawing context.
    fn render_internal(&self, context: &mut DrawingContext) {
        if let Some(background) = self.background() {
            context.fill_rectangle(&background, Rect::from_size(self.bounds().size()), 0.0);
        }

        let mut top = 0.0;
        let left = 0.0;

        let text_layout = self.text_layout();
        let text_height = text_layout.height();
        let bounds_height = self.bounds().height;

        if bounds_height < text_height {
            match self.vertical_alignment() {
                VerticalAlignment::Center => top += (bounds_height - text_height) / 2.0,
                VerticalAlignment::Bottom => top += bounds_height - text_height,
                _ => {}
            }
        }

        text_layout.draw(context, Point::new(left, top));

        self.render_spelling_errors(context, &text_layout, Point::new(left, top));
    }

    /// The misspelled words of `Text` the presenter underlines, in UTF-16 code units of the
    /// committed text (#1261).
    pub fn spelling_errors(&self) -> Option<Rc<[SpellingError]>> {
        self.editing.spelling_errors.borrow().clone()
    }

    /// Sets the misspelled words the presenter underlines (`None` or empty: none).
    pub(crate) fn set_spelling_errors(&self, value: Option<Rc<[SpellingError]>>) {
        let value = value.filter(|errors| !errors.is_empty());
        let changed = match (&*self.editing.spelling_errors.borrow(), &value) {
            (None, None) => false,
            (Some(old), Some(new)) => old[..] != new[..],
            _ => true,
        };
        if changed {
            *self.editing.spelling_errors.borrow_mut() = value;
            self.invalidate_visual();
        }
    }

    /// Underlines the misspelled words with a wavy line under each line of each word, stroked
    /// as one geometry through the drawing context (the GPU path of every backend). A word
    /// that the pre-edit text of an input method splits is not underlined while it is there.
    fn render_spelling_errors(&self, context: &mut DrawingContext, text_layout: &TextLayout, origin: Point) {
        let Some(errors) = self.spelling_errors() else { return };
        let preedit_length = self.preedit_text().map_or(0, |text| text.encode_utf16().count());
        let caret_index = self.caret_index().max(0) as usize;
        let mut rects = Vec::new();
        for error in errors.iter() {
            let (start, end) = match preedit_length {
                0 => (error.start, error.end()),
                _ if error.end() <= caret_index => (error.start, error.end()),
                _ if error.start >= caret_index => (error.start + preedit_length, error.end() + preedit_length),
                _ => continue,
            };
            rects.extend(text_layout.hit_test_text_range(start as i32, (end - start) as i32));
        }
        let Some(geometry) = spelling_error_geometry(&rects, origin) else { return };
        let brush: Rc<dyn IImmutableBrush> = Rc::new(ImmutableSolidColorBrush::new(SPELLING_ERROR_COLOR));
        let pen: Rc<dyn IPen> = Rc::new(ImmutablePen::with_brush(Some(brush), 1.0));
        context.draw_geometry(None, Some(&pen), &geometry);
    }

    /// The end points of the line the caret is drawn as.
    pub(crate) fn get_caret_points(&self) -> (Point, Point) {
        let last_character_hit = self.editing.last_character_hit.get();
        let caret_index = last_character_hit.first_character_index() + last_character_hit.trailing_length();
        let text_layout = self.text_layout();
        let line_index =
            text_layout.get_line_index_from_character_index(caret_index, last_character_hit.trailing_length() > 0);
        let text_line = &text_layout.text_lines()[line_index as usize];

        let caret_bounds = self.editing.caret_bounds.get();

        let mut x = caret_bounds.x.floor() + 0.5;
        let y = caret_bounds.y.floor() + 0.5;
        let b = caret_bounds.bottom().ceil() - 0.5;

        if caret_bounds.x > 0.0 && caret_bounds.x >= text_layout.line_origin(line_index as usize).x
            + text_line.start() + text_line.width_including_trailing_whitespace() {
            x -= 1.0;
        }

        (Point::new(x, y), Point::new(x, b))
    }

    pub fn show_caret(&self) {
        self.ensure_caret_timer();
        if self.editing.text_selection_handle_canvas.borrow().is_some() {
            self.ensure_text_selection_layer();
        } else {
            self.editing.handles_are_due.set(true);
        }
        self.editing.caret_blink.set(true);
        self.start_caret_timer();
        self.invalidate_visual();
    }

    /// Makes the selection handles when the caret is shown without them, and returns the new ones.
    ///
    /// Deviation (DEVIATIONS.md, Selection and pages): upstream makes them with the caret. They are
    /// hidden until a finger or a pen has touched the presenter, and close the menu of the text box
    /// when its text changes: the touches and the menus are what calls this.
    pub(crate) fn make_due_handles(&self) -> Option<Ref<TextSelectionHandleCanvas>> {
        if !self.editing.handles_are_due.get() {
            return None;
        }
        self.ensure_text_selection_layer();
        self.text_selection_handle_canvas()
    }

    pub(crate) fn ensure_text_selection_layer(&self) {
        self.editing.handles_are_due.set(false);
        let canvas = self.text_selection_handle_canvas();
        let canvas = match canvas {
            Some(canvas) => canvas,
            None => {
                let canvas = TextSelectionHandleCanvas::new();
                *self.editing.text_selection_handle_canvas.borrow_mut() = Some(canvas.clone());
                canvas
            }
        };
        canvas.set_presenter(Some(&self.to_ref()));
        let layer = TextSelectorLayer::get_text_selector_layer(self);
        *self.editing.layer.borrow_mut() = layer.as_ref().map(Ref::downgrade);
        let is_in_layer = |parent: &Option<Ref<Visual>>| match (parent, &layer) {
            (Some(parent), Some(layer)) => *parent == *layer,
            (None, None) => true,
            _ => false,
        };
        let parent = canvas.visual_parent();
        if parent.is_some() && !is_in_layer(&parent) {
            if let Some(l) = parent.and_then(|parent| parent.cast::<TextSelectorLayer>()) {
                l.remove(canvas.clone());
            }
        }
        if let Some(layer) = &layer {
            if !is_in_layer(&canvas.visual_parent()) {
                layer.add(canvas);
            }
        }
    }

    pub(crate) fn remove_text_selection_canvas(&self) {
        self.editing.handles_are_due.set(false);
        // The reference holds the layer strongly; here it is weak, so the canvas is released
        // from the presenter also when the layer is already gone.
        let had_layer = self.editing.layer.borrow().is_some();
        let layer = self.editing.layer.borrow().as_ref().and_then(WeakRef::upgrade);
        if let (true, Some(canvas)) = (had_layer, self.text_selection_handle_canvas()) {
            canvas.set_presenter(None);
            if let Some(layer) = layer {
                layer.remove(canvas);
            }
        }

        *self.editing.text_selection_handle_canvas.borrow_mut() = None;
    }

    pub fn hide_caret(&self) {
        self.editing.caret_blink.set(false);
        self.stop_caret_timer();
        self.invalidate_visual();
    }

    pub(crate) fn caret_changed(&self) {
        if self.visual_parent().is_none() {
            return;
        }

        self.ensure_caret_timer();

        let is_enabled = self.editing.caret_timer.borrow().as_ref().is_some_and(|caret_timer| caret_timer.is_enabled());

        if is_enabled {
            self.editing.caret_blink.set(true);
            self.stop_caret_timer();
            self.start_caret_timer();
            self.invalidate_visual();
        } else {
            self.start_caret_timer();
            self.invalidate_visual();
            self.stop_caret_timer();
        }

        if self.is_measure_valid() {
            self.bring_into_view_rect(self.editing.caret_bounds.get());
        } else {
            // The measure is currently invalid so there's no point trying to
            // bring the current char into view until a measure has been
            // carried out as the scroll viewer extents may not be up-to-date.
            let weak = self.to_ref().downgrade();

            Dispatcher::ui_thread().post_local(
                move || {
                    if let Some(this) = weak.upgrade() {
                        this.bring_into_view_rect(this.editing.caret_bounds.get());
                    }
                },
                // `AfterRender`, which the dispatcher does not export by name.
                DispatcherPriority::from_value(DispatcherPriority::UI_THREAD_RENDER.value() + 1),
            );
        }
    }

    /// The text with the pre-edit text inserted at the caret.
    fn get_combined_text(
        text: Option<ReadOnlyMemory<u16>>,
        caret_index: i32,
        preedit_text: Option<&ReadOnlyMemory<u16>>,
    ) -> Option<ReadOnlyMemory<u16>> {
        let Some(preedit_text) = preedit_text.filter(|preedit_text| !preedit_text.is_empty()) else {
            return text;
        };

        let Some(text) = text.filter(|text| !text.is_empty()) else {
            return Some(preedit_text.clone());
        };

        let text = text.span();
        // A caret outside of the text is a programmer error, as in the
        // reference (the property coerces what is set, a text set afterwards
        // does not move it).
        let caret_index = caret_index as usize;
        let mut combined = Vec::with_capacity(text.len() + preedit_text.len());

        combined.extend_from_slice(&text[..caret_index]);
        combined.extend_from_slice(preedit_text.span());
        combined.extend_from_slice(&text[caret_index..]);

        Some(ReadOnlyMemory::from_vec(combined))
    }

    /// Invalidates the text layout (`invalidate_text_layout`) for a change of parts of the text
    /// or of their style.
    fn invalidate_text_layout_of_parts(&self) {
        self.editing.keeps_paragraphs.set(true);
        self.invalidate_text_layout();
        self.editing.keeps_paragraphs.set(false);
    }

    /// `of_selection`: the color of the selected text changed, not that of the text.
    fn invalidate_text_layout_for_color(&self, of_selection: bool) {
        // Color-only changes do not alter glyph metrics or layout bounds; skip `invalidate_measure`.
        // Preserve shaped runs when there are no per-range style/selection foreground overrides.
        if let Some(text_run_cache) = self.text_run_cache.borrow().as_ref() {
            if of_selection {
                text_run_cache.retire();
            } else if self.text_style_overrides().is_none()
                && self.selection_foreground_brush().is_none()
                && self.preedit_text().is_none_or(|preedit_text| preedit_text.is_empty())
            {
                text_run_cache.restyle_later();
            } else {
                text_run_cache.invalidate();
            }
        }
        self.dispose_text_layout();
        self.invalidate_visual();
    }

    /// Whether the layout can be the one a new measure or arrangement would make. A derived class
    /// that makes the layout by itself makes a new one for each of them, and so does a
    /// composition: what the input method client takes out of the text for it changes without a
    /// property of the presenter.
    fn may_keep_text_layout(&self) -> bool {
        !self.editing.layout_is_stale.get()
            && std::ptr::eq(self.get_type(), <TextPresenter as ferroui_base::StaticType>::TYPE)
            && !self.with_value(Self::preedit_text_property(), |text| {
                text.as_deref().is_some_and(|text| !text.is_empty())
            })
    }

    /// Sets the constraint of the layout, and lets the layout go unless it is what a layout for
    /// `constraint` would be, as a text block does (`TextBlock::holds_layout_for`): a text is
    /// laid out once for the caret, the measure, the arrangement and the render that follow a
    /// change of it. The caret is measured again in both cases.
    fn set_text_layout_constraint(&self, constraint: Size) {
        let created_for = self.constraint.replace(constraint);
        let text_layout = self.text_layout.borrow().clone();
        let holds = text_layout.is_some_and(|text_layout| {
            let left = match self.text_alignment() {
                TextAlignment::Left => true,
                TextAlignment::Start => self.flow_direction() == FlowDirection::LeftToRight,
                TextAlignment::End => self.flow_direction() == FlowDirection::RightToLeft,
                _ => false,
            };
            let whole_lines = left && self.text_wrapping() == TextWrapping::NoWrap;
            self.may_keep_text_layout()
                && self.with_value(Self::text_paragraph_styles_property(), Option::is_none)
                && TextBlock::holds_layout_for(&text_layout, created_for, constraint, left, whole_lines, || false)
        });
        if holds {
            self.editing.caret_bounds_dirty.set(true);
        } else {
            self.dispose_text_layout();
        }
    }

    fn invalidate_text_layout_keep_cache(&self) {
        self.dispose_text_layout();

        self.invalidate_visual();
        self.invalidate_measure();
    }

    fn dispose_text_layout(&self) {
        let text_layout = self.text_layout.borrow_mut().take();

        if let Some(text_layout) = text_layout {
            text_layout.dispose();
        }
    }

    fn caret_timer_tick(&self) {
        self.editing.caret_blink.set(!self.editing.caret_blink.get());

        self.invalidate_visual();
    }

    fn start_caret_timer(&self) {
        let caret_timer = self.editing.caret_timer.borrow().clone();

        if let Some(caret_timer) = caret_timer {
            caret_timer.start();
        }
    }

    fn stop_caret_timer(&self) {
        let caret_timer = self.editing.caret_timer.borrow().clone();

        if let Some(caret_timer) = caret_timer {
            caret_timer.stop();
        }
    }

    fn unsubscribe_caret_timer_tick(&self) {
        let subscription = self.editing.caret_timer_tick.borrow_mut().take();

        if let Some(subscription) = subscription {
            subscription.dispose();
        }
    }

    /// Normalizes a text position into a caret-valid [`CharacterHit`] via the
    /// line's caret hit walkers, so positions on cluster or run boundaries
    /// (the end of a preedit shaped with a fallback font, a surrogate pair)
    /// resolve to a hit the layout can measure.
    fn get_caret_character_hit(text_layout: &TextLayout, text_position: i32, trailing_edge: bool) -> CharacterHit {
        let line_index = text_layout.get_line_index_from_character_index(text_position, trailing_edge);
        let text_line = &text_layout.text_lines()[line_index as usize];

        let mut character_hit = text_line.get_previous_caret_character_hit(CharacterHit::new(text_position));

        let next_caret_character_hit = text_line.get_next_caret_character_hit(character_hit);

        if next_caret_character_hit.first_character_index() <= text_position {
            character_hit = next_caret_character_hit;
        }

        if text_position == character_hit.first_character_index() + character_hit.trailing_length() {
            return character_hit;
        }

        if trailing_edge {
            character_hit
        } else {
            CharacterHit::new(character_hit.first_character_index())
        }
    }

    pub fn move_caret_to_text_position(&self, text_position: i32, trailing_edge: bool) {
        let text_layout = self.text_layout();

        self.update_caret(Self::get_caret_character_hit(&text_layout, text_position, trailing_edge), true);

        self.editing.navigation_position.set(self.editing.caret_bounds.get().position());

        self.caret_changed();
    }

    pub fn move_caret_to_point(&self, point: Point) {
        let hit = self.text_layout().hit_test_point(point);

        self.update_caret(hit.character_hit(), true);

        self.editing.navigation_position.set(self.editing.caret_bounds.get().position());

        self.caret_changed();
    }

    pub fn move_caret_vertical(&self, direction: LogicalDirection) {
        let text_layout = self.text_layout();

        let mut line_index = text_layout.get_line_index_from_character_index(
            self.caret_index(),
            self.editing.last_character_hit.get().trailing_length() > 0,
        );

        if line_index < 0 {
            return;
        }

        let current_x = self.editing.navigation_position.get().x;

        if direction == LogicalDirection::Forward {
            if line_index + 1 > text_layout.text_lines().len() as i32 - 1 {
                return;
            }

            line_index += 1;
        } else {
            if line_index - 1 < 0 {
                return;
            }

            line_index -= 1;

        }

        let navigation_position = self.editing.navigation_position.get();

        self.move_caret_to_point(Point::new(current_x, text_layout.line_origin(line_index as usize).y));

        self.editing.navigation_position.set(navigation_position.with_y(self.editing.caret_bounds.get().y));

        self.caret_changed();
    }

    fn ensure_caret_timer(&self) {
        if self.editing.caret_timer.borrow().is_none() {
            self.reset_caret_timer();
        }
    }

    fn reset_caret_timer(&self) {
        let mut is_enabled = false;

        let caret_timer = self.editing.caret_timer.borrow_mut().take();

        if let Some(caret_timer) = caret_timer {
            self.unsubscribe_caret_timer_tick();

            if caret_timer.is_enabled() {
                caret_timer.stop();
                is_enabled = true;
            }
        }

        let caret_blink_interval = self.caret_blink_interval();

        if !caret_blink_interval.is_zero() {
            let caret_timer = DispatcherTimer::new();
            caret_timer.set_interval(caret_blink_interval);

            // The handler is created once per timer: a tick allocates nothing.
            let weak = self.to_ref().downgrade();
            let subscription = caret_timer.tick(move |_| {
                if let Some(this) = weak.upgrade() {
                    this.caret_timer_tick();
                }
            }).detach();

            *self.editing.caret_timer_tick.borrow_mut() = Some(Subscription::new(subscription));
            *self.editing.caret_timer.borrow_mut() = Some(caret_timer.clone());

            if is_enabled {
                caret_timer.start();
            }
        }
    }

    pub fn get_next_character_hit(&self, direction: LogicalDirection) -> CharacterHit {
        let Some(text) = self.utf16_text() else {
            return CharacterHit::default();
        };
        let text_length = text.len() as i32;

        let mut character_hit = self.editing.last_character_hit.get();
        let mut caret_index = character_hit.first_character_index() + character_hit.trailing_length();

        let text_layout = self.text_layout();
        let text_lines = text_layout.text_lines();

        let mut line_index = text_layout.get_line_index_from_character_index(caret_index, false);

        if line_index < 0 {
            return CharacterHit::default();
        }

        if direction == LogicalDirection::Forward {
            while line_index < text_lines.len() as i32 {
                let text_line = &text_lines[line_index as usize];

                character_hit = text_line.get_next_caret_character_hit(character_hit);

                caret_index = character_hit.first_character_index() + character_hit.trailing_length();

                if text_line.trailing_whitespace_length() > 0
                    && caret_index == text_line.first_text_source_index() + text_line.length()
                {
                    character_hit = CharacterHit::new(caret_index);
                }

                if caret_index >= text_length {
                    character_hit = CharacterHit::new(text_length);

                    break;
                }

                // FerroLean: line_content_end_reachable — text_line.length() includes new_line_length().
                if caret_index + text_line.new_line_length() == text_line.first_text_source_index() + text_line.length()
                {
                    break;
                }

                if caret_index <= self.caret_index() {
                    line_index += 1;

                    continue;
                }

                break;
            }
        } else {
            while line_index >= 0 {
                let text_line = &text_lines[line_index as usize];

                character_hit = text_line.get_previous_caret_character_hit(character_hit);

                caret_index = character_hit.first_character_index() + character_hit.trailing_length();

                if caret_index >= self.caret_index() {
                    line_index -= 1;

                    continue;
                }

                break;
            }
        }

        character_hit
    }

    pub fn move_caret_horizontal(&self, mut direction: LogicalDirection) {
        let layout = self.text_layout();
        let index = layout.get_line_index_from_character_index(self.caret_index(), self.editing.last_character_hit.get().trailing_length() > 0);
        if layout.line_flow_direction(index.max(0) as usize) == FlowDirection::RightToLeft {
            direction = if direction == LogicalDirection::Forward {
                LogicalDirection::Backward
            } else {
                LogicalDirection::Forward
            };
        }

        let character_hit = self.get_next_character_hit(direction);

        self.update_caret(character_hit, true);

        self.editing.navigation_position.set(self.editing.caret_bounds.get().position());

        self.caret_changed();
    }

    pub(crate) fn update_caret(&self, character_hit: CharacterHit, notify: bool) {
        self.editing.last_character_hit.set(character_hit);
        self.editing.pending_caret_text_position.set(None);
        self.editing.caret_bounds_dirty.set(true);

        self.ensure_caret_bounds();

        if notify {
            self.set_current_value(
                Self::caret_index_property(),
                character_hit.first_character_index() + character_hit.trailing_length(),
            );
        }
    }

    /// Measures the caret against the current layout and reports a move.
    /// Reads the layout field rather than the property, so it never builds
    /// one: with no layout the caret stays dirty until the measure pass that
    /// builds it calls back here.
    fn ensure_caret_bounds(&self) {
        if !self.editing.caret_bounds_dirty.get() {
            return;
        }

        let Some(text_layout) = self.text_layout.borrow().clone() else {
            return;
        };

        self.editing.caret_bounds_dirty.set(false);

        if let Some(pending_position) = self.editing.pending_caret_text_position.take() {
            self.editing.last_character_hit.set(Self::get_caret_character_hit(&text_layout, pending_position, false));
        }

        let character_hit = self.editing.last_character_hit.get();
        let caret_index = character_hit.first_character_index() + character_hit.trailing_length();

        let line_index =
            text_layout.get_line_index_from_character_index(caret_index, character_hit.trailing_length() > 0);
        let text_lines = text_layout.text_lines();
        let text_line = &text_lines[line_index as usize];
        let origin = text_layout.line_origin(line_index as usize);
        let distance_x = origin.x + text_line.get_distance_from_character_hit(character_hit);
        let caret_bounds = Rect::new(distance_x, origin.y, 0.0, text_line.height());

        if caret_bounds != self.editing.caret_bounds.get() {
            self.editing.caret_bounds.set(caret_bounds);

            // A handler may invalidate the layout from here. Nothing below
            // reads it, and the invalidation schedules the measure pass that
            // rebuilds it.
            for (_, handler) in self.editing.caret_bounds_changed.snapshot().iter() {
                handler();
            }
        }
    }

    fn on_preedit_changed(&self, preedit_text: Option<&str>, cursor_position: Option<i32>) {
        match preedit_text.filter(|preedit_text| !preedit_text.is_empty()) {
            None => {
                self.editing.pending_caret_text_position.set(Some(self.caret_index()));
                self.editing.caret_bounds_dirty.set(true);

                self.ensure_caret_bounds();
            }
            Some(preedit_text) => {
                let preedit_length = preedit_text.encode_utf16().count() as i32;

                let cursor_pos = match cursor_position {
                    Some(cursor_position) if cursor_position >= 0 && cursor_position <= preedit_length => {
                        cursor_position
                    }
                    _ => preedit_length,
                };

                self.editing.pending_caret_text_position.set(Some(self.caret_index() + cursor_pos));
                self.editing.caret_bounds_dirty.set(true);

                self.invalidate_measure();
                self.caret_changed();
            }
        }
    }
}
