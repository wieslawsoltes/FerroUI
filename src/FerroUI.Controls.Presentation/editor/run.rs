//! What the commands do.

use super::dialogs::ZoomKind;
use super::preview::ShowWay;
use super::status::FOOTERS;
use super::{EditorPane, EditorView, FormatSection, PresentationEditor, Protection};
use crate::canvas::EditorTool;
use crate::clipboard::{keep, paste, PasteOption};
use crate::commands::EditorCommand;
use crate::export::PictureFormat;
use crate::film::FilmFormat;
use crate::session::{PresentationSession, ViewOptions};
use ferroui_base::media::Color;
use ferroui_base::Visual;
use ferroui_drawingml::color::{DrawingColor, TransformKind};
use ferroui_drawingml::geometry::Merge;
use ferroui_drawingml::picture::PictureEffect;
use ferroui_drawingml::table::{CellRange, TableProperties};
use ferroui_drawingml::text::{
    Autofit, ParagraphProperties, TextAlignment, TextAnchor, TextSpacing, TextWrap, VerticalText,
};
use ferroui_openxml_diagram::NodePlace;
use ferroui_presentation::edit::{
    Alignment, ConnectorKind, Editor, EquationForm, LetterCase, MediaPlayback, Order, Selection, SnapOptions,
};
use ferroui_presentation::model::{Guide, PlaceholderKind, ShapeLock, SheetRef};
use ferroui_presentation::render::SheetColors;
use std::rc::Rc;

/// How far the zoom goes with a step.
const ZOOM_STEP: f64 = 1.1;

fn space_lines(editor: &mut Editor, percent: i32) -> bool {
    let spacing = Some(TextSpacing::Percent(percent * 1_000));
    editor.format_paragraphs("Line Spacing", &ParagraphProperties { line_spacing: spacing, ..Default::default() })
}

fn write_to(editor: &mut Editor, right_to_left: bool) -> bool {
    let direction = Some(right_to_left);
    editor.format_paragraphs("Text Direction", &ParagraphProperties { right_to_left: direction, ..Default::default() })
}

fn toggle_table(editor: &mut Editor, flag: fn(&mut TableProperties) -> &mut bool) -> bool {
    editor.change_table_properties(|table| {
        let flag = flag(table);
        *flag = !*flag;
    })
}

/// Selects the whole of the table, its rows or its columns with the selected cells.
fn select_table(editor: &mut Editor, rows: bool, columns: bool) -> bool {
    let Some((id, table, cells)) = editor.selected_table() else { return false };
    let all = CellRange { row: 0, column: 0, rows: table.rows.len(), columns: table.columns.len() };
    let cells = cells.unwrap_or(all);
    let (row, count) = if rows { (cells.row, cells.rows) } else { (all.row, all.rows) };
    let (column, width) = if columns { (cells.column, cells.columns) } else { (all.column, all.columns) };
    editor.select_cells(id, CellRange { row, column, rows: count, columns: width });
    true
}

fn toggle_placeholders(editor: &mut Editor, kinds: &[PlaceholderKind]) -> bool {
    let has = editor.has_placeholders(kinds);
    editor.set_placeholders(kinds, !has)
}

fn add_guide(editor: &mut Editor, is_horizontal: bool) -> bool {
    let (width, height) = editor.document().slide_size();
    let mut guides = editor.document().guides();
    let middle = if is_horizontal { height } else { width } / 2;
    // One after the other, so each of them is seen.
    let taken = guides.iter().filter(|guide| guide.is_horizontal == is_horizontal).count() as i64;
    guides.push(Guide { is_horizontal, position: middle + taken * 228_600, color: None });
    editor.set_guides(&guides)
}

fn lock(editor: &mut Editor, lock: ShapeLock, name: &'static str) -> bool {
    let sheet = editor.sheet();
    let is_locked = editor.selection().shapes.iter().all(|id| sheet.shape(*id).is_some_and(|it| it.is_locked(lock)));
    editor.change_shapes(name, |shape, _| shape.set_lock(lock, !is_locked))
}

fn move_slides(editor: &mut Editor, down: bool) -> bool {
    let slides = editor.selected_slides();
    let (Some(first), Some(last)) = (slides.first().copied(), slides.last().copied()) else { return false };
    match down {
        true => editor.move_slides((last + 2).min(editor.document().slide_count())),
        false => first > 0 && editor.move_slides(first - 1),
    }
}

fn remove_sections(editor: &mut Editor) -> bool {
    editor.change_document("Remove All Sections", |document| {
        document.set_sections(&[]);
        true
    })
}

