use crate::utils::debug_display::{append_optional_value, build_base_debug_display};
use crate::documents::{EmbeddedControlRun, IInlineHost, Inline, InlineCollection, TextElement, Typography};
use crate::{Border, Control, ControlImpl, Decorator, TextLayoutRoundingPlacement};
use ferroui_base::collections::FerroList;
use ferroui_base::diagnostics::DesignTextEnvironment;
use ferroui_base::input::InputElementImpl;
use ferroui_base::interactivity::{InteractiveImpl, RoutedEvent, RoutedEventArgs, RoutingStrategies};
use ferroui_base::layout::{LayoutHelper, LayoutableImpl, LayoutableImplExt, VerticalAlignment};
use ferroui_base::media::text_formatting::{
    GenericTextParagraphProperties, GenericTextRunProperties, ITextSource, LastStyleRun, SourceText,
    TextCharacters, TextEndOfParagraph, TextLayout, TextLineImpl, TextParagraphProperties, TextRun, TextRunCache,
    TextRunProperties,
};
use ferroui_base::media::{
    DrawingContext, FlowDirection, FontFamily, FontFeatureCollection, FontManager, FontStretch, FontStyle,
    FontVariationSettings, FontWeight, IBrush, TextAlignment, TextDecorationCollection, TextLineBounds, TextTrimming,
    TextWrapping, Typeface,
};
use ferroui_base::reactive::Subscription;
use ferroui_base::utilities::{MathUtilities, OptionCell, ReadOnlyMemory, ValueSpan};
use ferroui_base::{
    ferro_class, ferro_property, AttachedProperty, DirectProperty, FerroObject, FerroObjectImpl, FerroObjectImplExt,
    FerroProperty, FerroPropertyChangedEventArgs, Point, Rect, Ref, Size, StyledElementImpl, StyledProperty,
    StyledPropertyMetadata, StyledPropertyOptions, Thickness, Upcast, Visual, VisualImpl, VisualImplExt, VisualTreeAttachmentEventArgs, WeakRef,
};
use std::cell::{Cell, OnceCell, RefCell};
use std::rc::Rc;

/// A control that displays a block of text.
#[repr(C)]
pub struct TextBlock {
    base: Control,
    // The six fields that follow that are option cells were cells with a borrow flag, and the
    // two subscriptions were inline (docs/porting/desktop-performance.md, section 9.71).
    text_layout: OptionCell<Rc<TextLayout>>,
    /// The default run properties of the layouts, kept until a property they are made of changes
    /// (`invalidate_text_layout`): a layout of a new constraint reuses them, and with them the
    /// glyph typeface they resolved (FerroUI deviation, desktop-performance.md, section 9.8).
    run_properties: OptionCell<Rc<dyn TextRunProperties>>,
    /// The paragraph properties of the layouts, with the alignment they were made with, kept until
    /// a property they are made of changes (desktop-performance.md, section 9.8).
    paragraph_properties: OptionCell<(TextAlignment, Rc<GenericTextParagraphProperties>)>,
    text_run_cache: OptionCell<Rc<TextRunCache>>,
    constraint: Cell<Size>,
    text_runs: RefCell<Option<Rc<Vec<Rc<dyn TextRun>>>>>,
    inlines: RefCell<Option<InlineCollection>>,
    inlines_invalidated: OptionCell<Box<Subscription>>,
    inline_host: OnceCell<Rc<dyn IInlineHost>>,
    /// The UTF-16 form of the text the last layout was created for, so that a
    /// new layout of unchanged text (a new constraint, an arrange) does not
    /// transcode it again.
    utf16_text: Utf16TextCache,
    /// The alpha mask of [`get_alpha_mask`](TextBlock::get_alpha_mask),
    /// created on the first request.
    alpha_mask: OnceCell<Box<ferroui_base::rendering::composition::AlphaMask>>,
    /// The subscription to the changes of the `FontFeatures` collection.
    font_features_subscription: OptionCell<Box<Subscription>>,
    // The small fields, together (section 9.107): between the words they took 24 bytes.
    /// Whether `text_runs` has a control among them (true while they are not built).
    text_runs_embed_controls: Cell<bool>,
    /// Whether `inlines` holds the collection made on first use or one set. An addition
    /// (FerroUI deviation, desktop-performance.md section 9.21): upstream makes the collection,
    /// its logical children and its subscription in the constructor of every text block; most
    /// text blocks show `Text` and never use it.
    inlines_made: Cell<InlinesMade>,
    clear_text_internal: Cell<bool>,
    /// The (resolved) text alignment the cached layout was created with.
    layout_text_alignment: Cell<TextAlignment>,
    /// Whether the last layout trimmed the text (`IsTextTrimmed`), updated after each measure
    /// and arrange.
    is_text_trimmed: Cell<bool>,
    /// Set when `Foreground` changed on a plain `TextBlock`: the cached `TextLayout` remains
    /// valid for layout and is repainted via `draw_with_foreground` without re-measuring or
    /// re-shaping.
    text_layout_foreground_dirty: Cell<bool>,
    /// Whether `text_layout` is a layout the block has let go of, kept for the next one to be
    /// written in its place (docs/porting/desktop-performance.md, section 9.143): the block has no
    /// layout then ([`current_text_layout`](TextBlock::current_text_layout)).
    text_layout_retired: Cell<bool>,
    /// Whether an inline has lost its styles, which the next measure applies again.
    inline_styles_left: Cell<bool>,
}

/// Whether a text block has a collection of inlines.
#[derive(Clone, Copy, PartialEq)]
enum InlinesMade {
    No,
    /// The first use of `inlines` makes the collection and raises the change that connects it: an
    /// empty collection in place of none changes nothing of what the text block shows, so the
    /// change invalidates nothing (a read of a property does not invalidate).
    Now,
    Yes,
}

ferro_class! {
    TextBlock: Control, virtuals TextBlockImpl: ControlImpl {
        /// Renders the control (the overridable part of the sealed `render`).
        #[doc(hidden)]
        fn render_core(this, context: &mut DrawingContext);
        /// Renders the text layout to a drawing context.
        fn render_text_layout(this, context: &mut DrawingContext, origin: Point);
        /// Creates the `TextLayout` used to render the text.
        fn create_text_layout(this, text: Option<&str>) -> Rc<TextLayout>;
    }
}
ferroui_base::ferro_class_info!(TextBlock { new: TextBlock::new });

ferroui_base::ferro_impl_classes!(TextBlock: InteractiveImpl);
ferroui_base::ferro_impl_classes!(TextBlock: InputElementImpl);
impl Drop for TextBlock {
    fn drop(&mut self) {
        if let Some(subscription) = self.font_features_subscription.take() {
            subscription.dispose();
        }
    }
}

#[ferroui_base::ferro_override]
impl ControlImpl for TextBlock {
    fn on_create_automation_peer(this: &Self) -> Ref<crate::automation::peers::AutomationPeer> {
        crate::automation::peers::TextBlockAutomationPeer::new(this).upcast()
    }
}
ferroui_base::ferro_impl_classes!(TextBlock: StyledElementImpl);

#[derive(Clone, Copy)]
struct TextBlockReactionIds {
    text: u32,
    foreground: u32,
    font_size: u32,
    font_weight: u32,
    font_style: u32,
    font_family: u32,
    font_stretch: u32,
    font_variations: u32,
    flow_direction: u32,
    letter_spacing: u32,
    font_features: u32,
    text_decorations: u32,
    text_wrapping: u32,
    text_trimming: u32,
    text_alignment: u32,
    padding: u32,
    line_height: u32,
    line_spacing: u32,
    max_lines: u32,
    text_line_bounds: u32,
    layout_rounding_placement: u32,
    inlines: u32,
}

ferroui_base::ferro_thread_local! {
    static TEXT_BLOCK_REACTION_IDS: OnceCell<TextBlockReactionIds> = const { OnceCell::new() };
}

impl TextBlockReactionIds {
    #[inline]
    fn current() -> Self {
        TEXT_BLOCK_REACTION_IDS.with(|cell| {
            *cell.get_or_init(|| Self {
                text: TextBlock::text_property().id(),
                foreground: TextBlock::foreground_property().id(),
                font_size: TextBlock::font_size_property().id(),
                font_weight: TextBlock::font_weight_property().id(),
                font_style: TextBlock::font_style_property().id(),
                font_family: TextBlock::font_family_property().id(),
                font_stretch: TextBlock::font_stretch_property().id(),
                font_variations: TextBlock::font_variations_property().id(),
                flow_direction: Visual::flow_direction_property().id(),
                letter_spacing: TextBlock::letter_spacing_property().id(),
                font_features: TextBlock::font_features_property().id(),
                text_decorations: TextBlock::text_decorations_property().id(),
                text_wrapping: TextBlock::text_wrapping_property().id(),
                text_trimming: TextBlock::text_trimming_property().id(),
                text_alignment: TextBlock::text_alignment_property().id(),
                padding: TextBlock::padding_property().id(),
                line_height: TextBlock::line_height_property().id(),
                line_spacing: TextBlock::line_spacing_property().id(),
                max_lines: TextBlock::max_lines_property().id(),
                text_line_bounds: TextBlock::text_line_bounds_property().id(),
                layout_rounding_placement: TextBlock::layout_rounding_placement_property().id(),
                inlines: TextBlock::inlines_property().id(),
            })
        })
    }
}

ferroui_base::ferro_overrides! { impl FerroObjectImpl for TextBlock {
    // What the handler below compares with: the typography properties and the names it
    // matches. A name added to the handler is added here.
    inherited_reactions: ferroui_base::InheritedReactions::to(|property| {
        (Typography::is_property(property)
            || matches!(
                property.name(),
                "FontSize"
                    | "FontWeight"
                    | "FontStyle"
                    | "FontFamily"
                    | "FontStretch"
                    | "FontVariations"
                    | "FlowDirection"
                    | "LetterSpacing"
                    | "TextDecorations"
                    | "FontFeatures"
                    | "Foreground"
                    | "Text"
                    | "TextWrapping"
                    | "TextTrimming"
                    | "TextAlignment"
                    | "Padding"
                    | "LineHeight"
                    | "LineSpacing"
                    | "MaxLines"
                    | "TextLineBounds"
                    | "LayoutRoundingPlacement"
                    | "Inlines"
                    | "DesignTextEnvironment"
            ))
        .into()
    })
    .for_every_property();

    fn constructed(this: &Self) {
        Self::parent_constructed(this);
        // The inline collection is made on first use (`inlines`), not here.
    }

    #[optimize(speed)]
    fn on_property_changed(this: &Self, change: &FerroPropertyChangedEventArgs<'_>) {
        Self::parent_on_property_changed(this, change);

        let property = change.property();
        let id = property.id();
        let ids = TextBlockReactionIds::current();

        // Dispatch by thread-local property ID with the hottest per-frame properties first
        // (`Text` and `Foreground`) instead of matching 18+ `&str` names on every change.
        if id == ids.text {
            if this.has_complex_content() && !this.clear_text_internal.get() {
                if let Some(inlines) = this.inlines() {
                    inlines.clear();
                }
            }
            this.invalidate_text_layout_for_text();
            return;
        }
        if id == ids.foreground {
            this.invalidate_text_foreground();
            return;
        }
        if id == ids.font_size
            || id == ids.font_weight
            || id == ids.font_style
            || id == ids.font_family
            || id == ids.font_stretch
            || id == ids.font_variations
            || id == ids.flow_direction
            || id == ids.letter_spacing
        {
            this.invalidate_text_layout();
            return;
        }
        if id == ids.font_features {
            this.refresh_font_features_subscription();
            this.invalidate_text_layout();
            return;
        }
        if id == ids.text_decorations {
            this.invalidate_text_layout_for_style();
            return;
        }
        if id == ids.text_wrapping
            || id == ids.text_trimming
            || id == ids.text_alignment
            || id == ids.padding
            || id == ids.line_height
            || id == ids.line_spacing
            || id == ids.max_lines
        {
            this.invalidate_text_layout_keep_cache();
            return;
        }
        if id == ids.text_line_bounds {
            this.coerce_value(Visual::clip_to_bounds_property().as_property());
            this.invalidate_text_layout_keep_cache();
            return;
        }
        if id == ids.layout_rounding_placement {
            this.invalidate_visual();
            this.invalidate_arrange();
            return;
        }
        if id == ids.inlines {
            let (old_value, new_value) = change.get_old_and_new_value::<Option<InlineCollection>>();
            this.on_inlines_changed(old_value, new_value);
            // The collection made by a first read is empty and replaces none: the text and
            // its layout are what they were. Invalidating here made a read of the property
            // (an inspector listing the properties of a text block, from a render) an
            // invalidation in the render pass.
            if !this.is_making_inlines() {
                this.invalidate_text_layout();
            }
            return;
        }
        // Cold attached properties: WinUI's Typography properties and preview DesignTextEnvironment.
        if Typography::is_property(property) || property.name() == "DesignTextEnvironment" {
            this.invalidate_text_layout();
        }
    }
} }

