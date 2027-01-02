//! What commands can do now, and which of them are on. It is made once after a change, for all
//! items of a ribbon or a menu.

use super::{EditorPane, EditorView, PresentationEditor};
use crate::canvas::EditorTool;
use crate::commands::EditorCommand;
use crate::session::ViewOptions;
use ferroui_base::media::Color;
use ferroui_drawingml::table::TableProperties;
use ferroui_drawingml::text::{
    Autofit, Bullet, StrikeKind, TextAlignment, TextAnchor, TextSpacing, TextWrap, UnderlineKind, VerticalText,
};
use ferroui_openxml_charts::Part;
use ferroui_presentation::edit::{DefaultKind, DiagramFormat, Editor, MediaPlayback, SnapOptions, TextFormat};
use ferroui_presentation::model::{ObjectInfo, PlaceholderKind, Shape, ShapeContent, ShapeLock, SheetRef, Zoom};
use ferroui_presentation::render::SheetColors;
use ferroui_presentation::transition::{Transition, TransitionKind};
use std::sync::Arc;

/// The state of the equation with the caret.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EquationStatus {
    /// It has lines for itself.
    pub is_display: bool,
    /// What is selected is text, and no mathematics.
    pub is_text: bool,
    /// The caret is in a matrix, or in equations below each other.
    pub is_in_grid: bool,
    /// Nothing is in it yet.
    pub is_empty: bool,
}

/// The state of the selected chart.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChartStatus {
    /// The part of it that is selected.
    pub part: Option<Part>,
    /// That is a title, whose text can be changed.
    pub has_title_text: bool,
}

/// The state of the selected SmartArt graphic.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DiagramStatus {
    pub format: DiagramFormat,
    /// One of its nodes is selected, or has the caret.
    pub has_node: bool,
    /// That node has a place for a picture.
    pub can_have_picture: bool,
}

/// The state of the selected sounds and videos.
#[derive(Clone, Debug, PartialEq)]
pub struct MediaStatus {
    /// How the first one of them plays.
    pub playback: MediaPlayback,
    pub has_video: bool,
    /// Whether it is a sound that plays behind everything.
    pub is_in_background: bool,
    /// Whether the editor can play it, and does.
    pub can_play: bool,
    pub is_playing: bool,
    pub has_bookmarks: bool,
}

/// The state of an editor for its commands.
#[derive(Clone, Debug)]
pub struct EditorStatus {
    /// What undo and redo are about.
    pub undo: Option<&'static str>,
    pub redo: Option<&'static str>,
    pub is_modified: bool,
    /// Whether nothing can be changed.
    pub is_read_only: bool,
    /// Whether the author said that the presentation is finished.
    pub is_final: bool,
    /// Whether the presentation can be changed once the user wants to, or has given a password.
    pub is_protected: bool,
    /// Whether macros can run here.
    pub can_run_macros: bool,
    /// Whether copies are kept of what is not saved.
    pub has_recovery: bool,
    /// Whether the macros of the presentation wait until the user enables them.
    pub are_macros_blocked: bool,
    /// What the selected text has in common.
    pub text: TextFormat,
    pub text_color: Option<Color>,
    /// Text is edited, with the caret in it.
    pub is_in_text: bool,
    /// The equation with the caret.
    pub equation: Option<EquationStatus>,
    /// The selected chart, when it can be changed.
    pub chart: Option<ChartStatus>,
    /// The selected SmartArt graphic, when it can be changed, also when a shape in it is selected.
    pub diagram: Option<DiagramStatus>,
    /// The sounds and videos among the selected shapes.
    pub media: Option<MediaStatus>,
    /// The first zoom among the selected shapes.
    pub slide_zoom: Option<Zoom>,
    /// The object of another program that is selected alone.
    pub object: Option<ObjectInfo>,
    /// Whether the file of the object can be edited here.
    pub can_edit_object: bool,
    /// Whether the text of the selected shape can become a SmartArt graphic.
    pub can_become_diagram: bool,
    /// What new shapes of a kind can look like the selected one.
    pub default_kind: Option<DefaultKind>,
    /// The selected shapes.
    pub shapes: Vec<Arc<Shape>>,
    /// The properties of the selected table, and whether some of its cells are selected.
    pub table: Option<(TableProperties, bool)>,
    pub can_group: bool,
    pub view: EditorView,
    pub sheet: SheetRef,
    /// The slide that is shown, from 0, and how many there are.
    pub slide: Option<usize>,
    pub slide_count: usize,
    pub selected_slides: Vec<usize>,
    pub is_slide_hidden: bool,
    /// The master and the layout of the slide.
    pub layout: Option<(usize, usize)>,
    pub sections: usize,
    /// The section of the slide.
    pub section: Option<usize>,
    pub shows_master_shapes: bool,
    pub transition: Transition,
    /// Whether a selected shape was in a group that was taken apart.
    pub can_regroup: bool,
    /// Whether connectors between two shapes are selected, or hold on to a selected shape.
    pub can_reroute: bool,
    /// How many animation effects the slide has, and how many the selected shapes have.
    pub effects: (usize, usize),
    pub comments: usize,
    pub has_link: bool,
    /// The master or the layout that is edited.
    pub master: Option<MasterStatus>,
    pub has_format: bool,
    pub options: ViewOptions,
    pub snap: SnapOptions,
    pub tool: EditorTool,
    pub is_cropping: bool,
    /// Whether the points of a shape are shown and edited.
    pub is_editing_points: bool,
    /// Whether the cells of a chart are open.
    pub is_editing_chart_data: bool,
    pub can_edit_points: bool,
    pub can_merge_shapes: bool,
    pub aligns_to_slide: bool,
    pub shows_notes: bool,
    pub pane: Option<EditorPane>,
    pub zoom: f64,
    pub is_zoom_to_fit: bool,
}