/// Moves the effects of the selected shapes in the order of the slide, all of them together.
fn move_effects(editor: &mut Editor, later: bool) -> bool {
    let shapes = editor.selection().shapes.clone();
    editor.change_timing("Move Animation", |timing| {
        let is_own = |effect: &ferroui_presentation::timing::Effect| {
            effect.target.shape().is_some_and(|shape| shapes.contains(&shape))
        };
        let count = timing.effects.len();
        if later {
            for index in (0..count.saturating_sub(1)).rev() {
                if is_own(&timing.effects[index]) && !is_own(&timing.effects[index + 1]) {
                    timing.effects.swap(index, index + 1);
                }
            }
        } else {
            for index in 1..count {
                if is_own(&timing.effects[index]) && !is_own(&timing.effects[index - 1]) {
                    timing.effects.swap(index, index - 1);
                }
            }
        }
    })
}

/// Turns something of how the selected sounds and videos play on or off.
fn toggle_playback(editor: &mut Editor, name: &'static str, part: impl Fn(&mut MediaPlayback) -> &mut bool) -> bool {
    let Some(mut now) = editor.media_playback() else { return false };
    let value = !*part(&mut now);
    editor.change_media_playback(name, |playback| *part(playback) = value)
}

/// Makes a color of the selected pictures transparent, beside the ones that are already.
fn make_transparent(editor: &mut Editor, color: Color) -> bool {
    let from = DrawingColor::rgb(u32::from_be_bytes([0, color.r, color.g, color.b]));
    let to = from.clone().with(TransformKind::Alpha, 0);
    editor.change_pictures("Set Transparent Color", |fill| {
        fill.blip.effects.push(PictureEffect::ColorChange { from: from.clone(), to: to.clone(), uses_alpha: true });
    })
}

fn reset_pictures(editor: &mut Editor, with_size: bool) -> bool {
    let pictures = editor.selection().shapes.clone();
    let is_reset = editor.change_shapes("Reset Picture", |shape, _| {
        let Some(fill) = shape.picture_fill() else { return };
        let mut fill = fill.as_ref().clone();
        fill.blip.effects.clear();
        fill.crop = Default::default();
        if let ferroui_presentation::model::ShapeContent::Picture(own) = &mut shape.content {
            *own = std::sync::Arc::new(fill);
        }
        let properties = shape.properties_mut();
        (properties.effects, properties.line) = (None, None);
    });
    if with_size {
        for id in &pictures {
            if let Some((width, height)) = editor.picture_size(*id) {
                editor.select(Selection::shape(*id));
                editor.set_size(Some(width), Some(height), false);
            }
        }
        editor.select(Selection::shapes(pictures));
    }
    is_reset
}

impl PresentationEditor {
    fn change_view(&self, session: &PresentationSession, change: impl FnOnce(&mut ViewOptions)) -> bool {
        let mut options = session.view_options();
        change(&mut options);
        session.set_view_options(options);
        true
    }

    fn change_snap(&self, session: &PresentationSession, change: impl FnOnce(&mut SnapOptions)) -> bool {
        let mut options = session.snap_options();
        change(&mut options);
        session.set_snap_options(options);
        true
    }

    pub(crate) fn take_tool(&self, tool: EditorTool) -> bool {
        let canvas = self.canvas();
        // The same command again ends it.
        canvas.set_tool(if canvas.tool() == tool { EditorTool::Select } else { tool });
        canvas.focus();
        true
    }

    fn connect(&self, kind: ConnectorKind, end_arrow: bool) -> bool {
        self.take_tool(EditorTool::Connector { kind, start_arrow: false, end_arrow })
    }

    fn toggle_pane(&self, pane: EditorPane) -> bool {
        self.show_pane(if self.pane() == Some(pane) { None } else { Some(pane) });
        true
    }

    fn zoom_by(&self, factor: f64) -> bool {
        if self.view() == EditorView::Sorter {
            self.slide_sorter().set_item_width(self.slide_sorter().item_width() * factor);
        } else {
            self.slide_editor().set_zoom_factor(self.slide_editor().zoom_factor() * factor);
        }
        true
    }

    /// Whether copying and deleting is about slides: they have the focus, or nothing else does.
    fn is_about_slides(&self, session: &PresentationSession) -> bool {
        self.view() == EditorView::Sorter
            || self.slide_list().is_keyboard_focus_within()
            || session.read(|editor| editor.selection().is_empty())
    }

    fn go_to(&self, session: &PresentationSession, slide: impl FnOnce(usize, usize) -> usize) -> bool {
        session.edit(|editor| {
            let count = editor.document().slide_count();
            let Some(current) = editor.slide().filter(|_| count > 0) else { return false };
            let slide = slide(current, count).min(count - 1);
            editor.select_slides(&[slide], slide);
            true
        })
    }

