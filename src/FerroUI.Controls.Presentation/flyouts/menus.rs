//! The menus of a ribbon: commands that belong together, and choices that are best read.

use super::slides::has_transition_options;
use crate::canvas::EditorTool;
use crate::commands::EditorCommand as C;
use crate::editor::menus::{commands, merge_menu, paste_menu, Entry};
use crate::editor::{EditorStatus, FormatSection, PresentationEditor};
use crate::flyouts::EditorFlyout as F;
use crate::show::ShowPreview;
use ferroui_drawingml::color::{DrawingColor, SchemeColor};
use ferroui_drawingml::line::Line;
use ferroui_drawingml::properties::BlackWhiteMode;
use ferroui_drawingml::table::BorderSides;
use ferroui_drawingml::text::CharacterProperties;
use ferroui_openxml::units::{EMU_PER_INCH, EMU_PER_POINT};
use ferroui_openxml_math::Alphabet;
use ferroui_presentation::edit::{sound_title, Editor, EffectTrigger, MediaStart, SoundChoice};
use ferroui_presentation::model::MediaBookmark;
use ferroui_presentation::model::{PlaceholderKind, SheetRef, SizeMode};
use ferroui_presentation::show::SOUNDS;
use ferroui_presentation::timing::Trigger;
use ferroui_presentation::transition::TransitionSound;
use std::rc::Rc;

/// An entry that changes something.
fn edit(name: impl Into<String>, is_on: bool, edit: impl Fn(&mut Editor) + 'static) -> Entry {
    let run = move |this: &PresentationEditor| {
        if let Some(session) = this.session() {
            session.edit(|editor| edit(editor));
        }
    };
    Entry::Other(name.into(), is_on, Rc::new(run))
}

fn pane(name: &str, section: FormatSection) -> Entry {
    let run = move |this: &PresentationEditor| {
        this.show_format(section);
    };
    Entry::Other(name.to_owned(), false, Rc::new(run))
}

fn character_spacing(editor: &PresentationEditor) -> Vec<Entry> {
    const SPACINGS: [(&str, i32); 5] =
        [("Very Tight", -300), ("Tight", -150), ("Normal", 0), ("Loose", 300), ("Very Loose", 600)];
    let now = editor.status().map(|status| status.text.characters.spacing.unwrap_or(0));
    let all = SPACINGS.iter().map(|(name, spacing)| {
        let spacing = *spacing;
        edit(*name, now == Some(spacing), move |editor| {
            let properties = CharacterProperties { spacing: Some(spacing), ..CharacterProperties::default() };
            editor.format_characters("Character Spacing", &properties);
        })
    });
    all.chain([Entry::Line, pane("More Spacing…", FormatSection::Font)]).collect()
}

/// The alphabets of the letters of an equation.
fn alphabets(editor: &PresentationEditor) -> Vec<Entry> {
    let current = editor.session().and_then(|session| session.read(|editor| editor.equation_alphabet()));
    let known = [
        ("Normal", None),
        ("Script", Some(Alphabet::Script)),
        ("Fraktur", Some(Alphabet::Fraktur)),
        ("Double-Struck", Some(Alphabet::DoubleStruck)),
        ("Sans Serif", Some(Alphabet::SansSerif)),
        ("Monospace", Some(Alphabet::Monospace)),
    ];
    let entry = |(name, alphabet)| {
        edit(name, current == alphabet, move |editor: &mut Editor| {
            editor.set_equation_alphabet(alphabet);
        })
    };
    known.into_iter().map(entry).collect()
}