#[ferroui_base::ferro_override]
impl VisualImpl for TextBlock {
    /// Renders the `TextBlock` to a drawing context.
    ///
    /// This member is sealed: subclasses override `render_text_layout`.
    #[optimize(speed)]
    fn render(this: &Self, context: &mut DrawingContext) {
        this.render_core(context);

        // The mask follows what the text block draws (WinUI's
        // `CTextBlock::NotifyRenderContent`).
        if let Some(mask) = this.alpha_mask.get() {
            mask.update_if_available(this.upcast());
        }
    }

    /// The text is drawn from the padding with the layout the block has, whatever its size: a
    /// block without a background that is as tall as its text before and after draws the same.
    /// (Below the height of its text the vertical alignment moves the text.) A new layout is a
    /// new drawing, and says so where it is made: `measure_override` and `arrange_override`
    /// invalidate the visual when they make one. The classes derived from this one draw more
    /// than the text (a selection, an access key) and keep the default.
    fn resize_changes_drawing(this: &Self, old: Size, new: Size) -> bool {
        if !std::ptr::eq(this.get_type(), <TextBlock as ferroui_base::StaticType>::TYPE)
            || this.with_value(Self::background_property(), Option::is_some)
            || this.has_complex_content()
        {
            return true;
        }
        let Some(text_layout) = this.current_text_layout() else { return true };
        let text_height = text_layout.height();
        old.height < text_height || new.height < text_height
    }

    fn bypass_flow_direction_policies(_this: &Self) -> bool {
        true
    }

    #[optimize(speed)]
    fn on_attached_to_visual_tree(this: &Self, e: &VisualTreeAttachmentEventArgs) {
        Self::parent_on_attached_to_visual_tree(this, e);

        // A block out of the tree is not laid out again when the text settings of the system
        // change (#1829): the run properties it kept are made again when they no longer match.
        if crate::text_scaling::was_ever_active() {
            if let Some(properties) = this.run_properties.get() {
                let environment = DesignTextEnvironment::get(this);
                let (font_size, font_weight) = this.drawn_font_size_and_weight(environment.as_ref());
                if properties.font_rendering_em_size() != font_size || properties.typeface().weight() != font_weight {
                    this.invalidate_text_layout();
                }
            }
        }
    }

    #[optimize(speed)]
    fn on_detached_from_visual_tree(this: &Self, e: &VisualTreeAttachmentEventArgs) {
        Self::parent_on_detached_from_visual_tree(this, e);

        this.dispose_text_layout();
        // It may be long until there is a next one.
        drop(this.take_retired_text_layout());
    }
}

#[ferroui_base::ferro_override]
impl LayoutableImpl for TextBlock {
    fn on_measure_invalidated(this: &Self) {
        if this.has_text_layout() {
            ferroui_base::perf_count!(TextBlockLayoutDropsMeasureInvalidated);
        }
        this.drop_drawn_text_layout();

        Self::parent_on_measure_invalidated(this);
    }

    /// The constraints over which the layout it has is the one a measure would make (section
    /// 9.12) and its desired size the same: the widths of the layout's width hold (any width for
    /// left-aligned text that neither wraps nor trims) and the heights its lines fit when none
    /// was left out, with the padding (desktop-performance.md section 9.15).
    fn measure_hold_override(this: &Self, _constraint: Size) -> Option<ferroui_base::layout::MeasureHold> {
        if this.has_embedded_controls() || this.layout_text_alignment.get() != TextAlignment::Left {
            return None;
        }
        let text_layout = this.current_text_layout()?;
        let mut padding = this.padding();
        if this.use_layout_rounding() {
            let scale = LayoutHelper::get_layout_scale(this);
            padding = LayoutHelper::round_layout_thickness(padding, scale);
        }
        // A zero constraint is laid out apart (`keeps_text_layout_for`).
        const LEAST: f64 = 1e-6;
        let width = if text_layout.has_whole_lines() {
            (LEAST, f64::INFINITY)
        } else if Self::is_unwrapped_and_untrimmed(&text_layout) {
            // Any width its lines fit (section 9.27).
            (text_layout.width_including_trailing_whitespace().max(LEAST), f64::INFINITY)
        } else {
            let (low, high) = text_layout.width_hold()?;
            (low.max(LEAST), high)
        };
        if text_layout.is_truncated_by_height() {
            return None;
        }
        let height = (text_layout.height().max(LEAST), f64::INFINITY);
        Some(
            ferroui_base::layout::MeasureHold::new(width, height)
                .inflate(padding.left + padding.right, padding.top + padding.bottom),
        )
    }

    #[optimize(speed)]
    fn measure_override(this: &Self, available_size: Size) -> Size {
        // The layout of this measure tells whether the text is trimmed (`IsTextTrimmed`).
        let size = {
            let mut padding = this.padding();

            if this.use_layout_rounding() {
                let scale = LayoutHelper::get_layout_scale(this);
                padding = LayoutHelper::round_layout_thickness(padding, scale);
            }

            let deflated_size = available_size.deflate(padding);

            if this.constraint.get() != deflated_size {
                // Reset the text layout when the constraint is not matching.
                // Deviation (DEVIATIONS.md, Text block): unless the layout is the
                // one the new constraint would create (`keeps_text_layout_for`).
                let kept = this.keeps_text_layout_for(deflated_size);
                if !kept {
                    if this.has_text_layout() {
                        ferroui_base::perf_count!(TextBlockLayoutDropsMeasureConstraint);
                        // Lazily enable shaped-run caching once a wrapped plain TextBlock
                        // reflows to a new width, avoiding HarfBuzz re-shaping on resize/animation
                        // without allocating a TextRunCache for static TextBlocks.
                        if !this.has_complex_content()
                            && this.text_run_cache.get().is_none()
                            && this.text_wrapping() != TextWrapping::NoWrap
                        {
                            let _ = this.text_run_cache();
                        }
                    }
                    this.drop_drawn_text_layout();
                }
                this.constraint.set(deflated_size);

                // Force arrange so text will be properly aligned, unless the layout was kept and
                // left-aligned text cannot shift horizontally on a width change.
                if !kept || this.layout_text_alignment.get() != TextAlignment::Left {
                    this.invalidate_arrange();
                }
            }

            // A style sets properties of the inlines, which invalidates the block, so it is applied
            // here and not where the runs are made: a drawing makes them too.
            if this.inline_styles_left.get() {
                this.inline_styles_left.set(false);
                TextElement::apply_styles_below(this);
            }
            this.ensure_text_runs();

            if this.measure_embedded_controls(deflated_size) {
                // A line snapshots its metrics when it is formatted, so an
                // existing layout still reports the width and height the child
                // had before it was measured again.
                if this.has_text_layout() {
                    ferroui_base::perf_count!(TextBlockLayoutDropsEmbeddedControls);
                }
                this.drop_drawn_text_layout();
            }

            // This implicitly recreates the text layout with a new constraint if
            // we previously reset it.
            if !this.has_text_layout() {
                ferroui_base::perf_count!(TextBlockLayoutsCreatedByMeasure);
            }
            let text_layout = this.text_layout();

            // The text width used here is matching that the text presenter uses
            // to measure the text.
            Size::new(text_layout.width_including_trailing_whitespace(), text_layout.height()).inflate(padding)
        };
        this.update_is_text_trimmed();
        size
    }

    #[optimize(speed)]
    fn arrange_override(this: &Self, final_size: Size) -> Size {
        // An arrange at another width can lay the text out again (`IsTextTrimmed`).
        let size = {
            let mut padding = this.padding();
            let mut layout_scale = None;

            if this.use_layout_rounding() {
                let scale = LayoutHelper::get_layout_scale(this);
                padding = LayoutHelper::round_layout_thickness(padding, scale);
                layout_scale = Some(scale);
            }

            let available_size = final_size.deflate(padding);

            // Deviation (DEVIATIONS.md, Text block): the layout of the measure is
            // kept when nothing it depends on differs.
            // The reference disposes the layout here and creates it again for the
            // arranged size, reusing the shaped runs of the run cache (a layout
            // created during measure is left aligned). A layout that was created
            // for the very same constraint and alignment (and has not been
            // invalidated since) is that layout already, so it is kept: nothing
            // is laid out again when the arranged size is the measured one.
            if this.layout_text_alignment.get() != this.resolve_text_alignment(this.text_alignment()) {
                if this.has_text_layout() {
                    ferroui_base::perf_count!(TextBlockLayoutDropsArrangeAlignment);
                }
                this.drop_drawn_text_layout();
                this.constraint.set(available_size);
            } else if this.constraint.get() != available_size {
                if !this.keeps_text_layout_for(available_size) {
                    if this.has_text_layout() {
                        ferroui_base::perf_count!(TextBlockLayoutDropsArrangeConstraint);
                        if !this.has_complex_content()
                            && this.text_run_cache.get().is_none()
                            && this.text_wrapping() != TextWrapping::NoWrap
                        {
                            let _ = this.text_run_cache();
                        }
                    }
                    this.drop_drawn_text_layout();
                }
                this.constraint.set(available_size);
            }

            // This implicitly recreates the text layout with a new constraint.
            if !this.has_text_layout() {
                ferroui_base::perf_count!(TextBlockLayoutsCreatedByArrange);
            }
            let text_layout = this.text_layout();

            if this.has_complex_content() {
                // Clear visual children before complex run arrangement.
                this.visual_children().clear();

                // A FerroUI addition: the embedded controls move with the text when the height
                // layout rounding adds is above it (`LayoutRoundingPlacement`).
                let mut current_y = padding.top + this.layout_rounding_offset_of(&text_layout, padding, layout_scale);

                for text_line in text_layout.text_lines() {
                    let mut current_x = padding.left + text_line.start();

                    for run in text_line.text_runs().iter() {
                        if let Some(drawable) = run.as_drawable() {
                            if let Some(control_run) = run.downcast_ref::<EmbeddedControlRun>() {
                                let control = control_run.control();

                                // Add again to prevent clipping.
                                this.visual_children().add(control.clone().upcast());

                                let offset_y = TextLineImpl::get_baseline_offset(&**text_line, drawable);

                                control.arrange(Rect::from_position_size(
                                    Point::new(current_x, current_y + offset_y),
                                    control.desired_size(),
                                ));
                            }

                            current_x += drawable.size().width;
                        }
                    }

                    current_y += text_line.height();
                }
            }

            final_size
        };
        this.update_is_text_trimmed();
        size
    }
}