    pub(super) fn run(&self, command: EditorCommand) -> bool {
        use EditorCommand as C;
        let Some(session) = self.session() else { return false };
        let session: &Rc<PresentationSession> = &session;
        let edit = |edit: &dyn Fn(&mut Editor) -> bool| session.edit(edit);
        let canvas = self.canvas();
        let to_slide = self.aligns_to_slide();
        let align = |alignment| session.edit(|editor| editor.align_shapes(alignment, to_slide));
        let visual: &Visual = self;
        match command {
            // File
            C::NewPresentation => self.new_presentation(),
            C::Open => self.open_file(),
            // What could not be changed can only be copied.
            C::Save => self.save_file(self.protection() == Some(Protection::Password)),
            C::SaveAs => self.save_file(true),
            C::EncryptWithPassword => self.ask_for_open_password(),
            C::ModifyPassword => self.ask_for_write_password(),
            C::MarkAsFinal => self.mark_as_final(!session.read(|editor| editor.document().is_final())),
            C::EditAnyway => self.edit_anyway(),
            C::RecoverPresentations => self.recover(),
            C::ExportPdf => self.export_pdf(),
            C::ExportPictures => self.export_pictures(PictureFormat::Png),
            C::SaveTheme => self.save_theme(),
            C::ExportOutline => self.export_outline(),
            C::SlidesFromOutline => self.browse_for_outline(),
            C::ExportGif => self.ask_for_film(FilmFormat::Gif),
            C::ExportVideo => self.ask_for_film(FilmFormat::Avi),
            C::ExportSvg => self.export_pictures(PictureFormat::Svg),
            C::ExportSelection => self.export_selection(),
            C::Print => self.print(None),
            // Steps and the clipboard
            C::Undo => edit(&|editor| editor.undo()),
            C::Redo => edit(&|editor| editor.redo()),
            C::Cut | C::Copy | C::CutSlide | C::CopySlide => {
                let cuts = matches!(command, C::Cut | C::CutSlide);
                let slides = matches!(command, C::CutSlide | C::CopySlide) || self.is_about_slides(session);
                let clip = match (slides, cuts) {
                    (true, true) => session.edit(|editor| editor.cut_slides()),
                    (true, false) => session.read(|editor| editor.copy_slides()),
                    (false, true) => session.edit(|editor| editor.cut()),
                    (false, false) => session.read(|editor| editor.copy()),
                };
                keep(session, visual, clip)
            }
            C::Paste | C::PasteSource | C::PasteText | C::PastePicture => {
                let option = match command {
                    C::Paste => PasteOption::Destination,
                    C::PasteSource => PasteOption::Source,
                    C::PastePicture => PasteOption::Picture,
                    _ => PasteOption::Text,
                };
                paste(session, visual, option);
                true
            }
            C::Duplicate if self.is_about_slides(session) => edit(&|editor| editor.duplicate_slides()),
            C::Duplicate => edit(&|editor| editor.duplicate()),
            C::Delete if self.is_about_slides(session) => edit(&|editor| editor.delete_slides()),
            C::Delete => edit(&|editor| match editor.selection().text {
                Some(_) => editor.delete_text(true, false),
                None => editor.delete(),
            }),
            C::SelectAll => edit(&|editor| {
                editor.select_all();
                true
            }),
            C::SelectObjects => {
                canvas.set_tool(EditorTool::Select);
                canvas.focus()
            }
            C::CopyFormat | C::FormatPainter | C::FormatPainterLocked => {
                if command != C::CopyFormat && matches!(canvas.tool(), EditorTool::FormatPainter { .. }) {
                    canvas.set_tool(EditorTool::Select);
                    return true;
                }
                let Some(format) = session.read(|editor| editor.copy_format()) else { return false };
                session.set_copied_format(Some(Rc::new(format)));
                match command {
                    C::CopyFormat => true,
                    _ => self.take_tool(EditorTool::FormatPainter { keeps: command == C::FormatPainterLocked }),
                }
            }
            C::AnimationPainter | C::AnimationPainterLocked => {
                if matches!(canvas.tool(), EditorTool::AnimationPainter { .. }) {
                    canvas.set_tool(EditorTool::Select);
                    return true;
                }
                let Some(effects) = session.read(|editor| editor.copy_effects()) else { return false };
                session.set_copied_effects(Some(Rc::new(effects)));
                self.take_tool(EditorTool::AnimationPainter { keeps: command == C::AnimationPainterLocked })
            }
            C::PasteFormat => {
                let Some(format) = session.copied_format() else { return false };
                session.edit(|editor| editor.paste_format(&format))
            }
            C::Find => self.search.open(false),
            C::Replace => self.search.open(true),
            // Slides
            C::NewSlide => edit(&|editor| editor.new_slide(None)),
            C::DuplicateSlide => edit(&|editor| editor.duplicate_slides()),
            C::DeleteSlide => edit(&|editor| editor.delete_slides()),
            C::HideSlide => edit(&|editor| editor.toggle_slides_hidden()),
            C::ResetSlide => edit(&|editor| editor.reset_slides()),
            C::MoveSlideUp => edit(&|editor| move_slides(editor, false)),
            C::MoveSlideDown => edit(&|editor| move_slides(editor, true)),
            C::AddSection => self.ask_for_section(None),
            C::RemoveSection | C::RemoveSectionWithSlides => edit(&|editor| {
                let section = editor.slide().and_then(|slide| editor.document().section_of(slide));
                section.is_some_and(|section| editor.remove_section(section, command == C::RemoveSectionWithSlides))
            }),
            C::RemoveAllSections => edit(&remove_sections),
            C::MoveSectionUp | C::MoveSectionDown => edit(&|editor| {
                let section = editor.slide().and_then(|slide| editor.document().section_of(slide));
                section.is_some_and(|section| editor.move_section(section, command == C::MoveSectionDown))
            }),
            C::CollapseSections | C::ExpandSections => {
                for list in [self.slide_list(), self.slide_sorter()] {
                    list.collapse_sections(command == C::CollapseSections);
                }
                true
            }
            C::FirstSlide => self.go_to(session, |_, _| 0),
            C::PreviousSlide => self.go_to(session, |slide, _| slide.saturating_sub(1)),
            C::NextSlide => self.go_to(session, |slide, _| slide + 1),
            C::LastSlide => self.go_to(session, |_, count| count),
            // Characters
            C::Bold => edit(&|editor| editor.toggle_bold()),
            C::Italic => edit(&|editor| editor.toggle_italic()),
            C::Underline => edit(&|editor| editor.toggle_underline()),
            C::Strikethrough => edit(&|editor| editor.toggle_strike()),
            C::Superscript => edit(&|editor| editor.toggle_baseline(30_000)),
            C::Subscript => edit(&|editor| editor.toggle_baseline(-25_000)),
            C::GrowFont => edit(&|editor| editor.step_size(true)),
            C::ShrinkFont => edit(&|editor| editor.step_size(false)),
            C::ClearFormatting => edit(&|editor| editor.clear_format()),
            C::SentenceCase => edit(&|editor| editor.change_case(LetterCase::Sentence)),
            C::LowerCase => edit(&|editor| editor.change_case(LetterCase::Lower)),
            C::UpperCase => edit(&|editor| editor.change_case(LetterCase::Upper)),
            C::EachWordCase => edit(&|editor| editor.change_case(LetterCase::EachWord)),
            C::ToggleCase => edit(&|editor| editor.change_case(LetterCase::Toggle)),
            // Paragraphs
            C::AlignTextLeft => edit(&|editor| editor.align_text(TextAlignment::Left)),
            C::AlignTextCenter => edit(&|editor| editor.align_text(TextAlignment::Center)),
            C::AlignTextRight => edit(&|editor| editor.align_text(TextAlignment::Right)),
            C::JustifyText => edit(&|editor| editor.align_text(TextAlignment::Justify)),
            C::DistributeText => edit(&|editor| editor.align_text(TextAlignment::Distribute)),
            C::Bullets => edit(&|editor| editor.toggle_bullets()),
            C::Numbering => edit(&|editor| editor.toggle_numbers()),
            C::IncreaseIndent => edit(&|editor| editor.indent(true)),
            C::DecreaseIndent => edit(&|editor| editor.indent(false)),
            C::MoveParagraphUp => edit(&|editor| editor.move_paragraphs(false)),
            C::MoveParagraphDown => edit(&|editor| editor.move_paragraphs(true)),
            C::LeftToRight => edit(&|editor| write_to(editor, false)),
            C::RightToLeft => edit(&|editor| write_to(editor, true)),
            C::LineSpacing10 => edit(&|editor| space_lines(editor, 100)),
            C::LineSpacing15 => edit(&|editor| space_lines(editor, 150)),
            C::LineSpacing20 => edit(&|editor| space_lines(editor, 200)),
            C::LineSpacing25 => edit(&|editor| space_lines(editor, 250)),
            C::LineSpacing30 => edit(&|editor| space_lines(editor, 300)),
            // The text in its shape
            C::TextTop => edit(&|editor| editor.anchor_text(TextAnchor::Top)),
            C::TextMiddle => edit(&|editor| editor.anchor_text(TextAnchor::Center)),
            C::TextBottom => edit(&|editor| editor.anchor_text(TextAnchor::Bottom)),
            C::TextHorizontal => edit(&|editor| editor.turn_text(VerticalText::Horizontal)),
            C::TextRotated90 => edit(&|editor| editor.turn_text(VerticalText::Rotated90)),
            C::TextRotated270 => edit(&|editor| editor.turn_text(VerticalText::Rotated270)),
            C::TextStacked => edit(&|editor| editor.turn_text(VerticalText::Stacked)),
            C::OneColumn => edit(&|editor| editor.set_columns(1, 0)),
            C::TwoColumns => edit(&|editor| editor.set_columns(2, 91_440)),
            C::ThreeColumns => edit(&|editor| editor.set_columns(3, 91_440)),
            C::AutofitNone => edit(&|editor| editor.set_autofit(Autofit::None)),
            C::AutofitText => {
                edit(&|editor| editor.set_autofit(Autofit::Shrink { font_scale: 100_000, line_reduction: 0 }))
            }
            C::AutofitShape => edit(&|editor| editor.set_autofit(Autofit::Shape)),
            C::WrapText => edit(&|editor| {
                let wraps = editor.text_format().body.wrap != Some(TextWrap::None);
                let wrap = Some(if wraps { TextWrap::None } else { TextWrap::Square });
                editor.change_text_box("Wrap Text", |body| body.wrap = wrap)
            }),
            // Insert
            C::InsertPicture => self.insert_picture_files(),
            C::PhotoAlbum => self.choose_album_pictures(),
            C::InsertObject => self.choose_object(false),
            C::ReplaceObject => self.choose_object(true),
            C::EditObject => self.open_object(),
            C::SaveObject => self.save_object(),
            C::InsertSpreadsheet => self.insert_spreadsheet(),
            C::InsertVideo => self.insert_media_file(true),
            C::InsertAudio => self.insert_media_file(false),
            C::InsertSummaryZoom => self.ask_for_zooms(ZoomKind::Summary),
            C::InsertSectionZoom => self.ask_for_zooms(ZoomKind::Sections),
            C::InsertSlideZoom => self.ask_for_zooms(ZoomKind::Slides),
            C::TextBox => self.take_tool(EditorTool::TextBox { is_vertical: false }),
            C::VerticalTextBox => self.take_tool(EditorTool::TextBox { is_vertical: true }),
            C::InsertLink => self.ask_for_link(false),
            C::HoverAction => self.ask_for_link(true),
            C::RemoveLink => edit(&|editor| editor.set_link(None, None, false)),
            C::OpenLink => self.open_link(),
            C::InsertSlideNumber => edit(&|editor| editor.insert_field("slidenum", "‹#›")),
            C::InsertDate => edit(&|editor| editor.insert_field("datetime1", "")),
            C::HeaderFooter => self.ask_for_footers(),
            // Equations
            C::InsertEquation => edit(&|editor| editor.insert_equation(None)),
            C::EquationProfessional => edit(&|editor| editor.set_equation_form(EquationForm::Professional)),
            C::EquationLinear => edit(&|editor| editor.set_equation_form(EquationForm::Linear)),
            C::EquationLatex => edit(&|editor| editor.set_equation_form(EquationForm::Latex)),
            C::EquationText => edit(&|editor| editor.toggle_equation_text()),
            C::EquationDisplay => {
                edit(&|editor| editor.is_equation_display().is_some_and(|known| editor.set_equation_display(!known)))
            }
            C::EquationRowAbove => edit(&|editor| editor.insert_equation_cells(false, false)),
            C::EquationRowBelow => edit(&|editor| editor.insert_equation_cells(false, true)),
            C::EquationColumnLeft => edit(&|editor| editor.insert_equation_cells(true, false)),
            C::EquationColumnRight => edit(&|editor| editor.insert_equation_cells(true, true)),
            C::DeleteEquationRow => edit(&|editor| editor.delete_equation_cells(false)),
            C::DeleteEquationColumn => edit(&|editor| editor.delete_equation_cells(true)),
            // Charts
            C::SwitchRowColumn => edit(&|editor| editor.switch_chart_rows()),
            C::EditChartData => self.toggle_chart_data(),
            C::EditChartTitle => self.ask_for_chart_title(),
            // SmartArt
            C::AddNodeAfter => edit(&|editor| editor.add_diagram_node(NodePlace::After)),
            C::AddNodeBefore => edit(&|editor| editor.add_diagram_node(NodePlace::Before)),
            C::AddNodeAbove => edit(&|editor| editor.add_diagram_node(NodePlace::Above)),
            C::AddNodeBelow => edit(&|editor| editor.add_diagram_node(NodePlace::Below)),
            C::AddAssistant => edit(&|editor| editor.add_diagram_node(NodePlace::Assistant)),
            C::PromoteNode => edit(&|editor| editor.promote_diagram_node()),
            C::DemoteNode => edit(&|editor| editor.demote_diagram_node()),
            C::MoveNodeUp => edit(&|editor| editor.move_diagram_node(false)),
            C::MoveNodeDown => edit(&|editor| editor.move_diagram_node(true)),
            C::ReverseDiagram => edit(&|editor| {
                editor.change_diagram("Right to Left", |diagram| {
                    let is_reversed = diagram.is_reversed();
                    diagram.set_reversed(!is_reversed)
                })
            }),
            C::ResetDiagram => edit(&|editor| editor.reset_diagram()),
            C::DiagramToText => edit(&|editor| editor.diagram_to_text()),
            C::DiagramToShapes => edit(&|editor| editor.diagram_to_shapes()),
            C::DiagramTextPane => self.toggle_pane(EditorPane::DiagramText),
            C::Spelling => self.toggle_pane(EditorPane::Spelling),
            C::CheckAccessibility => self.toggle_pane(EditorPane::Accessibility),
            C::Compare => self.toggle_pane(EditorPane::Compare),
            C::InspectDocument => self.ask_to_inspect(),
            C::CheckSpelling => self.change_view(session, |view| view.checks_spelling = !view.checks_spelling),
            C::SkipSpelling => edit(&|editor| editor.toggle_proof()),
            C::DiagramPicture => self.ask_for_diagram_picture(),
            C::SlideSize => self.ask_for_slide_size(),
            C::ReplaceFonts => self.ask_for_fonts(),
            C::Freeform => self.take_tool(EditorTool::Freeform),
            C::Curve => self.take_tool(EditorTool::Curve),
            C::Scribble => self.take_tool(EditorTool::Scribble),
            C::Eraser => self.take_tool(EditorTool::Eraser),
            C::Line => self.connect(ConnectorKind::Straight, false),
            C::Arrow => self.connect(ConnectorKind::Straight, true),
            C::ElbowConnector => self.connect(ConnectorKind::Elbow, false),
            C::CurvedConnector => self.connect(ConnectorKind::Curved, false),
            // Arrange
            C::BringToFront => edit(&|editor| editor.order_shapes(Order::ToFront)),
            C::SendToBack => edit(&|editor| editor.order_shapes(Order::ToBack)),
            C::BringForward => edit(&|editor| editor.order_shapes(Order::Forward)),
            C::SendBackward => edit(&|editor| editor.order_shapes(Order::Backward)),
            C::Group => edit(&|editor| editor.group()),
            C::Ungroup => edit(&|editor| editor.ungroup()),
            C::Regroup => edit(&|editor| editor.regroup()),
            C::RerouteConnectors => edit(&|editor| editor.reroute_connectors()),
            C::EditPoints => {
                canvas.toggle_points();
                canvas.focus()
            }
            C::MergeUnion => edit(&|editor| editor.merge_shapes(Merge::Union)),
            C::MergeCombine => edit(&|editor| editor.merge_shapes(Merge::Combine)),
            C::MergeFragment => edit(&|editor| editor.merge_shapes(Merge::Fragment)),
            C::MergeIntersect => edit(&|editor| editor.merge_shapes(Merge::Intersect)),
            C::MergeSubtract => edit(&|editor| editor.merge_shapes(Merge::Subtract)),
            C::AlignLeft => align(Alignment::Left),
            C::AlignCenter => align(Alignment::Center),
            C::AlignRight => align(Alignment::Right),
            C::AlignTop => align(Alignment::Top),
            C::AlignMiddle => align(Alignment::Middle),
            C::AlignBottom => align(Alignment::Bottom),
            C::DistributeHorizontally => session.edit(|editor| editor.distribute_shapes(false, to_slide)),
            C::DistributeVertically => session.edit(|editor| editor.distribute_shapes(true, to_slide)),
            C::AlignToSlide => {
                self.set_aligns_to_slide(!to_slide);
                true
            }
            C::RotateRight => edit(&|editor| editor.rotate_shapes(90.0)),
            C::RotateLeft => edit(&|editor| editor.rotate_shapes(-90.0)),
            C::FlipVertical => edit(&|editor| editor.flip_shapes(true)),
            C::FlipHorizontal => edit(&|editor| editor.flip_shapes(false)),
            C::HideShape => edit(&|editor| editor.change_shapes("Hide", |shape, _| shape.is_hidden = !shape.is_hidden)),
            C::LockShape => edit(&|editor| lock(editor, ShapeLock::Move, "Lock")),
            C::SetAsDefault => edit(&|editor| editor.set_as_default()),
            C::LockAspectRatio => edit(&|editor| lock(editor, ShapeLock::ChangeAspect, "Lock Aspect Ratio")),
            // Pictures
            C::Crop => {
                canvas.toggle_crop();
                canvas.focus()
            }
            C::ChangePicture => self.change_picture_file(),
            C::ResetPicture => edit(&|editor| reset_pictures(editor, false)),
            C::ResetPictureSize => edit(&|editor| reset_pictures(editor, true)),
            C::CompressPictures => self.ask_to_compress(),
            // Zooms
            C::ReturnToZoom => edit(&|editor| {
                let returns = editor.zoom().is_some_and(|zoom| zoom.returns);
                editor.change_zooms("Return to Zoom", |zoom| zoom.returns = !returns)
            }),
            C::ZoomTransition => edit(&|editor| {
                let duration = editor.zoom().is_some_and(|zoom| zoom.duration.is_none()).then_some(1_000.0);
                editor.change_zooms("Zoom Transition", |zoom| zoom.duration = duration)
            }),
            C::ZoomBackground => edit(&|editor| {
                let shows = editor.zoom().is_some_and(|zoom| zoom.shows_background);
                editor.change_zooms("Zoom Background", |zoom| zoom.shows_background = !shows)
            }),
            C::ResetZoomPicture => edit(&|editor| editor.reset_zoom_pictures()),
            // Sounds and videos
            C::PlayMedia => self.play_media(),
            C::TrimMedia => self.show_format(FormatSection::Playback),
            C::AddBookmark => self.add_bookmark(),
            C::PlayInBackground => edit(&|editor| editor.play_in_background(!editor.plays_in_background())),
            C::PlayAcrossSlides => edit(&|editor| {
                let slides = match editor.media_playback() {
                    Some(playback) if playback.slides > 1 => 1,
                    _ => MediaPlayback::ALL_SLIDES,
                };
                editor.change_media_playback("Play Across Slides", |playback| playback.slides = slides)
            }),
            C::LoopMedia => edit(&|editor| toggle_playback(editor, "Loop", |playback| &mut playback.is_looped)),
            C::RewindMedia => edit(&|editor| toggle_playback(editor, "Rewind", |playback| &mut playback.rewinds)),
            C::HideMedia => edit(&|editor| toggle_playback(editor, "Hide", |playback| &mut playback.is_hidden)),
            C::PlayFullScreen => {
                edit(&|editor| toggle_playback(editor, "Play Full Screen", |playback| &mut playback.is_full_screen))
            }
            C::MuteMedia => edit(&|editor| toggle_playback(editor, "Mute", |playback| &mut playback.is_mute)),
            C::SetTransparentColor => {
                let weak = Rc::downgrade(session);
                session.pick_color(Rc::new(move |color| {
                    if let Some((session, color)) = weak.upgrade().zip(color) {
                        session.edit(|editor| make_transparent(editor, color));
                    }
                }));
                canvas.focus()
            }
            // Tables
            C::InsertRowAbove => edit(&|editor| editor.insert_rows(false)),
            C::InsertRowBelow => edit(&|editor| editor.insert_rows(true)),
            C::InsertColumnLeft => edit(&|editor| editor.insert_columns(false)),
            C::InsertColumnRight => edit(&|editor| editor.insert_columns(true)),
            C::DeleteRows => edit(&|editor| editor.delete_rows()),
            C::DeleteColumns => edit(&|editor| editor.delete_columns()),
            C::DeleteTable => edit(&|editor| {
                let Some((table, ..)) = editor.selected_table() else { return false };
                editor.select(Selection::shape(table));
                editor.delete()
            }),
            C::MergeCells => edit(&|editor| editor.merge_cells()),
            C::SplitCells => self.ask_for_split(),
            C::SelectTable => edit(&|editor| select_table(editor, false, false)),
            C::SelectRow => edit(&|editor| select_table(editor, true, false)),
            C::SelectColumn => edit(&|editor| select_table(editor, false, true)),
            C::DistributeRows => edit(&|editor| editor.distribute_rows()),
            C::DistributeColumns => edit(&|editor| editor.distribute_columns()),
            C::HeaderRow => edit(&|editor| toggle_table(editor, |table| &mut table.first_row)),
            C::TotalRow => edit(&|editor| toggle_table(editor, |table| &mut table.last_row)),
            C::BandedRows => edit(&|editor| toggle_table(editor, |table| &mut table.banded_rows)),
            C::FirstColumn => edit(&|editor| toggle_table(editor, |table| &mut table.first_column)),
            C::LastColumn => edit(&|editor| toggle_table(editor, |table| &mut table.last_column)),
            C::BandedColumns => edit(&|editor| toggle_table(editor, |table| &mut table.banded_columns)),
            C::ClearTable => {
                // The style without lines and without fills.
                edit(&|editor| editor.set_table_style("{2D5ABB26-0587-4C30-8999-92F81FD0307C}", true))
            }
            // Review
            C::NewComment => self.new_comment(),
            C::DeleteComment => self.delete_comment(),
            C::DeleteAllComments => edit(&|editor| {
                let Some(slide) = editor.slide() else { return false };
                editor.change_document("Delete Comments", |document| {
                    document.set_comments(slide, &[]);
                    true
                })
            }),
            C::PreviousComment => self.go_to_comment(false),
            C::NextComment => self.go_to_comment(true),
            // View
            C::NormalView => {
                self.set_view(EditorView::Normal);
                true
            }
            C::OutlineView => {
                self.set_view(EditorView::Outline);
                true
            }
            C::SorterView => {
                self.set_view(EditorView::Sorter);
                true
            }
            C::NotesPageView => {
                self.set_view(EditorView::Normal);
                edit(&|editor| {
                    let Some(slide) = editor.slide() else { return false };
                    editor.set_view(SheetRef::Notes(slide));
                    true
                })
            }
            C::MasterView | C::NotesMasterView | C::HandoutMasterView => {
                self.set_view(EditorView::Normal);
                // From one master to the other: closing them leads to the slide before both.
                if !self.status().is_some_and(|status| status.is_master()) {
                    self.before_master.set(session.read(|editor| editor.view()));
                }
                edit(&|editor| {
                    match command {
                        C::MasterView => editor.show_masters(true),
                        C::HandoutMasterView => editor.set_view(SheetRef::HandoutMaster),
                        _ => editor.set_view(SheetRef::NotesMaster),
                    }
                    true
                })
            }
            C::CloseMaster => {
                let before = self.before_master.get();
                edit(&|editor| {
                    editor.set_view(before);
                    true
                })
            }
            C::ColorView => self.change_view(session, |view| view.colors = SheetColors::Own),
            C::GrayscaleView => self.change_view(session, |view| view.colors = SheetColors::Grayscale),
            C::BlackAndWhiteView => self.change_view(session, |view| view.colors = SheetColors::BlackAndWhite),
            C::ShowRulers => self.change_view(session, |view| view.shows_rulers = !view.shows_rulers),
            C::ShowGridlines => self.change_view(session, |view| view.shows_grid = !view.shows_grid),
            C::ShowGuides => {
                let has_guides = session.read(|editor| !editor.document().guides().is_empty());
                if !has_guides && !session.view_options().shows_guides {
                    session.edit(|editor| add_guide(editor, false) && add_guide(editor, true));
                }
                self.change_view(session, |view| view.shows_guides = !view.shows_guides)
            }
            C::AddVerticalGuide | C::AddHorizontalGuide => {
                self.change_view(session, |view| view.shows_guides = true);
                edit(&|editor| add_guide(editor, command == C::AddHorizontalGuide))
            }
            C::ShowComments => self.change_view(session, |view| view.shows_comments = !view.shows_comments),
            // A twelfth of an inch, as in PowerPoint.
            C::SnapToGrid => self.change_snap(session, |snap| snap.grid = snap.grid.is_none().then_some(8.0)),
            C::SmartGuides => self.change_snap(session, |snap| snap.to_shapes = !snap.to_shapes),
            C::Notes => {
                self.set_shows_notes(!self.shows_notes());
                true
            }
            C::ZoomIn => self.zoom_by(ZOOM_STEP),
            C::ZoomOut => self.zoom_by(1.0 / ZOOM_STEP),
            C::ZoomToFit => {
                self.slide_editor().set_is_zoom_to_fit(true);
                true
            }
            C::ZoomTo100 => {
                self.slide_editor().set_zoom_factor(1.0);
                true
            }
            C::FormatPane => self.toggle_pane(EditorPane::Format),
            C::FontOptions => self.show_format(FormatSection::Font),
            C::BulletOptions => self.show_format(FormatSection::Bullets),
            C::ParagraphOptions => self.show_format(FormatSection::Paragraph),
            C::SizeOptions => self.show_format(FormatSection::Size),
            C::AltText => self.show_format(FormatSection::AltText),
            C::AnimationPane => self.toggle_pane(EditorPane::Animation),
            C::CommentsPane => self.toggle_pane(EditorPane::Comments),
            C::SelectionPane => self.toggle_pane(EditorPane::Selection),
            C::ReuseSlides => self.toggle_pane(EditorPane::Reuse),
            // Masters
            C::InsertMaster => edit(&|editor| editor.insert_master()),
            C::InsertLayout => edit(&|editor| editor.insert_layout()),
            C::PreserveMaster => edit(&|editor| {
                let preserves = editor.preserves_master();
                editor.set_preserves_master(!preserves)
            }),
            C::LayoutTitle => edit(&|editor| toggle_placeholders(editor, &[PlaceholderKind::Title])),
            C::LayoutText => edit(&|editor| toggle_placeholders(editor, &[PlaceholderKind::Body])),
            C::LayoutFooters => edit(&|editor| toggle_placeholders(editor, &FOOTERS)),
            C::DuplicateLayout => edit(&|editor| editor.duplicate_layout()),
            C::DeleteLayout => edit(&|editor| editor.delete_layout()),
            C::RenameLayout => self.ask_for_layout_name(),
            C::HideBackgroundGraphics => edit(&|editor| {
                let shows = editor.sheet().shows_master_shapes();
                editor.set_shows_master_shapes(!shows)
            }),
            // Transitions and animations
            C::PreviewTransition => self.preview_transition(),
            C::PreviewAnimations => self.preview_animations(),
            C::TransitionToAll => edit(&|editor| editor.apply_transition_to_all()),
            C::RemoveAnimations => edit(&|editor| {
                let shapes = editor.selection().shapes.clone();
                editor.change_timing("Remove Animation", |timing| {
                    let is_own = |effect: &ferroui_presentation::timing::Effect| {
                        effect.target.shape().is_some_and(|shape| shapes.contains(&shape))
                    };
                    timing.effects.retain(|effect| !is_own(effect));
                })
            }),
            C::MoveAnimationEarlier => edit(&|editor| move_effects(editor, false)),
            C::MoveAnimationLater => edit(&|editor| move_effects(editor, true)),
            // Slide show
            C::ShowFromStart => self.start_show(true, ShowWay::Screen),
            C::ShowFromCurrent => self.start_show(false, ShowWay::Screen),
            C::PresenterView => self.start_show(false, ShowWay::Presenter),
            C::ReadingView => self.start_show(false, ShowWay::Window),
            C::RehearseTimings => self.start_show(true, ShowWay::Rehearsal),
            C::CustomShows => self.ask_for_custom_shows(),
            C::ShowSettings => self.ask_for_show_settings(),
            C::VisualBasic | C::ShowMacros | C::MacroSecurity | C::EnableMacros => self.run_for_macros(command),
        }
    }
}