/// The sounds a transition can have.
fn transition_sounds(editor: &PresentationEditor) -> Vec<Entry> {
    let now = editor.status().and_then(|status| status.transition.sound.clone());
    let (own, is_looped) = match &now {
        Some(TransitionSound::Play { name, is_looped, .. }) => (Some(sound_title(name)), *is_looped),
        _ => (None, false),
    };
    // A new sound is heard, as there is no other way to know how it is.
    let choice = |name: &str, is_on, choice: SoundChoice| {
        let run = move |this: &PresentationEditor| {
            if let Some(session) = this.session().filter(|_| !this.is_locked()) {
                session.edit(|editor| editor.set_transition_sound(&choice));
                this.play(ShowPreview::Transition);
            }
        };
        Entry::Other(name.to_owned(), is_on, Rc::new(run))
    };
    let mut menu = vec![
        choice("[No Sound]", now.is_none(), SoundChoice::None),
        choice("[Stop Previous Sound]", now == Some(TransitionSound::Stop), SoundChoice::StopPrevious),
        Entry::Line,
    ];
    if let Some(own) = own.as_ref().filter(|own| SOUNDS.iter().all(|sound| sound.name != *own)) {
        menu.push(Entry::Other(own.clone(), true, Rc::new(|_| {})));
    }
    let known = SOUNDS.iter().map(|sound| (sound.name, own.as_deref() == Some(sound.name)));
    menu.extend(known.map(|(name, is_on)| choice(name, is_on, SoundChoice::BuiltIn(name))));
    let other = |this: &PresentationEditor| {
        this.choose_sound(|editor, sound| editor.set_transition_sound(&sound));
    };
    menu.extend([Entry::Other("Other Sound…".to_owned(), false, Rc::new(other)), Entry::Line]);
    menu.push(edit("Loop Until Next Sound", is_looped, move |editor| {
        editor.change_transition(false, |transition| {
            if let Some(TransitionSound::Play { is_looped, .. }) = &mut transition.sound {
                *is_looped = !*is_looped;
            }
        });
    }));
    menu
}

fn slide_sizes(editor: &PresentationEditor) -> Vec<Entry> {
    const SIZES: [(&str, i64, i64); 2] = [("Standard (4:3)", 10, 75), ("Widescreen (16:9)", 13_333, 75)];
    let now = editor.session().map(|session| session.read(|editor| editor.document().slide_size()));
    let all = SIZES.iter().map(|(name, width, height)| {
        let width = if *width > 100 { 12_192_000 } else { width * EMU_PER_INCH };
        let size = (width, height * EMU_PER_INCH / 10);
        edit(*name, now == Some(size), move |editor| {
            editor.set_slide_size(size.0, size.1, SizeMode::Fit);
        })
    });
    all.chain([Entry::Line, C::SlideSize.into()]).collect()
}

/// The places a layout can have. The one that is chosen is drawn on it.
fn placeholders(editor: &PresentationEditor) -> Vec<Entry> {
    const KINDS: [(&str, PlaceholderKind, bool); 9] = [
        ("Content", PlaceholderKind::Object, false),
        ("Content (Vertical)", PlaceholderKind::Object, true),
        ("Text", PlaceholderKind::Body, false),
        ("Text (Vertical)", PlaceholderKind::Body, true),
        ("Picture", PlaceholderKind::Picture, false),
        ("Chart", PlaceholderKind::Chart, false),
        ("Table", PlaceholderKind::Table, false),
        ("SmartArt", PlaceholderKind::Diagram, false),
        ("Media", PlaceholderKind::Media, false),
    ];
    let now = editor.status().map(|status| status.tool);
    let entry = |(name, kind, is_vertical): (&str, PlaceholderKind, bool)| {
        let tool = EditorTool::Placeholder { kind, is_vertical };
        let is_on = now.as_ref() == Some(&tool);
        let run = move |this: &PresentationEditor| {
            this.take_tool(tool.clone());
        };
        Entry::Other(name.to_owned(), is_on, Rc::new(run))
    };
    KINDS.into_iter().map(entry).collect()
}