#[ferroui_base::ferro_override]
impl TextBlockImpl for TextBlock {
    #[optimize(speed)]
    fn render_core(this: &Self, context: &mut DrawingContext) {
        if let Some(background) = this.background() {
            context.fill_rectangle(&background, Rect::from_size(this.bounds().size()), 0.0);
        }

        let mut padding = this.padding();
        let mut layout_scale = None;
        if this.use_layout_rounding() {
            let scale = LayoutHelper::get_layout_scale(this);
            padding = LayoutHelper::round_layout_thickness(padding, scale);
            layout_scale = Some(scale);
        }

        let mut top = padding.top;
        let text_layout = this.text_layout_for_render();
        let text_height = text_layout.height();
        let bounds_height = this.bounds().height;

        if bounds_height < text_height {
            match this.vertical_alignment() {
                VerticalAlignment::Center => top += (bounds_height - text_height) / 2.0,
                VerticalAlignment::Bottom => top += bounds_height - text_height,
                _ => {}
            }
        }

        // A FerroUI addition (DEVIATIONS.md, Text block): with `LayoutRoundingPlacement` set to
        // `Above` the height layout rounding adds to the block goes above the text, as WinUI's
        // TextBlock puts it (docs/porting/text-rendering.md, section 6). With the default,
        // `Below`, the text starts at the top as the reference draws it.
        top += this.layout_rounding_offset_of(&text_layout, padding, layout_scale);

        this.render_text_layout(context, Point::new(padding.left, top));
    }

    fn render_text_layout(this: &Self, context: &mut DrawingContext, origin: Point) {
        if this.text_layout_foreground_dirty.get() && !this.has_complex_content() {
            let foreground = this.foreground();
            this.text_layout_for_render().draw_with_foreground(context, origin, foreground.as_ref());
        } else {
            this.text_layout().draw(context, origin);
        }
    }

    #[optimize(speed)]
    fn create_text_layout(this: &Self, text: Option<&str>) -> Rc<TextLayout> {
        let default_properties = this.default_run_properties();

        let paragraph_properties = this.paragraph_properties_for(
            if this.is_measure_valid() { this.text_alignment() } else { TextAlignment::Left },
            &default_properties,
        );

        let max_size = this.get_max_size_from_constraint();

        if !this.has_complex_content() {
            // A plain text: the layout the font manager keeps for this text with these
            // properties and this constraint, made now when there is none (a FerroUI addition,
            // docs/porting/desktop-performance.md, section 9.29).
            let text = text.unwrap_or("");
            let paragraph_properties: Rc<dyn TextParagraphProperties> = paragraph_properties;
            // Avoid eagerly allocating a `TextRunCache` for shareable plain text whose layout is
            // cached on `FontManager` (`into_shared()` discards the run cache).
            let existing_cache = this.text_run_cache.get().map(|cache| {
                cache.apply_style_change(|| (this.foreground(), this.text_decorations()));
                cache
            });
            let text_run_cache = if existing_cache.is_some() || text.len() <= 1024 {
                existing_cache
            } else {
                Some(this.text_run_cache())
            };

            let text_trimming = this.text_trimming();
            let cache_max_width = if paragraph_properties.text_wrapping() == TextWrapping::NoWrap
                && Rc::ptr_eq(&text_trimming, &<dyn TextTrimming>::none())
                && paragraph_properties.text_alignment() == TextAlignment::Left
                && paragraph_properties.flow_direction() == FlowDirection::LeftToRight
                && max_size.width > 0.0
            {
                f64::INFINITY
            } else {
                max_size.width
            };

            let text_layout = TextLayout::shared_plain_in_place(
                this.take_retired_text_layout(),
                text,
                || Rc::new(SimpleTextSource::new(this.utf16_text(text), default_properties)),
                &paragraph_properties,
                &text_trimming,
                cache_max_width,
                max_size.height,
                this.max_lines(),
                text_run_cache.clone(),
            );
            if let Some(text_run_cache) = text_run_cache.filter(|_| text_layout.is_shared()) {
                // A long text before this one leaves nothing behind with a layout that was there.
                text_run_cache.release_retired();
            }
            return text_layout;
        }

        let text_run_cache = this.text_run_cache();

        this.ensure_text_runs();

        let text_runs = this.text_runs.borrow().clone().unwrap_or_default();

        let text_source: Rc<dyn ITextSource> = Rc::new(InlinesTextSource::new(text_runs, None));

        Rc::new(TextLayout::from_text_source(
            text_source,
            paragraph_properties,
            Some(this.text_trimming()),
            max_size.width,
            max_size.height,
            this.max_lines(),
            Some(text_run_cache),
        ))
    }
}

/// The default run properties of text blocks that are kept to be shared, by the last use.
const SHARED_RUN_PROPERTIES: usize = 32;

/// The kept run properties of the thread, with the glyph typeface generation they were kept in.
struct KeptRunProperties {
    generation: u64,
    kept: Vec<Rc<dyn TextRunProperties>>,
}

struct KeptParagraphProperties {
    generation: u64,
    kept: Vec<Rc<GenericTextParagraphProperties>>,
}

ferroui_base::ferro_thread_local! {
    /// The default run properties made last that hold nothing but values: a typeface, a size and
    /// a foreground brush.
    static RUN_PROPERTIES: RefCell<KeptRunProperties> =
        const { RefCell::new(KeptRunProperties { generation: 0, kept: Vec::new() }) };

    /// Shared immutable `GenericTextParagraphProperties` across `TextBlock`s with identical
    /// run properties and paragraph settings.
    static PARAGRAPH_PROPERTIES: RefCell<KeptParagraphProperties> =
        const { RefCell::new(KeptParagraphProperties { generation: 0, kept: Vec::new() }) };
}

fn shared_paragraph_properties(
    flow_direction: FlowDirection,
    text_alignment: TextAlignment,
    default_properties: &Rc<dyn TextRunProperties>,
    text_wrapping: TextWrapping,
    line_height: f64,
    letter_spacing: f64,
    line_spacing: f64,
    text_line_bounds: TextLineBounds,
) -> Rc<GenericTextParagraphProperties> {
    let found = PARAGRAPH_PROPERTIES.try_with(|shared| {
        let mut shared = shared.borrow_mut();
        let generation = FontManager::glyph_typeface_generation();
        if shared.generation != generation {
            shared.generation = generation;
            let stale = std::mem::take(&mut shared.kept);
            drop(shared);
            drop(stale);
            return None;
        }
        let kept = &mut shared.kept;
        let index = kept.iter().position(|p| {
            Rc::ptr_eq(&p.default_text_run_properties(), default_properties)
                && p.flow_direction() == flow_direction
                && p.text_alignment() == text_alignment
                && p.text_wrapping() == text_wrapping
                && p.line_height().to_bits() == line_height.to_bits()
                && p.letter_spacing().to_bits() == letter_spacing.to_bits()
                && p.line_spacing().to_bits() == line_spacing.to_bits()
                && p.text_line_bounds() == text_line_bounds
        })?;
        let properties = kept[index].clone();
        let last = kept.len() - 1;
        if index != last {
            let entry = kept.remove(index);
            kept.push(entry);
        }
        Some(properties)
    });
    if let Ok(Some(properties)) = found {
        return properties;
    }
    let properties = GenericTextParagraphProperties::with_all(
        flow_direction,
        text_alignment,
        true,
        false,
        default_properties.clone(),
        text_wrapping,
        line_height,
        0.0,
        letter_spacing,
    );
    properties.set_line_spacing(line_spacing);
    properties.set_text_line_bounds(text_line_bounds);
    let properties = Rc::new(properties);
    let _ = PARAGRAPH_PROPERTIES.try_with(|shared| {
        let mut shared = shared.borrow_mut();
        shared.generation = FontManager::glyph_typeface_generation();
        if shared.kept.len() >= SHARED_RUN_PROPERTIES {
            let evicted = shared.kept.remove(0);
            shared.kept.push(properties.clone());
            drop(shared);
            drop(evicted);
        } else {
            shared.kept.push(properties.clone());
        }
    });
    properties
}

/// The default run properties of a text block: the ones another text block made for the same
/// typeface, size and foreground brush, where there are such, else new ones.
///
/// The text blocks of a screen give their texts a few fonts, sizes and brushes, and each made
/// an object of its own for them (docs/porting/desktop-performance.md, the run properties of
/// #811). The properties are immutable, so equal ones can be one object, which also finds its
/// glyph typeface once. Only properties that hold values are shared: a foreground is the same
/// brush (a brush can change, and the text of each block follows its own), and properties with
/// decorations or font features (collections) are made for their block alone. The last
/// [`SHARED_RUN_PROPERTIES`] are kept on the thread; a new one takes the place at the end.
///
/// Kept properties found their glyph typeface with the fonts of that time. A change of the
/// fonts (a collection added, removed or replaced, a web font face loaded or deleted, a font
/// manager disposed of) advances the glyph typeface generation, and the properties kept before
/// it are let go: a text block made again for the new fonts finds its typeface again.
fn shared_run_properties(
    typeface: Typeface,
    font_size: f64,
    text_decorations: Option<TextDecorationCollection>,
    foreground: Option<Rc<dyn IBrush>>,
    font_features: Option<FontFeatureCollection>,
    locale: Option<ferroui_base::utilities::Locale>,
) -> Rc<dyn TextRunProperties> {
    let shareable = text_decorations.is_none() && font_features.is_none();
    let same_brush = |kept: Option<&Rc<dyn IBrush>>| match (kept, foreground.as_ref()) {
        (None, None) => true,
        (Some(kept), Some(brush)) => Rc::ptr_eq(kept, brush),
        _ => false,
    };
    if shareable {
        let found = RUN_PROPERTIES.try_with(|shared| {
            let mut shared = shared.borrow_mut();
            let generation = FontManager::glyph_typeface_generation();
            if shared.generation != generation {
                shared.generation = generation;
                // Let go after the borrow ends, so that dropping them never finds it held.
                let stale = std::mem::take(&mut shared.kept);
                drop(shared);
                drop(stale);
                return None;
            }
            let kept = &mut shared.kept;
            let index = kept.iter().position(|properties| {
                properties.font_rendering_em_size() == font_size
                    && properties.culture_info() == locale.as_ref()
                    && same_brush(properties.foreground_brush())
                    && *properties.typeface() == typeface
            })?;
            // Towards the front, so that the properties in use stay.
            if index > 0 {
                kept.swap(index, index - 1);
            }
            Some(kept[index.saturating_sub(1)].clone())
        });
        if let Ok(Some(found)) = found {
            return found;
        }
    }
    let properties: Rc<dyn TextRunProperties> = Rc::new(GenericTextRunProperties::with_all(
        typeface,
        font_size,
        text_decorations,
        foreground,
        None,
        Default::default(),
        locale,
        font_features,
    ));
    if shareable {
        let _ = RUN_PROPERTIES.try_with(|shared| {
            let mut shared = shared.borrow_mut();
            let kept = &mut shared.kept;
            if kept.len() == SHARED_RUN_PROPERTIES {
                kept.pop();
            }
            kept.push(properties.clone());
        });
    }
    properties
}