/// What is known of the master or the layout that is edited.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MasterStatus {
    /// Whether no slide needs it.
    pub can_delete: bool,
    pub has_title: bool,
    pub has_text: bool,
    /// Whether it has the date, the footer and the number of the slide.
    pub has_footers: bool,
    /// Whether the master stays when no slide uses it.
    pub is_preserved: bool,
}

/// The placeholders at the bottom of a layout or a master.
pub(super) const FOOTERS: [PlaceholderKind; 3] =
    [PlaceholderKind::Date, PlaceholderKind::Footer, PlaceholderKind::SlideNumber];

/// Whether a shape has text of its own, whose paragraphs can be the nodes of a graphic.
fn can_become_diagram(editor: &Editor, shape: &Shape) -> bool {
    matches!(shape.content, ShapeContent::Shape)
        && shape.text.as_ref().is_some_and(|text| !text.is_empty())
        && editor.diagram_id().is_none()
}

impl EditorStatus {
    pub(super) fn new(owner: &PresentationEditor) -> Option<Self> {
        let session = owner.session()?;
        let canvas = owner.slide_editor().canvas();
        let (tool, is_cropping) = (canvas.tool(), canvas.cropped().is_some());
        let is_editing_points = canvas.edited_points().is_some();
        let is_editing_chart_data = owner.chart_data_editor().is_some();
        let has_format = session.copied_format().is_some();
        let (options, snap) = (session.view_options(), session.snap_options());
        let (can_run_macros, are_macros_blocked) = owner.macro_status();
        Some(session.read(|editor: &Editor| {
            let (document, sheet) = (editor.document(), editor.sheet());
            let selection = editor.selection();
            let shapes: Vec<Arc<Shape>> = selection.shapes.iter().filter_map(|id| sheet.shape(*id).cloned()).collect();
            let slide = editor.slide();
            let timing = editor.timing();
            let of_shapes =
                timing.all().filter(|effect| effect.target.shape().is_some_and(|id| selection.shapes.contains(&id)));
            Self {
                undo: editor.undo_name(),
                redo: editor.redo_name(),
                is_modified: editor.is_modified(),
                is_read_only: owner.is_locked(),
                is_final: document.is_final(),
                is_protected: owner.protection().is_some() && !owner.is_read_only(),
                can_run_macros,
                has_recovery: owner.has_recovery(),
                are_macros_blocked,
                text: editor.text_format(),
                text_color: editor.text_color(),
                is_in_text: selection.text.is_some(),
                equation: editor.equation().map(|(math, _)| EquationStatus {
                    is_display: math.is_display,
                    is_empty: math.equations.iter().all(|equation| equation.is_empty()),
                    is_text: editor.is_equation_text(),
                    is_in_grid: editor.is_in_equation_grid(),
                }),
                diagram: editor.diagram_format().map(|format| DiagramStatus {
                    format,
                    has_node: editor.diagram_node().is_some(),
                    can_have_picture: editor.can_have_diagram_picture(),
                }),
                media: editor.media_playback().map(|playback| MediaStatus {
                    playback,
                    has_video: editor.selected_media().iter().any(|(_, is_video)| *is_video),
                    is_in_background: editor.plays_in_background(),
                    can_play: owner.can_play_media(),
                    is_playing: owner.is_playing_media(),
                    has_bookmarks: !editor.media_bookmarks().is_empty(),
                }),
                slide_zoom: editor.zoom(),
                can_edit_object: editor.object().is_some_and(|object| owner.can_edit_object(&object)),
                object: editor.object(),
                default_kind: editor.default_kind(),
                can_become_diagram: matches!(shapes[..], [ref shape] if can_become_diagram(editor, shape)),
                chart: editor.selected_chart().map(|_| ChartStatus {
                    part: editor.chart_part(),
                    has_title_text: editor.chart_title_text().is_some(),
                }),
                table: editor.selected_table().map(|(_, table, cells)| (table.properties.clone(), cells.is_some())),
                can_group: editor.can_group(),
                view: owner.view(),
                sheet: editor.view(),
                slide,
                slide_count: document.slide_count(),
                selected_slides: editor.selected_slides().to_vec(),
                is_slide_hidden: slide.is_some() && sheet.is_hidden(),
                layout: slide.and_then(|_| document.layout_of(&sheet)),
                sections: document.sections().len(),
                section: slide.and_then(|slide| document.section_of(slide)),
                shows_master_shapes: sheet.shows_master_shapes(),
                transition: editor.transition(),
                can_regroup: editor.can_regroup(),
                can_reroute: editor.can_reroute_connectors(),
                effects: (timing.all().count(), of_shapes.count()),
                comments: if slide.is_some() { editor.comments().len() } else { 0 },
                has_link: editor.link().is_some(),
                master: matches!(editor.view(), SheetRef::Master(_) | SheetRef::Layout(..)).then(|| MasterStatus {
                    can_delete: editor.can_delete_layout(),
                    has_title: editor.has_placeholders(&[PlaceholderKind::Title]),
                    has_text: editor.has_placeholders(&[PlaceholderKind::Body]),
                    has_footers: editor.has_placeholders(&FOOTERS),
                    is_preserved: editor.preserves_master(),
                }),
                has_format,
                options,
                snap,
                tool,
                is_cropping,
                is_editing_points,
                is_editing_chart_data,
                can_edit_points: editor.shape_for_points().is_some(),
                can_merge_shapes: editor.can_merge_shapes(),
                aligns_to_slide: owner.aligns_to_slide(),
                shows_notes: owner.shows_notes(),
                pane: owner.pane(),
                zoom: owner.slide_editor().zoom_factor(),
                is_zoom_to_fit: owner.slide_editor().is_zoom_to_fit(),
                shapes,
            }
        }))
    }