fn borders() -> Vec<Entry> {
    let none = BorderSides::default();
    let all = BorderSides { inside_horizontal: true, inside_vertical: true, ..BorderSides::OUTSIDE };
    let sides = [
        ("All Borders", all, true),
        ("Outside Borders", BorderSides::OUTSIDE, true),
        ("Inside Borders", BorderSides::INSIDE, true),
        ("No Border", all, false),
        ("", none, false),
        ("Top Border", BorderSides { top: true, ..none }, true),
        ("Bottom Border", BorderSides { bottom: true, ..none }, true),
        ("Left Border", BorderSides { left: true, ..none }, true),
        ("Right Border", BorderSides { right: true, ..none }, true),
        ("", none, false),
        ("Inside Horizontal Border", BorderSides { inside_horizontal: true, ..none }, true),
        ("Inside Vertical Border", BorderSides { inside_vertical: true, ..none }, true),
        ("Diagonal Down Border", BorderSides { falling: true, ..none }, true),
        ("Diagonal Up Border", BorderSides { rising: true, ..none }, true),
    ];
    let entry = |(name, sides, is_drawn): (&str, BorderSides, bool)| match name {
        "" => Entry::Line,
        name => edit(name, false, move |editor| {
            let line = Line::solid(DrawingColor::scheme(SchemeColor::Text1), EMU_PER_POINT);
            editor.set_borders(sides, is_drawn.then_some(&line));
        }),
    };
    sides.into_iter().map(entry).collect()
}

/// What starts the effects of the selected shapes.
fn starts(editor: &PresentationEditor) -> Vec<Entry> {
    const STARTS: [(&str, Trigger); 3] =
        [("On Click", Trigger::Click), ("With Previous", Trigger::With), ("After Previous", Trigger::After)];
    let now = editor
        .session()
        .and_then(|session| session.read(|editor| editor.selected_effects().first().map(|effect| effect.trigger)));
    let entry = |(name, trigger): (&str, Trigger)| {
        edit(name, now == Some(trigger), move |editor| {
            editor.change_effects_of_selected("Start", |effect| effect.trigger = trigger);
        })
    };
    STARTS.into_iter().map(entry).collect()
}

/// What can start the selected sound or video.
pub(crate) fn media_starts(editor: &PresentationEditor) -> Vec<Entry> {
    let now = editor.status().and_then(|status| status.media).map(|media| media.playback.start);
    let entry = |start: MediaStart| {
        edit(start.name(), now == Some(start), move |editor| {
            editor.change_media_playback("Start", |playback| playback.start = start);
        })
    };
    MediaStart::ALL.into_iter().map(entry).collect()
}

/// What a shape can look like without colors. The first one leaves it to the view.
fn tones(editor: &PresentationEditor) -> Vec<Entry> {
    use BlackWhiteMode as M;
    const TONES: [(&str, M); 10] = [
        ("Automatic", M::Automatic),
        ("Grayscale", M::Gray),
        ("Light Grayscale", M::LightGray),
        ("Inverse Grayscale", M::InverseGray),
        ("Gray with White Fill", M::GrayWhite),
        ("Black with Grayscale Fill", M::BlackGray),
        ("Black with White Fill", M::BlackWhite),
        ("Black", M::Black),
        ("White", M::White),
        ("Don't Show", M::Hidden),
    ];
    let now = editor.session().and_then(|session| session.read(Editor::selected_tones));
    let entry = |(name, mode): (&str, M)| {
        edit(name, now == Some(mode), move |editor| {
            editor.set_tones(mode);
        })
    };
    let mut menu: Vec<_> = TONES.into_iter().map(entry).collect();
    menu.insert(1, Entry::Line);
    menu
}

fn media_volumes(editor: &PresentationEditor) -> Vec<Entry> {
    const VOLUMES: [(&str, f64); 3] = [("Low", 0.3), ("Medium", 0.6), ("High", 1.0)];
    let now = editor.status().and_then(|status| status.media).map(|media| media.playback);
    let now = now.filter(|playback| !playback.is_mute).map(|playback| playback.volume);
    let entry = |(name, volume): (&str, f64)| {
        edit(name, now.is_some_and(|now| (now - volume).abs() < 0.01), move |editor| {
            editor.change_media_playback("Volume", |playback| (playback.volume, playback.is_mute) = (volume, false));
        })
    };
    VOLUMES.into_iter().map(entry).chain([C::MuteMedia.into()]).collect()
}