/// The handle through which the inlines of a text block reach it.
struct TextBlockInlineHost(WeakRef<TextBlock>);

impl IInlineHost for TextBlockInlineHost {
    fn invalidate(&self) {
        if let Some(text_block) = self.0.upgrade() {
            // The collection a first read makes is given its host, which invalidates the host:
            // nothing of the text changed with an empty collection.
            if !text_block.is_making_inlines() {
                text_block.invalidate_text_layout();
            }
        }
    }

    fn invalidate_styles(&self) {
        // The styles that change something of the text invalidate it when they are applied.
        if let Some(text_block) = self.0.upgrade() {
            text_block.inline_styles_left.set(true);
            text_block.invalidate_measure();
        }
    }

    fn with_visual_children(&self, f: &mut dyn FnMut(&FerroList<Ref<Visual>>)) {
        if let Some(text_block) = self.0.upgrade() {
            f(text_block.visual_children());
        }
    }

    fn as_text_block(&self) -> Option<Ref<TextBlock>> {
        self.0.upgrade()
    }
}

ferroui_base::ferro_properties! { impl TextBlock, also [TextBlock::register_text_scale_factor_enabled, TextBlock::__register_properties_after_text_scale_factor_enabled] {
    ferro_property!(
        /// Defines the `Background` property.
        pub fn background_property() -> StyledProperty<Option<Rc<dyn IBrush>>> {
            Border::background_property().add_owner::<TextBlock>()
        }
    );

    ferro_property!(
        /// Defines the `Padding` property.
        pub fn padding_property() -> StyledProperty<Thickness> {
            Decorator::padding_property().add_owner::<TextBlock>()
        }
    );

    ferro_property!(
        /// Defines the `FontFamily` property.
        pub fn font_family_property() -> StyledProperty<FontFamily> {
            TextElement::font_family_property().add_owner::<TextBlock>()
        }
    );

    ferro_property!(
        /// Defines the `FontSize` property.
        pub fn font_size_property() -> StyledProperty<f64> {
            TextElement::font_size_property().add_owner::<TextBlock>()
        }
    );

    ferro_property!(
        /// Defines the `FontStyle` property.
        pub fn font_style_property() -> StyledProperty<FontStyle> {
            TextElement::font_style_property().add_owner::<TextBlock>()
        }
    );

    ferro_property!(
        /// Defines the `FontWeight` property.
        pub fn font_weight_property() -> StyledProperty<FontWeight> {
            TextElement::font_weight_property().add_owner::<TextBlock>()
        }
    );

    ferro_property!(
        /// Defines the `FontStretch` property.
        pub fn font_stretch_property() -> StyledProperty<FontStretch> {
            TextElement::font_stretch_property().add_owner::<TextBlock>()
        }
    );

    ferro_property!(
        /// Defines the `Foreground` property.
        pub fn foreground_property() -> StyledProperty<Option<Rc<dyn IBrush>>> {
            TextElement::foreground_property().add_owner::<TextBlock>()
        }
    );

    ferro_property!(
        /// Defines the `BaselineOffset` attached property.
        pub fn baseline_offset_property() -> AttachedProperty<f64> {
            FerroProperty::register_attached_with::<TextBlock, Control, _>(
                "BaselineOffset",
                StyledPropertyOptions::new(0.0).inherits(true),
            )
        }
    );

    ferro_property!(
        /// Defines the `TextLineBounds` attached property: how the box of each line is bounded
        /// above and below (a FerroUI addition after WinUI's `TextBlock.TextLineBounds`,
        /// DEVIATIONS.md, Text block). Inherited, as the other attached text properties, so that
        /// a content presenter sets it for the text of its content.
        pub fn text_line_bounds_property() -> AttachedProperty<TextLineBounds> {
            FerroProperty::register_attached_with::<TextBlock, Control, _>(
                "TextLineBounds",
                StyledPropertyOptions::new(TextLineBounds::Full).inherits(true),
            )
        }
    );

    ferro_property!(
        /// Defines the `LayoutRoundingPlacement` attached property: where a text block puts
        /// the height layout rounding adds to it (a FerroUI addition). Inherited, so that a
        /// theme sets it once on the top-level.
        pub fn layout_rounding_placement_property() -> AttachedProperty<TextLayoutRoundingPlacement> {
            FerroProperty::register_attached_with::<TextBlock, Control, _>(
                "LayoutRoundingPlacement",
                StyledPropertyOptions::new(TextLayoutRoundingPlacement::Below).inherits(true),
            )
        }
    );

    ferro_property!(
        /// Defines the `LineHeight` property.
        pub fn line_height_property() -> AttachedProperty<f64> {
            FerroProperty::register_attached_with::<TextBlock, Control, _>(
                "LineHeight",
                StyledPropertyOptions::new(f64::NAN).validate(Self::is_valid_line_height).inherits(true),
            )
        }
    );

    ferro_property!(
        /// Defines the `LineSpacing` property.
        pub fn line_spacing_property() -> AttachedProperty<f64> {
            FerroProperty::register_attached_with::<TextBlock, Control, _>(
                "LineSpacing",
                StyledPropertyOptions::new(0.0).validate(Self::is_valid_line_spacing).inherits(true),
            )
        }
    );

    ferro_property!(
        /// Defines the `LetterSpacing` property.
        pub fn letter_spacing_property() -> StyledProperty<f64> {
            TextElement::letter_spacing_property().add_owner::<TextBlock>()
        }
    );
} }

// `IsTextScaleFactorEnabled` is registered on its first use, and with the other properties of
// the class only where the build looks properties up by name (#1829, `TypeInfo::LOOKUP_BY_NAME`):
// it matters only to text scaling, which an application opts into. The properties declared
// after it are registered after it, in declaration order, as before.
impl TextBlock {
    ferroui_base::ferro_property!(for TextBlock;
        /// Defines the `IsTextScaleFactorEnabled` property: whether the text follows the text
        /// size and bold text settings of the system (WinUI's `TextBlock.IsTextScaleFactorEnabled`,
        /// [`TextElement::is_text_scale_factor_enabled_property`]). Registered on its first use,
        /// and with the class where the build looks properties up by name.
        pub fn is_text_scale_factor_enabled_property() -> StyledProperty<bool> {
            TextElement::is_text_scale_factor_enabled_property().add_owner::<TextBlock>()
        }
    );

    /// Registers `IsTextScaleFactorEnabled` with the properties of the class where the build
    /// looks properties up by name; nothing otherwise (named by the `ferro_properties!` block).
    #[inline]
    fn register_text_scale_factor_enabled() {
        if ferroui_base::TypeInfo::LOOKUP_BY_NAME {
            let _ = Self::is_text_scale_factor_enabled_property();
        }
    }
}

ferroui_base::ferro_properties! { impl TextBlock, fn __register_properties_after_text_scale_factor_enabled {
    ferro_property!(
        /// Defines the `MaxLines` property.
        pub fn max_lines_property() -> AttachedProperty<i32> {
            FerroProperty::register_attached_with::<TextBlock, Control, _>(
                "MaxLines",
                StyledPropertyOptions::new(0).validate(Self::is_valid_max_lines).inherits(true),
            )
        }
    );

    ferro_property!(
        /// Defines the `Text` property.
        pub fn text_property() -> StyledProperty<Option<String>> {
            FerroProperty::register::<TextBlock, _>("Text", None)
        }
    );

    ferro_property!(
        /// Defines the `TextAlignment` property.
        pub fn text_alignment_property() -> AttachedProperty<TextAlignment> {
            FerroProperty::register_attached_with::<TextBlock, Control, _>(
                "TextAlignment",
                StyledPropertyOptions::new(TextAlignment::Start).inherits(true),
            )
        }
    );

    ferro_property!(
        /// Defines the `TextWrapping` property.
        pub fn text_wrapping_property() -> AttachedProperty<TextWrapping> {
            FerroProperty::register_attached_with::<TextBlock, Control, _>(
                "TextWrapping",
                StyledPropertyOptions::new(TextWrapping::default()).inherits(true),
            )
        }
    );

    ferro_property!(
        /// Defines the `TextTrimming` property.
        pub fn text_trimming_property() -> AttachedProperty<Rc<dyn TextTrimming>> {
            FerroProperty::register_attached_with::<TextBlock, Control, _>(
                "TextTrimming",
                StyledPropertyOptions::new(<dyn TextTrimming>::none()).inherits(true),
            )
        }
    );

    ferro_property!(
        /// Defines the `TextDecorations` property.
        pub fn text_decorations_property() -> StyledProperty<Option<TextDecorationCollection>> {
            Inline::text_decorations_property().add_owner::<TextBlock>()
        }
    );

    ferro_property!(
        /// Defines the `FontFeatures` property.
        pub fn font_features_property() -> StyledProperty<Option<FontFeatureCollection>> {
            TextElement::font_features_property().add_owner::<TextBlock>()
        }
    );

    ferro_property!(
        /// Defines the `FontVariations` property: the values of the variation axes of a
        /// variable font ([`TextElement::font_variations_property`]).
        pub fn font_variations_property() -> StyledProperty<Option<FontVariationSettings>> {
            TextElement::font_variations_property().add_owner::<TextBlock>()
        }
    );

    ferro_property!(
        /// Defines the `IsTextTrimmed` property: whether the layout trimmed the text, read only.
        pub fn is_text_trimmed_property() -> DirectProperty<TextBlock, bool> {
            FerroProperty::register_direct::<TextBlock, _>(
                "IsTextTrimmed",
                |o| o.is_text_trimmed(),
                None,
                false,
            )
        }
    );

    ferro_property!(
        /// Defines the `Inlines` property.
        pub fn inlines_property() -> DirectProperty<TextBlock, Option<InlineCollection>> {
            FerroProperty::register_direct::<TextBlock, _>(
                "Inlines",
                |o| o.inlines(),
                Some(|o: &TextBlock, v| o.set_inlines(v)),
                None,
            )
        }
    );
} }