    /// Whether the selection is only pictures.
    pub fn has_pictures(&self) -> bool {
        let is_picture = |shape: &Arc<Shape>| shape.picture_fill().is_some();
        !self.shapes.is_empty() && self.shapes.iter().all(is_picture)
    }

    fn has_diagram_node(&self) -> bool {
        self.diagram.is_some_and(|diagram| diagram.has_node)
    }

    /// Whether a chart is selected.
    pub fn has_chart(&self) -> bool {
        matches!(self.shapes[..], [ref shape] if matches!(shape.content, ShapeContent::Chart { .. }))
    }

    /// Whether the slide can be edited: not in the sorter.
    fn is_sheet_shown(&self) -> bool {
        self.view != EditorView::Sorter
    }

    /// Whether a master, a layout or a master of notes is edited.
    pub fn is_master(&self) -> bool {
        !matches!(self.sheet, SheetRef::Slide(_) | SheetRef::Notes(_))
    }

    /// Whether a command has something to do.
    pub fn is_enabled(&self, command: EditorCommand) -> bool {
        use EditorCommand as C;
        let (has_shapes, has_slide) = (!self.shapes.is_empty(), self.slide.is_some());
        let has_text = self.text.has_text;
        let slides = self.slide_count;
        let is_open = match command {
            // What changes nothing.
            C::NewPresentation | C::Open | C::Save | C::SaveAs | C::Find => return true,
            C::EditAnyway => return self.is_protected,
            C::RecoverPresentations => return self.has_recovery,
            C::MarkAsFinal if self.is_final => return self.is_protected,
            C::SaveTheme => return true,
            C::ExportPdf
            | C::ExportPictures
            | C::ExportSvg
            | C::ExportGif
            | C::ExportVideo
            | C::ExportOutline
            | C::Print => return slides > 0,
            C::ExportSelection => return has_shapes,
            C::Copy => return has_shapes || has_slide,
            C::CopySlide => return has_slide,
            C::SelectAll | C::SelectObjects | C::CopyFormat => return self.is_sheet_shown(),
            C::FirstSlide | C::PreviousSlide => return self.slide.is_some_and(|slide| slide > 0),
            C::NextSlide | C::LastSlide => return self.slide.is_some_and(|slide| slide + 1 < slides),
            C::CollapseSections | C::ExpandSections => return self.sections > 0,
            C::OpenLink => return self.has_link,
            C::PreviousComment | C::NextComment => return self.comments > 0 || slides > 1,
            C::NormalView | C::OutlineView | C::SorterView | C::NotesPageView => return slides > 0,
            C::Spelling
            | C::CheckSpelling
            | C::MasterView
            | C::NotesMasterView
            | C::HandoutMasterView
            | C::CheckAccessibility
            | C::ShowComments
            | C::CommentsPane
            | C::SelectionPane => return true,
            C::ReuseSlides | C::Compare => return !self.is_master(),
            C::ColorView | C::GrayscaleView | C::BlackAndWhiteView => return self.is_sheet_shown(),
            C::ShowRulers | C::ShowGridlines | C::ShowGuides | C::SnapToGrid | C::SmartGuides => {
                return self.is_sheet_shown()
            }
            C::ZoomIn | C::ZoomOut | C::ZoomToFit | C::ZoomTo100 => return true,
            C::VisualBasic => return self.can_run_macros && cfg!(feature = "visual-basic-editor"),
            C::ShowMacros | C::MacroSecurity => return self.can_run_macros,
            C::EnableMacros => return self.are_macros_blocked,
            C::Notes => return has_slide && self.is_sheet_shown(),
            C::CloseMaster => return self.is_master(),
            C::ShowFromStart | C::ShowFromCurrent | C::PresenterView | C::ReadingView | C::RehearseTimings => {
                return slides > 0
            }
            C::PreviewTransition => return has_slide && self.transition.kind != TransitionKind::None,
            C::PreviewAnimations => return self.effects.0 > 0,
            C::SelectTable | C::SelectRow | C::SelectColumn => return self.table.is_some(),
            C::InsertSummaryZoom | C::InsertSlideZoom => has_slide,
            C::InsertSectionZoom => has_slide && self.sections > 0,
            C::ReturnToZoom | C::ZoomTransition | C::ZoomBackground => self.slide_zoom.is_some(),
            C::ResetZoomPicture => self.slide_zoom.as_ref().is_some_and(|zoom| zoom.has_own_picture),
            C::PlayMedia => return has_slide && self.media.as_ref().is_some_and(|media| media.can_play),
            C::AlignToSlide => return self.is_sheet_shown(),
            // What changes the document.
            C::EncryptWithPassword | C::ModifyPassword | C::MarkAsFinal => true,
            C::Undo => self.undo.is_some(),
            C::Redo => self.redo.is_some(),
            C::Cut | C::Delete | C::Duplicate => has_shapes || has_slide,
            C::Paste
            | C::PasteSource
            | C::PasteText
            | C::PastePicture
            | C::InspectDocument
            | C::Replace
            | C::ShowSettings
            | C::SlideSize
            | C::ReplaceFonts => true,
            C::FormatPainter | C::FormatPainterLocked => has_shapes,
            C::PasteFormat => has_shapes && self.has_format,
            C::NewSlide | C::SlidesFromOutline => !self.is_master(),
            C::SaveObject => return self.object.as_ref().is_some_and(|object| object.link.is_none()),
            C::ReplaceObject => self.object.is_some(),
            C::EditObject => self.can_edit_object,
            C::DuplicateSlide | C::HideSlide | C::ResetSlide | C::CutSlide | C::DeleteSlide => has_slide,
            C::MoveSlideUp => self.selected_slides.first().is_some_and(|slide| *slide > 0),
            C::MoveSlideDown => self.selected_slides.last().is_some_and(|slide| slide + 1 < slides),
            C::AddSection | C::TransitionToAll | C::CustomShows => has_slide,
            C::HeaderFooter => has_slide || matches!(self.sheet, SheetRef::NotesMaster | SheetRef::HandoutMaster),
            C::RemoveSection | C::RemoveSectionWithSlides | C::RemoveAllSections => self.section.is_some(),
            C::MoveSectionUp => self.section.is_some_and(|section| section > 0),
            C::MoveSectionDown => self.section.is_some_and(|section| section + 1 < self.sections),
            C::Bold | C::Italic | C::Underline | C::Strikethrough | C::Superscript | C::Subscript => has_text,
            C::SkipSpelling => has_text,
            C::GrowFont | C::ShrinkFont | C::ClearFormatting => has_text,
            C::SentenceCase | C::LowerCase | C::UpperCase | C::EachWordCase | C::ToggleCase => has_text,
            C::AlignTextLeft | C::AlignTextCenter | C::AlignTextRight | C::JustifyText | C::DistributeText => has_text,
            C::Bullets | C::Numbering | C::IncreaseIndent | C::DecreaseIndent => has_text,
            C::MoveParagraphUp | C::MoveParagraphDown => self.is_in_text,
            C::LeftToRight | C::RightToLeft => has_text,
            C::LineSpacing10 | C::LineSpacing15 | C::LineSpacing20 | C::LineSpacing25 | C::LineSpacing30 => has_text,
            C::TextTop | C::TextMiddle | C::TextBottom => has_text,
            C::TextHorizontal | C::TextRotated90 | C::TextRotated270 | C::TextStacked => has_text,
            C::OneColumn | C::TwoColumns | C::ThreeColumns | C::WrapText => has_text && self.table.is_none(),
            C::AutofitNone | C::AutofitText | C::AutofitShape => has_text && self.table.is_none(),
            C::PhotoAlbum => !self.is_master(),
            C::InsertPicture | C::InsertVideo | C::InsertAudio | C::InsertObject | C::InsertSpreadsheet => {
                self.is_sheet_shown()
            }
            C::TextBox | C::VerticalTextBox | C::Freeform | C::Curve | C::Scribble => self.is_sheet_shown(),
            C::Line | C::Arrow | C::ElbowConnector | C::CurvedConnector | C::Eraser => self.is_sheet_shown(),
            C::InsertLink | C::HoverAction => has_shapes,
            C::RemoveLink => self.has_link,
            C::InsertSlideNumber | C::InsertDate => self.is_in_text,
            C::InsertEquation => self.is_sheet_shown(),
            C::EquationProfessional | C::EquationLinear | C::EquationLatex | C::EquationText | C::EquationDisplay => {
                self.equation.is_some()
            }
            C::SwitchRowColumn | C::EditChartData => self.chart.is_some(),
            C::EditChartTitle => self.chart.is_some_and(|chart| chart.has_title_text),
            C::AddNodeAfter | C::AddNodeBefore => self.diagram.is_some(),
            C::AddNodeAbove | C::AddNodeBelow => self.has_diagram_node(),
            C::AddAssistant => self.diagram.is_some_and(|diagram| diagram.format.is_organization_chart),
            C::PromoteNode | C::DemoteNode | C::MoveNodeUp | C::MoveNodeDown => self.has_diagram_node(),
            C::ReverseDiagram => self.diagram.is_some_and(|diagram| diagram.format.can_be_reversed),
            C::ResetDiagram | C::DiagramToText | C::DiagramToShapes | C::DiagramTextPane => self.diagram.is_some(),
            C::DiagramPicture => self.diagram.is_some_and(|diagram| diagram.can_have_picture),
            C::EquationRowAbove
            | C::EquationRowBelow
            | C::EquationColumnLeft
            | C::EquationColumnRight
            | C::DeleteEquationRow
            | C::DeleteEquationColumn => self.equation.is_some_and(|equation| equation.is_in_grid),
            C::BringToFront | C::SendToBack | C::BringForward | C::SendBackward => has_shapes,
            C::Group => self.can_group,
            C::EditPoints => self.is_editing_points || self.can_edit_points,
            C::MergeUnion | C::MergeCombine | C::MergeFragment | C::MergeIntersect | C::MergeSubtract => {
                self.can_merge_shapes
            }
            C::Regroup => self.can_regroup,
            C::RerouteConnectors => self.can_reroute,
            C::Ungroup => self.shapes.iter().any(|shape| shape.is_group() || shape.diagram().is_some()),
            C::AlignLeft | C::AlignCenter | C::AlignRight | C::AlignTop | C::AlignMiddle | C::AlignBottom => has_shapes,
            C::DistributeHorizontally | C::DistributeVertically => {
                self.shapes.len() > 2 || (has_shapes && self.aligns_to_slide)
            }
            C::RotateRight | C::RotateLeft | C::FlipVertical | C::FlipHorizontal => has_shapes && self.table.is_none(),
            C::HideShape | C::LockShape | C::LockAspectRatio => has_shapes,
            C::SetAsDefault => self.default_kind.is_some(),
            C::Crop => self.is_cropping || (self.shapes.len() == 1 && self.has_pictures()),
            C::ChangePicture | C::ResetPicture | C::ResetPictureSize => self.has_pictures(),
            C::CompressPictures | C::SetTransparentColor => self.has_pictures(),
            C::TrimMedia | C::AddBookmark | C::PlayAcrossSlides | C::LoopMedia | C::RewindMedia | C::HideMedia => {
                self.media.is_some()
            }
            C::MuteMedia => self.media.is_some(),
            C::PlayFullScreen => self.media.as_ref().is_some_and(|media| media.has_video),
            C::PlayInBackground => self.media.as_ref().is_some_and(|media| !media.has_video),
            C::InsertRowAbove | C::InsertRowBelow | C::InsertColumnLeft | C::InsertColumnRight => self.table.is_some(),
            C::DeleteRows | C::DeleteColumns | C::DeleteTable | C::DistributeRows => self.table.is_some(),
            C::DistributeColumns | C::HeaderRow | C::TotalRow | C::BandedRows | C::FirstColumn => self.table.is_some(),
            C::LastColumn | C::BandedColumns | C::ClearTable => self.table.is_some(),
            C::MergeCells | C::SplitCells => self.table.as_ref().is_some_and(|(_, has_cells)| *has_cells),
            C::NewComment => has_slide,
            C::DeleteComment | C::DeleteAllComments => self.comments > 0,
            C::AddVerticalGuide | C::AddHorizontalGuide => self.is_sheet_shown(),
            C::FormatPane => self.is_sheet_shown(),
            C::FontOptions | C::ParagraphOptions => has_text,
            C::BulletOptions => has_text && !matches!(self.text.paragraph.bullet, None | Some(Bullet::None)),
            C::SizeOptions | C::AltText => has_shapes,
            C::AnimationPane => has_slide,
            C::DuplicateLayout => matches!(self.sheet, SheetRef::Layout(..)),
            C::DeleteLayout => self.master.is_some_and(|master| master.can_delete),
            C::InsertMaster | C::InsertLayout | C::RenameLayout | C::PreserveMaster => self.master.is_some(),
            C::LayoutTitle | C::LayoutFooters => self.master.is_some(),
            C::LayoutText => matches!(self.sheet, SheetRef::Master(_)),
            C::HideBackgroundGraphics => matches!(self.sheet, SheetRef::Slide(_) | SheetRef::Layout(..)),
            C::AnimationPainter | C::AnimationPainterLocked => self.effects.1 > 0,
            C::RemoveAnimations | C::MoveAnimationEarlier | C::MoveAnimationLater => self.effects.1 > 0,
        };
        is_open && !self.is_read_only
    }