/// The bookmarks of the selected sound or video, which are removed.
fn bookmarks(editor: &PresentationEditor) -> Vec<Entry> {
    let bookmarks = editor.session().map(|session| session.read(Editor::media_bookmarks)).unwrap_or_default();
    let entry = |bookmark: MediaBookmark| {
        let (minutes, seconds) = ((bookmark.time / 60_000.0).floor(), bookmark.time % 60_000.0 / 1_000.0);
        edit(format!("{} ({minutes:02}:{seconds:05.2})", bookmark.name), false, move |editor| {
            editor.remove_bookmark(&bookmark.name);
        })
    };
    bookmarks.into_iter().map(entry).collect()
}

fn triggers(editor: &PresentationEditor) -> Vec<Entry> {
    let Some(session) = editor.session() else { return Vec::new() };
    session.read(|editor| {
        let now = editor.effect_trigger();
        let entry = |name: String, trigger: EffectTrigger| {
            edit(name, now.as_ref() == Some(&trigger), move |editor| {
                editor.set_effect_trigger(Some(trigger.clone()));
            })
        };
        let (mut shapes, mut bookmarks) = (Vec::new(), Vec::new());
        for shape in &editor.sheet().shapes {
            shapes.push(entry(shape.name.to_string(), EffectTrigger { shape: shape.id, bookmark: None }));
            for bookmark in shape.media().into_iter().flat_map(|media| media.bookmarks) {
                let name = format!("{}: {}", shape.name, bookmark.name);
                bookmarks.push(entry(name, EffectTrigger { shape: shape.id, bookmark: Some(bookmark.name) }));
            }
        }
        let none = edit("In the Order of the Slide", now.is_none(), |editor| {
            editor.set_effect_trigger(None);
        });
        let mut menu = vec![none, Entry::Menu("On Click of", shapes)];
        if !bookmarks.is_empty() {
            menu.push(Entry::Menu("On Bookmark", bookmarks));
        }
        menu
    })
}