impl TextBlock {
    fn static_constructor() {
        // A FerroUI addition (DEVIATIONS.md, Text block): a text block clips to its bounds, as
        // the reference's, unless its lines are trimmed (`TextLineBounds`), whose ink is outside
        // their boxes by design and which WinUI draws whole.
        Visual::clip_to_bounds_property().override_metadata::<TextBlock>(
            StyledPropertyMetadata::new(Some(true)).with_coerce(|object: &FerroObject, clip: bool| {
                clip && object.get_value(Self::text_line_bounds_property()) == TextLineBounds::Full
            }),
        );

        Visual::affects_render::<TextBlock>(&[
            Self::background_property().as_property(),
            Self::foreground_property().as_property(),
        ]);
    }

    ferroui_base::ferro_construct!(TextBlock {
        base: Control::construct(),
        text_layout: OptionCell::new(),
        run_properties: OptionCell::new(),
        paragraph_properties: OptionCell::new(),
        text_run_cache: OptionCell::new(),
        constraint: Cell::new(Size::new(f64::NAN, f64::NAN)),
        text_runs: RefCell::new(None),
        text_runs_embed_controls: Cell::new(true),
        inlines: RefCell::new(None),
        inlines_made: Cell::new(InlinesMade::No),
        inline_styles_left: Cell::new(false),
        inlines_invalidated: OptionCell::new(),
        inline_host: OnceCell::new(),
        clear_text_internal: Cell::new(false),
        layout_text_alignment: Cell::new(TextAlignment::Left),
        utf16_text: Utf16TextCache::new(),
        alpha_mask: OnceCell::new(),
        font_features_subscription: OptionCell::new(),
        is_text_trimmed: Cell::new(false),
        text_layout_foreground_dirty: Cell::new(false),
        text_layout_retired: Cell::new(false),
    });

    /// Deviation (DEVIATIONS.md, Text block): upstream does not lay the text out again
    /// when the `FontFeatures` collection it has changes; the text block follows it.
    fn refresh_font_features_subscription(&self) {
        let previous = self.font_features_subscription.take();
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
        self.font_features_subscription.set(subscription.map(Box::new));
    }

    /// Baseline of the current measured text, without creating a layout or
    /// invoking its formatter. Embedded rich objects use the rendered origin,
    /// including padding and the existing layout-rounding placement policy.
    pub(crate) fn cached_text_baseline(&self) -> Option<f64> {
        let layout = self.current_text_layout()?;
        let mut padding = self.padding();
        let mut scale = None;
        if self.use_layout_rounding() {
            let value = LayoutHelper::get_layout_scale(self);
            padding = LayoutHelper::round_layout_thickness(padding, value);
            scale = Some(value);
        }
        Some(padding.top + self.layout_rounding_offset_of(&layout, padding, scale) + layout.baseline())
    }

    /// `TextBlock.GetAlphaMask`: a composition brush that shows the alpha of
    /// the text block (its text, and its background when it has one), for
    /// the `Mask` of a
    /// [`DropShadow`](ferroui_base::rendering::composition::DropShadow) or
    /// another composition effect. The same brush is returned on every call;
    /// it follows the text block as it is drawn again (its text, font, size
    /// and visibility). `None` when no compositor is available.
    ///
    /// See [`AlphaMask`](ferroui_base::rendering::composition::AlphaMask) for
    /// how the mask is drawn.
    pub fn get_alpha_mask(&self) -> Option<Rc<ferroui_base::rendering::composition::CompositionBrush>> {
        self.alpha_mask
            .get_or_init(|| Box::new(ferroui_base::rendering::composition::AlphaMask::new()))
            .get(self.upcast())
    }

    ferroui_base::ferro_routed_event!(
        /// Defines the `IsTextTrimmedChanged` routed event, raised on the text block when
        /// [`is_text_trimmed`](Self::is_text_trimmed) changes.
        pub fn is_text_trimmed_changed_event() -> RoutedEvent<IsTextTrimmedChangedEventArgs> {
            RoutedEvent::register::<TextBlock, _>("IsTextTrimmedChanged", RoutingStrategies::DIRECT)
        }
    );

    /// Whether the text does not fit and the layout trimmed it (WinUI's `IsTextTrimmed`): a line
    /// was collapsed by [`text_trimming`](Self::text_trimming). Without trimming the text is
    /// clipped, and this is false.
    pub fn is_text_trimmed(&self) -> bool {
        self.is_text_trimmed.get()
    }

    /// Takes the state of the layout of the last measure or arrange. The common case, nothing
    /// changed, is a comparison: the change and the event happen only when the state flips.
    fn update_is_text_trimmed(&self) {
        let trimmed = self.current_text_layout().is_some_and(|layout| layout.has_collapsed_lines());
        if trimmed == self.is_text_trimmed.get() {
            return;
        }
        self.set_and_raise_cell(Self::is_text_trimmed_property(), &self.is_text_trimmed, trimmed);
        self.raise_event(&IsTextTrimmedChangedEventArgs::new());
    }

    /// Initializes a new instance of the `TextBlock` class.
    #[optimize(speed)]
    pub fn new() -> Ref<Self> {
        ferroui_base::instantiate!(Self::construct())
    }

    /// The `TextLayout` used to render the text.
    ///
    /// The layout is cached until a property it depends on, the measure of
    /// the control or its constraint changes.
    #[optimize(speed)]
    pub fn text_layout(&self) -> Rc<TextLayout> {
        if self.text_layout_foreground_dirty.replace(false) {
            self.set_text_layout(None);
        }
        if let Some(text_layout) = self.current_text_layout() {
            return text_layout;
        }

        // The alignment `create_text_layout` uses: text is left aligned
        // until the control has been measured.
        let text_alignment = if self.is_measure_valid() { self.text_alignment() } else { TextAlignment::Left };
        self.layout_text_alignment.set(self.resolve_text_alignment(text_alignment));

        let text_layout = self.create_text_layout_core();
        self.set_text_layout(Some(text_layout.clone()));
        text_layout
    }

    /// Returns the cached `TextLayout` for rendering even when only `Foreground` changed, so
    /// color-only theme switches draw with the new foreground brush without rebuilding or
    /// re-shaping the layout.
    #[optimize(speed)]
    fn text_layout_for_render(&self) -> Rc<TextLayout> {
        if let Some(text_layout) = self.current_text_layout() {
            return text_layout;
        }
        self.text_layout()
    }

    /// The physical alignment of a logical one for the flow direction of the
    /// control.
    fn resolve_text_alignment(&self, text_alignment: TextAlignment) -> TextAlignment {
        let left_to_right = self.flow_direction() == FlowDirection::LeftToRight;

        match text_alignment {
            TextAlignment::Start if left_to_right => TextAlignment::Left,
            TextAlignment::Start => TextAlignment::Right,
            TextAlignment::End if left_to_right => TextAlignment::Right,
            TextAlignment::End => TextAlignment::Left,
            other => other,
        }
    }

    #[optimize(speed)]
    fn create_text_layout_core(&self) -> Rc<TextLayout> {
        // A layout can be created outside of a measure pass - a render pass
        // that runs before a queued measure, or a read of this property - so
        // it cannot rely on the measure pass having brought the complex
        // content up to date.
        self.ensure_text_runs();

        // A block whose measure is invalid at render time is one layout cannot reach, such as
        // one under a hidden ancestor. Measuring its embedded controls here would apply their
        // templates inside the render pass, which must not attach visuals. The pending measure
        // pass measures them once the block becomes reachable.
        if self.is_measure_valid() {
            self.measure_embedded_controls(self.get_max_size_from_constraint());
        }

        // The text block itself changes no text while it makes the layout of its text, so it reads the
        // text where it is; what a derived class or an inline does is not known.
        if std::ptr::eq(self.get_type(), <TextBlock as ferroui_base::StaticType>::TYPE) && !self.has_complex_content() {
            return self.with_value(Self::text_property(), |text| self.create_text_layout(text.as_deref()));
        }
        let text = self.text();
        self.create_text_layout(text.as_deref())
    }

    /// The padding to place around the `Text`.
    pub fn padding(&self) -> Thickness {
        self.get_value(Self::padding_property())
    }

    pub fn set_padding(&self, value: Thickness) {
        self.set_value(Self::padding_property(), value)
    }

    /// A brush used to paint the control's background.
    pub fn background(&self) -> Option<Rc<dyn IBrush>> {
        self.get_value(Self::background_property())
    }

    pub fn set_background(&self, value: Option<Rc<dyn IBrush>>) {
        self.set_value(Self::background_property(), value)
    }

    /// The text.
    pub fn text(&self) -> Option<String> {
        self.get_value(Self::text_property())
    }

    pub fn set_text(&self, value: Option<&str>) {
        self.set_local_option_str(Self::text_property(), value)
    }

    /// The font family used to draw the control's text.
    pub fn font_family(&self) -> FontFamily {
        self.get_value(Self::font_family_property())
    }

    pub fn set_font_family(&self, value: FontFamily) {
        self.set_value(Self::font_family_property(), value)
    }

    /// The size of the control's text in points.
    pub fn font_size(&self) -> f64 {
        self.get_value(Self::font_size_property())
    }

    // A call of its own, as it was: inlined into a caller, the caller kept the text block it had
    // just made on another place of its stack and copied it over (pinned: the inlining shifted
    // with unrelated changes of the property store, #986).
    #[inline(never)]
    pub fn set_font_size(&self, value: f64) {
        self.set_value(Self::font_size_property(), value)
    }

    /// The font style used to draw the control's text.
    pub fn font_style(&self) -> FontStyle {
        self.get_value(Self::font_style_property())
    }

    pub fn set_font_style(&self, value: FontStyle) {
        self.set_value(Self::font_style_property(), value)
    }

    /// The font weight used to draw the control's text.
    pub fn font_weight(&self) -> FontWeight {
        self.get_value(Self::font_weight_property())
    }

    pub fn set_font_weight(&self, value: FontWeight) {
        self.set_value(Self::font_weight_property(), value)
    }

    /// The font stretch used to draw the control's text.
    pub fn font_stretch(&self) -> FontStretch {
        self.get_value(Self::font_stretch_property())
    }

    pub fn set_font_stretch(&self, value: FontStretch) {
        self.set_value(Self::font_stretch_property(), value)
    }

    /// The brush used to draw the control's text and other foreground
    /// elements.
    pub fn foreground(&self) -> Option<Rc<dyn IBrush>> {
        self.get_value(Self::foreground_property())
    }

    pub fn set_foreground(&self, value: Option<Rc<dyn IBrush>>) {
        self.set_value(Self::foreground_property(), value)
    }

    /// The height of each line of content.
    pub fn line_height(&self) -> f64 {
        self.get_value(Self::line_height_property())
    }

    pub fn set_line_height(&self, value: f64) {
        self.set_value(Self::line_height_property(), value)
    }

    /// The extra distance between each line of content.
    pub fn line_spacing(&self) -> f64 {
        self.get_value(Self::line_spacing_property())
    }

    pub fn set_line_spacing(&self, value: f64) {
        self.set_value(Self::line_spacing_property(), value)
    }

    /// The letter spacing.
    pub fn letter_spacing(&self) -> f64 {
        self.get_value(Self::letter_spacing_property())
    }

    pub fn set_letter_spacing(&self, value: f64) {
        self.set_value(Self::letter_spacing_property(), value)
    }