    /// Whether a command that turns something on and off is on.
    pub fn is_checked(&self, command: EditorCommand) -> bool {
        use EditorCommand as C;
        let (characters, paragraph, body) = (&self.text.characters, &self.text.paragraph, &self.text.body);
        let has_text = self.text.has_text;
        let aligned = |alignment| has_text && paragraph.alignment.unwrap_or(TextAlignment::Left) == alignment;
        let anchored = |anchor| has_text && body.anchor.unwrap_or(TextAnchor::Top) == anchor;
        let turned = |direction| has_text && body.vertical.unwrap_or_default() == direction;
        let spaced = |percent| has_text && paragraph.line_spacing == Some(TextSpacing::Percent(percent * 1_000));
        let columns = |count| has_text && body.columns.unwrap_or(1).max(1) == count;
        let table = |flag: fn(&TableProperties) -> bool| self.table.as_ref().is_some_and(|(table, _)| flag(table));
        let plays = |flag: fn(&MediaPlayback) -> bool| self.media.as_ref().is_some_and(|media| flag(&media.playback));
        let all = |is: fn(&Arc<Shape>) -> bool| !self.shapes.is_empty() && self.shapes.iter().all(is);
        match command {
            C::Bold => characters.bold == Some(true),
            C::Italic => characters.italic == Some(true),
            C::Underline => characters.underline.is_some_and(|underline| underline != UnderlineKind::None),
            C::Strikethrough => characters.strike.is_some_and(|strike| strike != StrikeKind::None),
            C::Superscript => characters.baseline.is_some_and(|baseline| baseline > 0),
            C::Subscript => characters.baseline.is_some_and(|baseline| baseline < 0),
            C::AlignTextLeft => aligned(TextAlignment::Left),
            C::AlignTextCenter => aligned(TextAlignment::Center),
            C::AlignTextRight => aligned(TextAlignment::Right),
            C::JustifyText => aligned(TextAlignment::Justify),
            C::DistributeText => aligned(TextAlignment::Distribute),
            C::Bullets => matches!(paragraph.bullet, Some(Bullet::Character(_) | Bullet::Picture(_))),
            C::Numbering => matches!(paragraph.bullet, Some(Bullet::Auto { .. })),
            C::LeftToRight => has_text && paragraph.right_to_left != Some(true),
            C::RightToLeft => paragraph.right_to_left == Some(true),
            C::LineSpacing10 => spaced(100),
            C::LineSpacing15 => spaced(150),
            C::LineSpacing20 => spaced(200),
            C::LineSpacing25 => spaced(250),
            C::LineSpacing30 => spaced(300),
            C::TextTop => anchored(TextAnchor::Top),
            C::TextMiddle => anchored(TextAnchor::Center),
            C::TextBottom => anchored(TextAnchor::Bottom),
            C::TextHorizontal => turned(VerticalText::Horizontal),
            C::TextRotated90 => turned(VerticalText::Rotated90),
            C::TextRotated270 => turned(VerticalText::Rotated270),
            C::TextStacked => turned(VerticalText::Stacked),
            C::OneColumn => columns(1),
            C::TwoColumns => columns(2),
            C::ThreeColumns => columns(3),
            C::AutofitNone => has_text && matches!(body.autofit, None | Some(Autofit::None)),
            C::AutofitText => matches!(body.autofit, Some(Autofit::Shrink { .. })),
            C::AutofitShape => matches!(body.autofit, Some(Autofit::Shape)),
            C::WrapText => has_text && body.wrap != Some(TextWrap::None),
            C::FormatPainter => matches!(self.tool, EditorTool::FormatPainter { .. }),
            C::AnimationPainter => matches!(self.tool, EditorTool::AnimationPainter { .. }),
            C::HideSlide => self.is_slide_hidden,
            C::SelectObjects => self.tool == EditorTool::Select,
            C::TextBox => self.tool == EditorTool::TextBox { is_vertical: false },
            C::VerticalTextBox => self.tool == EditorTool::TextBox { is_vertical: true },
            C::Freeform => self.tool == EditorTool::Freeform,
            C::Curve => self.tool == EditorTool::Curve,
            C::Scribble => self.tool == EditorTool::Scribble,
            C::Eraser => self.tool == EditorTool::Eraser,
            C::EquationText => self.equation.is_some_and(|equation| equation.is_text),
            C::EquationDisplay => self.equation.is_some_and(|equation| equation.is_display),
            C::AlignToSlide => self.aligns_to_slide,
            C::HideShape => all(|shape| shape.is_hidden),
            C::LockShape => all(|shape| shape.is_locked(ShapeLock::Move)),
            C::LockAspectRatio => all(|shape| shape.is_locked(ShapeLock::ChangeAspect)),
            C::Crop => self.is_cropping,
            C::EditPoints => self.is_editing_points,
            C::ReturnToZoom => self.slide_zoom.as_ref().is_some_and(|zoom| zoom.returns),
            C::ZoomTransition => self.slide_zoom.as_ref().is_some_and(|zoom| zoom.duration.is_some()),
            C::ZoomBackground => self.slide_zoom.as_ref().is_some_and(|zoom| zoom.shows_background),
            C::PlayMedia => self.media.as_ref().is_some_and(|media| media.is_playing),
            C::PlayInBackground => self.media.as_ref().is_some_and(|media| media.is_in_background),
            C::PlayAcrossSlides => plays(|playback| playback.slides > 1),
            C::LoopMedia => plays(|playback| playback.is_looped),
            C::RewindMedia => plays(|playback| playback.rewinds),
            C::HideMedia => plays(|playback| playback.is_hidden),
            C::PlayFullScreen => plays(|playback| playback.is_full_screen),
            C::MuteMedia => plays(|playback| playback.is_mute),
            C::HeaderRow => table(|table| table.first_row),
            C::TotalRow => table(|table| table.last_row),
            C::BandedRows => table(|table| table.banded_rows),
            C::FirstColumn => table(|table| table.first_column),
            C::LastColumn => table(|table| table.last_column),
            C::BandedColumns => table(|table| table.banded_columns),
            C::NormalView => self.view == EditorView::Normal && !self.is_master(),
            C::OutlineView => self.view == EditorView::Outline && !self.is_master(),
            C::SorterView => self.view == EditorView::Sorter,
            C::NotesPageView => matches!(self.sheet, SheetRef::Notes(_)),
            C::MasterView => matches!(self.sheet, SheetRef::Master(_) | SheetRef::Layout(..)),
            C::NotesMasterView => self.sheet == SheetRef::NotesMaster,
            C::HandoutMasterView => self.sheet == SheetRef::HandoutMaster,
            C::PreserveMaster => self.master.is_some_and(|master| master.is_preserved),
            C::LayoutTitle => self.master.is_some_and(|master| master.has_title),
            C::LayoutText => self.master.is_some_and(|master| master.has_text),
            C::LayoutFooters => self.master.is_some_and(|master| master.has_footers),
            C::ColorView => self.options.colors == SheetColors::Own,
            C::GrayscaleView => self.options.colors == SheetColors::Grayscale,
            C::BlackAndWhiteView => self.options.colors == SheetColors::BlackAndWhite,
            C::ShowRulers => self.options.shows_rulers,
            C::ShowGridlines => self.options.shows_grid,
            C::ShowGuides => self.options.shows_guides,
            C::ShowComments => self.options.shows_comments,
            C::Spelling => self.pane == Some(EditorPane::Spelling),
            C::CheckAccessibility => self.pane == Some(EditorPane::Accessibility),
            C::CheckSpelling => self.options.checks_spelling,
            C::MarkAsFinal => self.is_final,
            C::SkipSpelling => characters.no_proof == Some(true),
            C::SnapToGrid => self.snap.grid.is_some(),
            C::SmartGuides => self.snap.to_shapes,
            C::Notes => self.shows_notes,
            C::ZoomToFit => self.is_zoom_to_fit,
            C::FormatPane => self.pane == Some(EditorPane::Format),
            C::AnimationPane => self.pane == Some(EditorPane::Animation),
            C::CommentsPane => self.pane == Some(EditorPane::Comments),
            C::SelectionPane => self.pane == Some(EditorPane::Selection),
            C::ReuseSlides => self.pane == Some(EditorPane::Reuse),
            C::Compare => self.pane == Some(EditorPane::Compare),
            C::EditChartData => self.is_editing_chart_data,
            C::DiagramTextPane => self.pane == Some(EditorPane::DiagramText),
            C::ReverseDiagram => self.diagram.is_some_and(|diagram| diagram.format.is_reversed),
            C::HideBackgroundGraphics => !self.shows_master_shapes,
            _ => false,
        }
    }