impl PresentationEditor {
    /// The entries of a flyout that is a menu; `None` for one with pictures.
    pub(crate) fn flyout_menu(&self, flyout: F) -> Option<Vec<Entry>> {
        let align = || {
            let mut align = commands(&[C::AlignLeft, C::AlignCenter, C::AlignRight]);
            align.push(Entry::Line);
            align.extend(commands(&[C::AlignTop, C::AlignMiddle, C::AlignBottom]));
            align.push(Entry::Line);
            align.extend(commands(&[C::DistributeHorizontally, C::DistributeVertically]));
            align.push(Entry::Line);
            align.extend(commands(&[C::AlignToSlide]));
            align
        };
        let rotate = || {
            let mut rotate = commands(&[C::RotateRight, C::RotateLeft, C::FlipVertical, C::FlipHorizontal]);
            rotate.extend([Entry::Line, pane("More Rotation Options…", FormatSection::Size)]);
            rotate
        };
        Some(match flyout {
            F::PasteOptions => paste_menu(),
            F::LineSpacing => {
                let steps = [C::LineSpacing10, C::LineSpacing15, C::LineSpacing20, C::LineSpacing25, C::LineSpacing30];
                let mut menu = commands(&steps);
                menu.extend([Entry::Line, pane("Line Spacing Options…", FormatSection::Paragraph)]);
                menu
            }
            F::CharacterSpacing => character_spacing(self),
            F::ChangeCase => commands(&[C::SentenceCase, C::LowerCase, C::UpperCase, C::EachWordCase, C::ToggleCase]),
            F::TextDirection => {
                let mut menu = commands(&[C::TextHorizontal, C::TextRotated90, C::TextRotated270, C::TextStacked]);
                menu.push(Entry::Line);
                menu.extend(commands(&[C::LeftToRight, C::RightToLeft]));
                menu
            }
            F::AlignText => {
                let mut menu = commands(&[C::TextTop, C::TextMiddle, C::TextBottom]);
                menu.push(Entry::Line);
                menu.extend(commands(&[C::AutofitNone, C::AutofitText, C::AutofitShape, C::WrapText]));
                menu
            }
            F::TextColumns => commands(&[C::OneColumn, C::TwoColumns, C::ThreeColumns]),
            F::Arrange => {
                let mut menu = commands(&[C::BringToFront, C::SendToBack, C::BringForward, C::SendBackward]);
                menu.push(Entry::Line);
                menu.extend(commands(&[C::Group, C::Ungroup, C::Regroup]));
                menu.extend([Entry::Line, Entry::Menu("Align", align()), Entry::Menu("Rotate", rotate())]);
                menu.extend([Entry::Line, C::SelectionPane.into()]);
                menu
            }
            F::AlignShapes => align(),
            F::GroupShapes => commands(&[C::Group, C::Ungroup, C::Regroup]),
            F::MergeShapes => merge_menu(),
            F::RotateShapes => rotate(),
            F::BringForward => commands(&[C::BringForward, C::BringToFront]),
            F::SendBackward => commands(&[C::SendBackward, C::SendToBack]),
            F::Sections => {
                let mut menu = commands(&[C::AddSection]);
                let status = self.status();
                if let Some(section) = status.and_then(|status| status.section) {
                    let rename = move |this: &Self| {
                        this.ask_for_section(Some(section));
                    };
                    menu.push(Entry::Other("Rename Section…".to_owned(), false, Rc::new(rename)));
                }
                menu.extend(commands(&[C::RemoveSection, C::RemoveAllSections]));
                menu.push(Entry::Line);
                menu.extend(commands(&[C::CollapseSections, C::ExpandSections]));
                menu
            }
            F::SlideSize => slide_sizes(self),
            F::TransitionSound => transition_sounds(self),
            F::InsertPlaceholder => placeholders(self),
            F::SelectCells => commands(&[C::SelectTable, C::SelectColumn, C::SelectRow]),
            F::DeleteCells => commands(&[C::DeleteColumns, C::DeleteRows, C::DeleteTable]),
            F::Borders => borders(),
            F::ResetPicture => commands(&[C::ResetPicture, C::ResetPictureSize]),
            F::AnimationStart => starts(self),
            F::InsertZoom => commands(&[C::InsertSummaryZoom, C::InsertSectionZoom, C::InsertSlideZoom]),
            F::MediaStart => media_starts(self),
            F::RemoveBookmark => bookmarks(self),
            F::MediaVolume => media_volumes(self),
            F::ShapeTones => tones(self),
            F::AnimationTrigger => triggers(self),
            F::Guides => {
                let mut menu = commands(&[C::ShowGuides, C::AddVerticalGuide, C::AddHorizontalGuide]);
                menu.push(Entry::Line);
                menu.extend(commands(&[C::SmartGuides, C::SnapToGrid]));
                menu
            }
            F::SelectObjects => commands(&[C::SelectAll, C::SelectObjects, C::SelectionPane]),
            F::DeleteComments => commands(&[C::DeleteComment, C::DeleteAllComments]),
            F::Replace => commands(&[C::Replace, C::ReplaceFonts]),
            F::EquationAlphabets => alphabets(self),
            F::ChartElements => super::charts::elements(self),
            F::ChartParts => super::charts::parts(self),
            F::AddNode => super::diagrams::nodes(),
            F::DiagramBranch => super::diagrams::branches(self),
            F::ConvertDiagram => commands(&[C::DiagramToText, C::DiagramToShapes]),
            _ => return None,
        })
    }

    /// Whether a flyout has anything for what is selected.
    pub fn is_flyout_enabled(&self, flyout: F) -> bool {
        self.status().is_some_and(|status| status.is_flyout_enabled(flyout))
    }
}