    /// Whether the text follows the text size and bold text settings of the system (WinUI's
    /// `IsTextScaleFactorEnabled`): `true` by default, inherited.
    pub fn is_text_scale_factor_enabled(&self) -> bool {
        self.get_value(Self::is_text_scale_factor_enabled_property())
    }

    /// Sets whether the text follows the text size and bold text settings of the system.
    pub fn set_is_text_scale_factor_enabled(&self, value: bool) {
        self.set_value(Self::is_text_scale_factor_enabled_property(), value)
    }

    /// The maximum number of text lines.
    pub fn max_lines(&self) -> i32 {
        self.get_value(Self::max_lines_property())
    }

    pub fn set_max_lines(&self, value: i32) {
        self.set_value(Self::max_lines_property(), value)
    }

    /// The control's text wrapping mode.
    pub fn text_wrapping(&self) -> TextWrapping {
        self.get_value(Self::text_wrapping_property())
    }

    pub fn set_text_wrapping(&self, value: TextWrapping) {
        self.set_value(Self::text_wrapping_property(), value)
    }

    /// The control's text trimming mode.
    pub fn text_trimming(&self) -> Rc<dyn TextTrimming> {
        self.get_value(Self::text_trimming_property())
    }

    pub fn set_text_trimming(&self, value: Rc<dyn TextTrimming>) {
        self.set_value(Self::text_trimming_property(), value)
    }

    /// The text alignment.
    pub fn text_alignment(&self) -> TextAlignment {
        self.get_value(Self::text_alignment_property())
    }

    pub fn set_text_alignment(&self, value: TextAlignment) {
        self.set_value(Self::text_alignment_property(), value)
    }

    /// The text decorations.
    pub fn text_decorations(&self) -> Option<TextDecorationCollection> {
        self.get_value(Self::text_decorations_property())
    }

    pub fn set_text_decorations(&self, value: Option<TextDecorationCollection>) {
        self.set_value(Self::text_decorations_property(), value)
    }

    /// The font features.
    pub fn font_features(&self) -> Option<FontFeatureCollection> {
        self.get_value(Self::font_features_property())
    }

    pub fn set_font_features(&self, value: Option<FontFeatureCollection>) {
        self.set_value(Self::font_features_property(), value)
    }

    /// The values of the variation axes of a variable font.
    pub fn font_variations(&self) -> Option<FontVariationSettings> {
        self.get_value(Self::font_variations_property())
    }

    pub fn set_font_variations(&self, value: Option<FontVariationSettings>) {
        self.set_value(Self::font_variations_property(), value)
    }