    /// Whether a command turns something on and off, so a menu and a ribbon show its state.
    pub fn is_toggle(command: EditorCommand) -> bool {
        use EditorCommand as C;
        matches!(
            command,
            C::Bold
                | C::Italic
                | C::Underline
                | C::Strikethrough
                | C::Superscript
                | C::Subscript
                | C::AlignTextLeft
                | C::AlignTextCenter
                | C::AlignTextRight
                | C::JustifyText
                | C::DistributeText
                | C::Bullets
                | C::Numbering
                | C::LeftToRight
                | C::RightToLeft
                | C::LineSpacing10
                | C::LineSpacing15
                | C::LineSpacing20
                | C::LineSpacing25
                | C::LineSpacing30
                | C::TextTop
                | C::TextMiddle
                | C::TextBottom
                | C::TextHorizontal
                | C::TextRotated90
                | C::TextRotated270
                | C::TextStacked
                | C::OneColumn
                | C::TwoColumns
                | C::ThreeColumns
                | C::AutofitNone
                | C::AutofitText
                | C::AutofitShape
                | C::WrapText
                | C::FormatPainter
                | C::AnimationPainter
                | C::EquationText
                | C::EquationDisplay
                | C::HideSlide
                | C::AlignToSlide
                | C::HideShape
                | C::LockShape
                | C::LockAspectRatio
                | C::Crop
                | C::EditPoints
                | C::HeaderRow
                | C::TotalRow
                | C::BandedRows
                | C::FirstColumn
                | C::LastColumn
                | C::BandedColumns
                | C::NormalView
                | C::OutlineView
                | C::ReturnToZoom
                | C::ZoomTransition
                | C::ZoomBackground
                | C::PlayMedia
                | C::PlayInBackground
                | C::PlayAcrossSlides
                | C::LoopMedia
                | C::RewindMedia
                | C::HideMedia
                | C::PlayFullScreen
                | C::MuteMedia
                | C::SorterView
                | C::NotesPageView
                | C::MasterView
                | C::PreserveMaster
                | C::LayoutTitle
                | C::LayoutText
                | C::LayoutFooters
                | C::NotesMasterView
                | C::HandoutMasterView
                | C::ColorView
                | C::GrayscaleView
                | C::BlackAndWhiteView
                | C::ShowRulers
                | C::ShowGridlines
                | C::ShowGuides
                | C::ShowComments
                | C::Spelling
                | C::CheckAccessibility
                | C::Compare
                | C::CheckSpelling
                | C::MarkAsFinal
                | C::SkipSpelling
                | C::SnapToGrid
                | C::SmartGuides
                | C::Notes
                | C::ZoomToFit
                | C::FormatPane
                | C::AnimationPane
                | C::CommentsPane
                | C::SelectionPane
                | C::ReuseSlides
                | C::EditChartData
                | C::DiagramTextPane
                | C::ReverseDiagram
                | C::HideBackgroundGraphics
        )
    }
}