impl EditorStatus {
    /// Whether a flyout has something for what is selected.
    pub fn is_flyout_enabled(&self, flyout: F) -> bool {
        let status = self;
        let has = |commands: &[C]| commands.iter().any(|command| status.is_enabled(*command));
        let is_open = !status.is_read_only;
        let on_slide = is_open && status.slide.is_some();
        let has_shapes = is_open && !status.shapes.is_empty();
        match flyout {
            F::NewSlide => has(&[C::NewSlide]),
            F::Layouts => on_slide && status.slide_count > 0,
            F::Themes | F::ThemeColors | F::ThemeFonts | F::Backgrounds | F::SlideSize => is_open,
            F::InsertPlaceholder => is_open && matches!(status.sheet, SheetRef::Layout(..)),
            F::Transitions | F::TransitionSound => on_slide,
            F::TransitionOptions => on_slide && has_transition_options(status.transition.kind),
            F::Animations | F::AddAnimation => on_slide && has_shapes,
            F::AnimationOptions | F::AnimationStart | F::AnimationTrigger => has(&[C::RemoveAnimations]),
            F::Shapes | F::WordArt | F::Table => is_open,
            F::Languages => has(&[C::SkipSpelling]),
            F::InsertChart => is_open,
            F::ChartKinds | F::ChartElements | F::ChartLayouts | F::ChartColors | F::ChartStyles | F::ChartParts => {
                is_open && status.chart.is_some()
            }
            F::InsertDiagram => is_open,
            F::DiagramLayouts | F::DiagramStyles | F::DiagramColors => is_open && status.diagram.is_some(),
            F::AddNode => has(&[C::AddNodeAfter]),
            F::DiagramBranch => {
                is_open && status.diagram.is_some_and(|diagram| diagram.format.branch.is_some() && diagram.has_node)
            }
            F::ConvertDiagram => has(&[C::DiagramToShapes]),
            F::TextToDiagram => is_open && status.can_become_diagram,
            F::EquationAlphabets => is_open && status.equation.is_some(),
            F::Equations
            | F::EquationSymbols
            | F::EquationFractions
            | F::EquationScripts
            | F::EquationRadicals
            | F::EquationIntegrals
            | F::EquationOperators
            | F::EquationBrackets
            | F::EquationFunctions
            | F::EquationAccents
            | F::EquationLimits
            | F::EquationArrows
            | F::EquationMatrices => has(&[C::InsertEquation]),
            F::ChangeShape => has_shapes && status.table.is_none() && !status.has_chart(),
            F::ShapeStyles => has_shapes && status.table.is_none() && !status.has_chart(),
            // Graphics in a frame look as the view says.
            F::ShapeTones => has_shapes && status.table.is_none() && status.chart.is_none() && status.diagram.is_none(),
            F::ShapeFill | F::ShapeOutline | F::ShapeEffects => has_shapes && status.table.is_none(),
            F::TextStyles
            | F::TextEffects
            | F::TextTransform
            | F::FontColor
            | F::TextOutline
            | F::Highlight
            | F::Bullets
            | F::Numbering => has(&[C::Bold]),
            F::Symbols => is_open && status.is_in_text,
            F::TableStyles | F::CellShading | F::Borders => is_open && status.table.is_some(),
            F::PictureStyles | F::PictureCorrections | F::PictureColor | F::PictureTransparency => {
                is_open && status.has_pictures()
            }
            F::InsertZoom => has(&[C::InsertSlideZoom]),
            F::MediaStart | F::MediaVolume => is_open && status.media.is_some(),
            F::RemoveBookmark => is_open && status.media.as_ref().is_some_and(|media| media.has_bookmarks),
            F::CharacterSpacing => has(&[C::Bold]),
            // A menu is there for its commands.
            F::PasteOptions => has(&[C::Paste]),
            F::LineSpacing => has(&[C::LineSpacing10]),
            F::ChangeCase => has(&[C::UpperCase]),
            F::TextDirection => has(&[C::TextHorizontal]),
            F::AlignText => has(&[C::TextTop]),
            F::TextColumns => has(&[C::OneColumn]),
            F::Arrange | F::SelectObjects | F::Guides | F::Replace => is_open,
            F::AlignShapes => has(&[C::AlignLeft]),
            F::GroupShapes => has(&[C::Group, C::Ungroup, C::Regroup]),
            F::MergeShapes => has(&[C::MergeUnion]),
            F::RotateShapes => has(&[C::RotateLeft]),
            F::BringForward => has(&[C::BringForward]),
            F::SendBackward => has(&[C::SendBackward]),
            F::Sections => has(&[C::AddSection]),
            F::SelectCells | F::DeleteCells => has(&[C::SelectTable]),
            F::ResetPicture => has(&[C::ResetPicture]),
            F::DeleteComments => has(&[C::DeleteComment, C::DeleteAllComments]),
        }
    }
}