    /// The inlines.
    pub fn inlines(&self) -> Option<InlineCollection> {
        if self.inlines_made.get() == InlinesMade::No {
            // Made on first use and set as upstream's constructor sets it: the change it raises
            // connects the collection (here and in derived controls).
            self.inlines_made.set(InlinesMade::Now);
            // A guard ends that: a handler of the change may panic in a test.
            struct Made<'a>(&'a Cell<InlinesMade>);
            impl Drop for Made<'_> {
                fn drop(&mut self) {
                    self.0.set(InlinesMade::Yes);
                }
            }
            let _made = Made(&self.inlines_made);
            self.set_and_raise(Self::inlines_property(), &self.inlines, Some(InlineCollection::new()));
        }
        self.inlines.borrow().clone()
    }

    /// The inlines, `None` where nobody asked for them yet: nothing is made.
    #[cfg(feature = "language-binding")]
    pub(crate) fn known_inlines(&self) -> Option<InlineCollection> {
        self.inlines.borrow().clone()
    }

    /// Whether the change of `Inlines` being raised is the collection made on first use: no
    /// content changed, and a handler has nothing to lay out or draw again for it.
    pub(crate) fn is_making_inlines(&self) -> bool {
        self.inlines_made.get() == InlinesMade::Now
    }

    pub fn set_inlines(&self, value: Option<InlineCollection>) {
        if self.inlines_made.get() == InlinesMade::No {
            // The collection a getter would make is replaced: it is the old value.
            self.inlines();
        }
        self.set_and_raise(Self::inlines_property(), &self.inlines, value);
    }

    /// Whether the text block displays inlines rather than its `Text`.
    pub fn has_complex_content(&self) -> bool {
        self.inlines.borrow().as_ref().is_some_and(|inlines| inlines.count() > 0)
    }

    /// The constraint of the text layout as a maximum size: an unset
    /// constraint is zero.
    pub fn get_max_size_from_constraint(&self) -> Size {
        let constraint = self.constraint.get();
        let max_width = if constraint.width.is_nan() { 0.0 } else { constraint.width };
        let max_height = if constraint.height.is_nan() { 0.0 } else { constraint.height };
        Size::new(max_width, max_height)
    }

    /// The constraint the text layout is created for.
    pub fn constraint(&self) -> Size {
        self.constraint.get()
    }

    /// The text runs of the inlines, when they have been built.
    pub fn text_runs(&self) -> Option<Rc<Vec<Rc<dyn TextRun>>>> {
        self.text_runs.borrow().clone()
    }

    /// The baseline offset.
    pub fn baseline_offset(&self) -> f64 {
        self.get_value(Self::baseline_offset_property())
    }

    pub fn set_baseline_offset(&self, value: f64) {
        self.set_value(Self::baseline_offset_property(), value)
    }

    /// Reads the attached `BaselineOffset` property from the given control.
    pub fn get_baseline_offset(control: &Control) -> f64 {
        control.get_value(Self::baseline_offset_property())
    }

    /// Writes the attached `BaselineOffset` property to the given control.
    pub fn set_baseline_offset_on(control: &Control, value: f64) {
        control.set_value(Self::baseline_offset_property(), value)
    }

    /// How the box of each line is bounded: by the ascent and the descent of the font (the
    /// default), or trimmed to the cap height above the baseline, to the baseline below it, or
    /// both. A FerroUI addition after WinUI's `TextLineBounds`.
    pub fn text_line_bounds(&self) -> TextLineBounds {
        self.get_value(Self::text_line_bounds_property())
    }

    pub fn set_text_line_bounds(&self, value: TextLineBounds) {
        self.set_value(Self::text_line_bounds_property(), value)
    }

    /// Reads the attached `TextLineBounds` property from the given control.
    pub fn get_text_line_bounds(control: &Control) -> TextLineBounds {
        control.get_value(Self::text_line_bounds_property())
    }

    /// Writes the attached `TextLineBounds` property to the given control.
    pub fn set_text_line_bounds_on(control: &Control, value: TextLineBounds) {
        control.set_value(Self::text_line_bounds_property(), value)
    }

    /// Where the text block puts the height layout rounding adds to it: below its text (the
    /// default, as the reference) or above it (as WinUI). A FerroUI addition.
    pub fn layout_rounding_placement(&self) -> TextLayoutRoundingPlacement {
        self.get_value(Self::layout_rounding_placement_property())
    }

    pub fn set_layout_rounding_placement(&self, value: TextLayoutRoundingPlacement) {
        self.set_value(Self::layout_rounding_placement_property(), value)
    }

    /// Reads the attached `LayoutRoundingPlacement` property from the given control.
    pub fn get_layout_rounding_placement(control: &Control) -> TextLayoutRoundingPlacement {
        control.get_value(Self::layout_rounding_placement_property())
    }

    /// Writes the attached `LayoutRoundingPlacement` property to the given control.
    pub fn set_layout_rounding_placement_on(control: &Control, value: TextLayoutRoundingPlacement) {
        control.set_value(Self::layout_rounding_placement_property(), value)
    }

    /// How far down the text is drawn from the top of the content (the top padding) because
    /// layout rounding added height to the block: the height of the text and the vertical
    /// padding rounded up to whole device pixels, minus that height, when
    /// [`layout_rounding_placement`](Self::layout_rounding_placement) is
    /// [`Above`](TextLayoutRoundingPlacement::Above) and the block uses layout rounding; zero
    /// otherwise. Rendering, hit testing and the access key underline add it to the top padding
    /// (WinUI's `CTextBlock::GetContentRenderingOffset`). A FerroUI addition.
    pub fn layout_rounding_offset(&self) -> f64 {
        if !self.use_layout_rounding() {
            return 0.0;
        }
        let scale = LayoutHelper::get_layout_scale(self);
        let padding = LayoutHelper::round_layout_thickness(self.padding(), scale);
        self.layout_rounding_offset_of(&self.text_layout(), padding, Some(scale))
    }

    /// The offset of [`layout_rounding_offset`](Self::layout_rounding_offset) for a text layout,
    /// the rounded padding and the layout scale (`None` without layout rounding).
    fn layout_rounding_offset_of(&self, text_layout: &TextLayout, padding: Thickness, layout_scale: Option<f64>) -> f64 {
        let Some(scale) = layout_scale else {
            return 0.0;
        };
        let placement = self.layout_rounding_placement();
        if placement == TextLayoutRoundingPlacement::Below {
            return 0.0;
        }
        placement.offset(text_layout.height() + padding.top + padding.bottom, scale)
    }

    /// Reads the attached `TextAlignment` property from the given control.
    pub fn get_text_alignment(control: &Control) -> TextAlignment {
        control.get_value(Self::text_alignment_property())
    }

    /// Writes the attached `TextAlignment` property to the given control.
    pub fn set_text_alignment_on(control: &Control, alignment: TextAlignment) {
        control.set_value(Self::text_alignment_property(), alignment)
    }

    /// Reads the attached `TextWrapping` property from the given control.
    pub fn get_text_wrapping(control: &Control) -> TextWrapping {
        control.get_value(Self::text_wrapping_property())
    }

    /// Writes the attached `TextWrapping` property to the given control.
    pub fn set_text_wrapping_on(control: &Control, wrapping: TextWrapping) {
        control.set_value(Self::text_wrapping_property(), wrapping)
    }

    /// Reads the attached `TextTrimming` property from the given control.
    pub fn get_text_trimming(control: &Control) -> Rc<dyn TextTrimming> {
        control.get_value(Self::text_trimming_property())
    }

    /// Writes the attached `TextTrimming` property to the given control.
    pub fn set_text_trimming_on(control: &Control, trimming: Rc<dyn TextTrimming>) {
        control.set_value(Self::text_trimming_property(), trimming)
    }

    /// Reads the attached `LineHeight` property from the given control.
    pub fn get_line_height(control: &Control) -> f64 {
        control.get_value(Self::line_height_property())
    }

    /// Writes the attached `LineHeight` property to the given control.
    pub fn set_line_height_on(control: &Control, height: f64) {
        control.set_value(Self::line_height_property(), height)
    }

    /// Reads the attached `LetterSpacing` property from the given control.
    pub fn get_letter_spacing(control: &Control) -> f64 {
        control.get_value(Self::letter_spacing_property())
    }

    /// Writes the attached `LetterSpacing` property to the given control.
    pub fn set_letter_spacing_on(control: &Control, letter_spacing: f64) {
        control.set_value(Self::letter_spacing_property(), letter_spacing)
    }

    /// Reads the attached `MaxLines` property from the given control.
    pub fn get_max_lines(control: &Control) -> i32 {
        control.get_value(Self::max_lines_property())
    }

    /// Writes the attached `MaxLines` property to the given control.
    pub fn set_max_lines_on(control: &Control, max_lines: i32) {
        control.set_value(Self::max_lines_property(), max_lines)
    }

    /// Clears the text without clearing the inlines.
    pub(crate) fn clear_text_internal(&self) {
        struct Reset<'a>(&'a Cell<bool>);

        impl Drop for Reset<'_> {
            fn drop(&mut self) {
                self.0.set(false);
            }
        }

        self.clear_text_internal.set(true);
        let _reset = Reset(&self.clear_text_internal);
        self.set_current_value(Self::text_property(), None);
    }

    /// The run cache of the layouts of the block, made with the first layout: the shaped runs of
    /// its text are kept between layouts at other widths and dropped when what they were shaped
    /// from changes (`invalidate_text_layout`). A new foreground or new decorations reach the runs
    /// here, when a layout takes them (`invalidate_text_layout_for_style`).
    pub(crate) fn text_run_cache(&self) -> Rc<TextRunCache> {
        match self.text_run_cache.get() {
            Some(text_run_cache) => {
                text_run_cache.apply_style_change(|| (self.foreground(), self.text_decorations()));
                text_run_cache
            }
            None => {
                let text_run_cache = Rc::new(TextRunCache::new());
                self.text_run_cache.set(Some(text_run_cache.clone()));
                text_run_cache
            }
        }
    }

    /// The default run properties of the layouts: the ones kept since a property they are made of
    /// last changed, else new ones.
    pub(crate) fn default_run_properties(&self) -> Rc<dyn TextRunProperties> {
        if let Some(properties) = self.run_properties.get() {
            return properties;
        }
        let environment = DesignTextEnvironment::get(self);
        let (font_size, font_weight) = self.drawn_font_size_and_weight(environment.as_ref());
        let typeface = Typeface::with_style(self.font_family(), self.font_style(), font_weight, self.font_stretch());
        let typeface = crate::documents::TextElement::with_font_variations_of(typeface, self);
        let properties = shared_run_properties(
            typeface,
            font_size,
            self.text_decorations(),
            self.foreground(),
            Typography::effective_font_features(self),
            environment.as_ref().and_then(DesignTextEnvironment::locale).cloned(),
        );
        self.run_properties.set(Some(properties.clone()));
        properties
    }

    /// The font size and weight the text is drawn with: the scale of a design preview first, then
    /// the text size and bold text settings of the system (#1829).
    fn drawn_font_size_and_weight(&self, environment: Option<&DesignTextEnvironment>) -> (f64, FontWeight) {
        let size = self.font_size();
        let size = environment.map_or(size, |settings| settings.scale_font(size));
        crate::text_scaling::apply(self, size, self.font_weight())
    }

    /// The paragraph properties of a layout with `text_alignment`: the ones kept since a property
    /// they are made of last changed, else new ones.
    fn paragraph_properties_for(
        &self,
        text_alignment: TextAlignment,
        default_properties: &Rc<dyn TextRunProperties>,
    ) -> Rc<GenericTextParagraphProperties> {
        if let Some((alignment, properties)) = self.paragraph_properties.get().as_ref() {
            if *alignment == text_alignment {
                return properties.clone();
            }
        }
        let properties = shared_paragraph_properties(
            self.flow_direction(),
            text_alignment,
            default_properties,
            self.text_wrapping(),
            self.line_height(),
            self.letter_spacing(),
            self.line_spacing(),
            self.text_line_bounds(),
        );
        self.paragraph_properties.set(Some((text_alignment, properties.clone())));
        properties
    }

    /// Invalidates the text layout and the shaped runs it was built from.
    #[optimize(speed)]
    pub fn invalidate_text_layout(&self) {
        self.run_properties.set(None);
        self.paragraph_properties.set(None);
        if let Some(text_run_cache) = self.text_run_cache.get().as_ref() {
            text_run_cache.invalidate();
        }
        *self.text_runs.borrow_mut() = None;
        self.text_runs_embed_controls.set(true);
        if self.has_text_layout() {
            ferroui_base::perf_count!(TextBlockLayoutDropsShaping);
        }
        self.dispose_text_layout();
        self.invalidate_visual();
        self.invalidate_measure();
    }

    /// Repaints a plain `TextBlock` for a new `Foreground` brush without dropping its shaped
    /// `TextLayout` or invalidating layout measurement.
    fn invalidate_text_foreground(&self) {
        if self.has_complex_content() {
            self.invalidate_text_layout();
            return;
        }
        self.run_properties.set(None);
        self.paragraph_properties.set(None);
        if let Some(text_run_cache) = self.text_run_cache.get().as_ref() {
            text_run_cache.restyle_later();
        }
        if self.has_text_layout() {
            self.text_layout_foreground_dirty.set(true);
        }
    }

    /// Invalidates the text layout for a new foreground or new decorations, which do not change
    /// the shaping of a plain text: its shaped runs are kept with the new style (step 4 of
    /// docs/porting/text-layout-performance.md). The runs of inlines have styles of their own.
    #[optimize(speed)]
    fn invalidate_text_layout_for_style(&self) {
        if self.has_complex_content() {
            self.invalidate_text_layout();
            return;
        }
        self.run_properties.set(None);
        self.paragraph_properties.set(None);
        // The runs get the new style when a layout takes them (`text_run_cache`): a change of the
        // font that comes with this one (a move to another parent) drops them unstyled.
        if let Some(text_run_cache) = self.text_run_cache.get().as_ref() {
            text_run_cache.restyle_later();
        }
        *self.text_runs.borrow_mut() = None;
        self.text_runs_embed_controls.set(true);
        if self.has_text_layout() {
            ferroui_base::perf_count!(TextBlockLayoutDropsParagraph);
        }
        self.dispose_text_layout();
        self.invalidate_visual();
        self.invalidate_measure();
    }

    /// Invalidates the text layout and the shaped runs it was built from, for a new text: the
    /// run properties and the paragraph properties, which are not made of the text, are kept
    /// (a FerroUI addition, docs/porting/desktop-performance.md, section 9.29).
    #[optimize(speed)]
    fn invalidate_text_layout_for_text(&self) {
        // The shapings of a long text are kept for the new one: an edit shapes again only what it
        // changed (step 7 of docs/porting/text-layout-performance.md).
        if let Some(text_run_cache) = self.text_run_cache.get().as_ref() {
            text_run_cache.retire();
        }
        *self.text_runs.borrow_mut() = None;
        self.text_runs_embed_controls.set(true);
        if self.has_text_layout() {
            ferroui_base::perf_count!(TextBlockLayoutDropsShaping);
        }
        self.dispose_text_layout();
        self.invalidate_visual();
        self.invalidate_measure();
    }

    #[optimize(speed)]
    fn invalidate_text_layout_keep_cache(&self) {
        self.paragraph_properties.set(None);
        if self.has_text_layout() {
            ferroui_base::perf_count!(TextBlockLayoutDropsParagraph);
        }
        self.dispose_text_layout();
        self.invalidate_visual();
        self.invalidate_measure();
    }

    pub(crate) fn has_text_layout(&self) -> bool {
        self.text_layout.is_some() && !self.text_layout_retired.get()
    }

    /// The layout the block has.
    fn current_text_layout(&self) -> Option<Rc<TextLayout>> {
        if self.text_layout_retired.get() {
            None
        } else {
            self.text_layout.get()
        }
    }

    #[cfg(test)]
    pub(crate) fn keeps_retired_text_layout(&self) -> bool {
        self.text_layout_retired.get()
    }

    fn set_text_layout(&self, text_layout: Option<Rc<TextLayout>>) {
        self.text_layout_retired.set(false);
        self.text_layout.set(text_layout);
    }

    /// The layout the block let go of last, to write the next one in its place.
    fn take_retired_text_layout(&self) -> Option<Rc<TextLayout>> {
        if self.text_layout_retired.replace(false) {
            self.text_layout.take()
        } else {
            None
        }
    }

    /// Lets go of the layout the block has, which layout makes again, and says that the block
    /// draws something else: a new layout is a new drawing whether the size of the block
    /// changes or not (`resize_changes_drawing`). A block that has no layout says nothing:
    /// what let its layout go said so (a text or a font that changed invalidates the visual
    /// itself), or the block was never drawn.
    fn drop_drawn_text_layout(&self) {
        if self.has_text_layout() {
            self.dispose_text_layout();
            self.invalidate_visual();
        }
    }

    /// Whether the current text layout is the one a layout created for
    /// `constraint` would be, so a new constraint need not dispose it.
    ///
    /// A FerroUI addition (DEVIATIONS.md, Text block). The lines of a left
    /// aligned layout that neither wraps nor trims do not depend on its width:
    /// a line is the whole paragraph and starts at zero. Its height decides
    /// which lines are kept (a line that ends below the maximum height is
    /// dropped), so the layout is kept for a height between its own and the
    /// one it was created for, or for any height it fits when it was created
    /// without a maximum height.
    fn keeps_text_layout_for(&self, constraint: Size) -> bool {
        let Some(text_layout) = self.current_text_layout() else {
            return false;
        };

        let left = self.layout_text_alignment.get() == TextAlignment::Left;
        // The layout says what it was made with: a change of the properties lets it go.
        let whole_lines = left && text_layout.has_whole_lines();
        // Inlines without a control among them are laid out as a text is (section 9.27).
        !self.has_embedded_controls()
            && Self::holds_layout_for(&text_layout, self.constraint.get(), constraint, left, whole_lines, || {
                Self::is_unwrapped_and_untrimmed(&text_layout)
            })
    }

    /// Whether `text_layout`, created for the constraint `created_for`, is the one a layout
    /// created for `constraint` would be. `left`: its lines start at the left edge;
    /// `whole_lines`: they do and are the whole paragraphs, neither wrapped nor trimmed at any
    /// width; `untrimmed` tells whether they are at the width it was created for.
    ///
    /// The lines are the ones of a layout created for the new width in these cases (FerroUI
    /// deviation, desktop-performance.md, section 9.7):
    /// - a left-aligned layout that neither wraps nor trims has the same lines at any width;
    /// - every layout has its own lines at the width it was created for;
    /// - a left-aligned layout whose lines all fit the new width has the same lines when the
    ///   new width is not larger (wrapping and trimming are greedy: each line already ends at
    ///   the furthest point that fits the larger width, and that point still fits) or when it
    ///   was created without a width (no line was wrapped or trimmed for width);
    /// - a left-aligned layout has the same lines at any width inside its width hold (section
    ///   9.12): every line still fits, and no line can take the next line's first word;
    /// - a left-aligned layout that does not wrap and has no trimmed line has the same lines at
    ///   any width they fit (section 9.27).
    pub(crate) fn holds_layout_for(
        text_layout: &TextLayout,
        created_for: Size,
        constraint: Size,
        left: bool,
        whole_lines: bool,
        untrimmed: impl FnOnce() -> bool,
    ) -> bool {
        let same_lines = whole_lines
            || constraint.width == created_for.width
            || (left
                && text_layout.width_including_trailing_whitespace() <= constraint.width
                && (constraint.width <= created_for.width || created_for.width == f64::INFINITY))
            || (left && text_layout.holds_width(constraint.width))
            || (left && text_layout.width_including_trailing_whitespace() <= constraint.width && untrimmed());
        if !same_lines
            || created_for.width.is_nan()
            || created_for.height.is_nan()
            || MathUtilities::is_zero(created_for.width)
            || MathUtilities::is_zero(created_for.height)
            || MathUtilities::is_zero(constraint.width)
            || MathUtilities::is_zero(constraint.height)
            || constraint.width.is_nan()
            || constraint.height.is_nan()
        {
            return false;
        }

        let height = text_layout.height();

        if MathUtilities::greater_than(height, constraint.height) {
            return false;
        }

        // A layout that left no line out for height has the lines of a layout made for any height
        // its lines fit (section 9.12): a grid measures a cell of an auto row at an infinite
        // height and then at the row's height, and the layout of the first is kept for the second
        // and the next frame's first. One that left lines out keeps them out for a smaller height.
        created_for.height == f64::INFINITY
            || constraint.height <= created_for.height
            || !text_layout.is_truncated_by_height()
    }

    fn dispose_text_layout(&self) {
        self.text_layout_foreground_dirty.set(false);
        if self.text_layout_retired.get() {
            return;
        }
        let text_layout = self.text_layout.take();
        if let Some(text_layout) = text_layout {
            text_layout.dispose();
            if TextLayout::is_replaceable(&text_layout) {
                self.text_layout_retired.set(true);
                self.text_layout.set(Some(text_layout));
            }
        }
    }

    /// Builds the text runs of the inlines, unless they are up to date.
    pub fn ensure_text_runs(&self) {
        if self.text_runs.borrow().is_some() || !self.has_complex_content() {
            return;
        }

        let mut text_runs: Vec<Rc<dyn TextRun>> = Vec::new();

        if let Some(inlines) = self.inlines() {
            for inline in inlines.snapshot().iter() {
                inline.build_text_run(&mut text_runs);
            }
        }

        self.text_runs_embed_controls
            .set(text_runs.iter().any(|run| run.downcast_ref::<EmbeddedControlRun>().is_some()));
        *self.text_runs.borrow_mut() = Some(Rc::new(text_runs));
    }

    /// Whether the inlines have a control among them, or may have (their text runs are not
    /// built). The layout of inlines without one depends on the constraint the way the layout
    /// of a text does (desktop-performance.md section 9.27).
    fn has_embedded_controls(&self) -> bool {
        self.has_complex_content() && (self.text_runs_embed_controls.get() || self.text_runs.borrow().is_none())
    }

    /// Whether the layout is of text that does not wrap and no line of it was trimmed: it has
    /// the same lines at any width they fit (a line is trimmed only when it does not fit, or
    /// when lines after it are left out, which the width does not decide without wrapping).
    fn is_unwrapped_and_untrimmed(text_layout: &TextLayout) -> bool {
        text_layout.is_unwrapped() && !text_layout.has_collapsed_lines()
    }

    fn measure_embedded_controls(&self, constraint: Size) -> bool {
        if !self.has_complex_content() {
            return false;
        }

        let mut resized = false;

        if let Some(inlines) = self.inlines() {
            for inline in inlines.snapshot().iter() {
                resized |= inline.measure_embedded_controls(constraint);
            }
        }

        resized
    }

    fn is_valid_max_lines(max_lines: &i32) -> bool {
        *max_lines >= 0
    }

    fn is_valid_line_height(line_height: &f64) -> bool {
        line_height.is_nan() || *line_height > 0.0
    }

    fn is_valid_line_spacing(line_spacing: &f64) -> bool {
        !line_spacing.is_nan() && !line_spacing.is_infinite()
    }

    fn on_inlines_changed(&self, old_value: Option<InlineCollection>, new_value: Option<InlineCollection>) {
        // The visual children are the controls the inlines embed. The collection a first read makes
        // replaces none: there are no such controls, and clearing the list would tell the renderer
        // that the children changed.
        if !self.is_making_inlines() {
            self.visual_children().clear();
        }

        if let Some(old_value) = old_value {
            old_value.set_logical_children(None);
            old_value.set_inline_host(None);
            if let Some(subscription) = self.inlines_invalidated.take() {
                subscription.dispose();
            }
        }

        if let Some(new_value) = new_value {
            new_value.set_logical_children(Some(self));
            new_value.set_inline_host(Some(self.as_inline_host()));
            let weak = self.to_ref().downgrade();
            self.inlines_invalidated.set(Some(Box::new(new_value.invalidated(move || {
                if let Some(this) = weak.upgrade() {
                    this.invalidate_text_layout();
                }
            }))));
        }
    }

    /// The handle through which inlines reach this text block.
    pub(crate) fn as_inline_host(&self) -> Rc<dyn IInlineHost> {
        self.inline_host.get_or_init(|| Rc::new(TextBlockInlineHost(self.to_ref().downgrade()))).clone()
    }

    /// The UTF-16 form of `text`, transcoded only when it differs from the
    /// text of the previous layout.
    fn utf16_text(&self, text: &str) -> ReadOnlyMemory<u16> {
        self.utf16_text.get(text)
    }
}

/// The UTF-16 form of the text the last layout of a text block was created for, behind one word
/// (FerroUI deviation, docs/porting/desktop-performance.md, section 9.107): the string and its
/// UTF-16 form in the element were 64 bytes. The box is made with the first text and reused for
/// the next one.
pub(crate) struct Utf16TextCache(OptionCell<Box<(String, ReadOnlyMemory<u16>)>>);

impl Utf16TextCache {
    pub(crate) const fn new() -> Self {
        Self(OptionCell::new())
    }

    /// The UTF-16 form of `text`, transcoded only when it differs from the text it was asked
    /// for before.
    pub(crate) fn get(&self, text: &str) -> ReadOnlyMemory<u16> {
        let kept = self.0.with(|cached| cached.and_then(|cached| (cached.0 == text).then(|| cached.1.clone())));
        if let Some(utf16) = kept {
            return utf16;
        }

        let utf16 = ReadOnlyMemory::<u16>::from_str(text);
        match self.0.take() {
            Some(mut cached) => {
                cached.0.clear();
                cached.0.push_str(text);
                cached.1 = utf16.clone();
                self.0.set(Some(cached));
            }
            None => self.0.set(Some(Box::new((text.to_owned(), utf16.clone())))),
        }
        utf16
    }
}

/// A text source of one string with one set of run properties.
#[derive(Clone)]
pub struct SimpleTextSource {
    text: ReadOnlyMemory<u16>,
    default_properties: Rc<dyn TextRunProperties>,
}

impl SimpleTextSource {
    pub fn new(text: ReadOnlyMemory<u16>, default_properties: Rc<dyn TextRunProperties>) -> Self {
        Self { text, default_properties }
    }
}

impl ITextSource for SimpleTextSource {
    fn get_text_run(&self, text_source_index: i32) -> Option<Rc<dyn TextRun>> {
        if text_source_index > self.text.len() as i32 {
            return Some(Rc::new(TextEndOfParagraph::new()));
        }

        let run_text = self.text.slice_from(text_source_index.max(0) as usize);

        if run_text.is_empty() {
            return Some(Rc::new(TextEndOfParagraph::new()));
        }

        Some(Rc::new(TextCharacters::new(run_text, self.default_properties.clone())))
    }

    fn source_text(&self) -> Option<SourceText> {
        Some(SourceText {
            text: self.text.clone(),
            default_properties: self.default_properties.clone(),
            overrides: None,
            ends_paragraph: true,
        })
    }
}

/// A text source of the text runs of inlines, with optional run property
/// overrides for ranges of the text.
#[derive(Clone)]
pub struct InlinesTextSource {
    text_runs: Rc<Vec<Rc<dyn TextRun>>>,
    text_modifier: Option<Rc<[ValueSpan<Rc<dyn TextRunProperties>>]>>,
    /// The run that was asked for last and the position it starts at: a formatter that asks for
    /// the runs from the start of the text to its end goes over them once.
    last_run: Cell<(usize, i32)>,
    last_style_run: LastStyleRun,
}

impl InlinesTextSource {
    pub fn new(
        text_runs: Rc<Vec<Rc<dyn TextRun>>>,
        text_modifier: Option<Rc<[ValueSpan<Rc<dyn TextRunProperties>>]>>,
    ) -> Self {
        Self { text_runs, text_modifier, last_run: Cell::default(), last_style_run: LastStyleRun::default() }
    }

    /// Rebinds page-local objects while retaining the logical formatting spans.
    pub(crate) fn with_text_runs(&self, text_runs: Rc<Vec<Rc<dyn TextRun>>>) -> Self {
        Self::new(text_runs, self.text_modifier.clone())
    }

    /// The text runs of the source.
    pub fn text_runs(&self) -> &Rc<Vec<Rc<dyn TextRun>>> {
        &self.text_runs
    }
}

impl ITextSource for InlinesTextSource {
    fn get_text_run(&self, text_source_index: i32) -> Option<Rc<dyn TextRun>> {
        let (mut first_run, mut current_position) = self.last_run.get();
        if text_source_index < current_position {
            (first_run, current_position) = (0, 0);
        }

        for (index, text_run) in self.text_runs.iter().enumerate().skip(first_run) {
            if text_run.length() == 0 {
                continue;
            }

            if text_source_index >= current_position + text_run.length() {
                current_position += text_run.length();

                continue;
            }

            self.last_run.set((index, current_position));

            if let Some(text_characters) = text_run.downcast_ref::<TextCharacters>() {
                let skip = (text_source_index - current_position).max(0) as usize;

                let text = text_run.text().slice_from(skip);

                let text_style_run = self.last_style_run.next(
                    text.span(),
                    text_source_index,
                    text_characters.run_properties(),
                    self.text_modifier.as_deref(),
                );

                return Some(Rc::new(TextCharacters::new(
                    text.slice(0, text_style_run.length() as usize),
                    text_style_run.value().clone(),
                )));
            }

            return Some(text_run.clone());
        }

        Some(Rc::new(TextEndOfParagraph::new()))
    }
}

impl TextBlock {
    /// Appends the text that describes the text block in diagnostics: the base description
    /// and, with the content, its text or the text of its inlines.
    pub(crate) fn build_debug_display(&self, builder: &mut String, include_content: bool) {
        build_base_debug_display(self, builder);

        if include_content {
            let inlines = self.inlines.borrow().clone();
            let text = self.text().or_else(|| inlines.and_then(|inlines| inlines.text()));
            append_optional_value(builder, "Text", text.as_deref());
        }
    }
}

/// The arguments of [`TextBlock::is_text_trimmed_changed_event`] (WinUI's
/// `IsTextTrimmedChangedEventArgs`, which has no members).
#[derive(Clone)]
pub struct IsTextTrimmedChangedEventArgs {
    base: RoutedEventArgs,
}

ferroui_base::ferro_routed_event_args!(IsTextTrimmedChangedEventArgs: RoutedEventArgs);

impl IsTextTrimmedChangedEventArgs {
    /// The arguments of a change of `IsTextTrimmed`.
    pub fn new() -> Self {
        Self { base: RoutedEventArgs::with_event(TextBlock::is_text_trimmed_changed_event()) }
    }
}

impl Default for IsTextTrimmedChangedEventArgs {
    fn default() -> Self {
        Self::new()
    }
}
