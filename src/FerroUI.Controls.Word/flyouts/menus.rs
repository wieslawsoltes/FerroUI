//! The menus of a ribbon: commands that belong together, and choices that are best read.

use super::WordFlyout as F;
use crate::charts;
use crate::commands::{cell_props, WordCommand as C};
use crate::look;
use crate::menus::{commands, Entry};
use crate::session::{PageFlow, ViewOptions, WordSession, WordView};
use crate::word_editor::{WordEditor, ZoomMode};
use ferroui_word_model::cite::CitationStyle;
use ferroui_word_model::edit::{
    Case, DropCapLook, Editor, Format, PageNumberPlace, SectionScope, Side,
};
use ferroui_word_model::{
    Anchor, AnchorAlign, Border, Color, DocumentProperty, DropCap, HorizontalBase, Justification,
    LineNumberRestart, LineNumbers, LineRule, PageSize, ParagraphProps, Place, TextDirection,
    VerticalBase,
};
use std::rc::Rc;

/// An entry that changes the document.
fn edit(name: impl Into<String>, is_on: bool, edit: impl Fn(&mut Editor) + 'static) -> Entry {
    let run = move |this: &WordEditor| {
        if this.is_read_only() {
            return;
        }
        if let Some(session) = this.session() {
            session.edit(|editor| edit(editor));
        }
        this.canvas().focus();
    };
    Entry::Other(name.into(), is_on, Rc::new(run))
}

/// An entry that changes how the document is shown.
fn view(name: &str, is_on: bool, change: impl Fn(&mut ViewOptions) + 'static) -> Entry {
    let run = move |this: &WordEditor| {
        if let Some(session) = this.session() {
            let mut options = session.view_options();
            change(&mut options);
            session.set_view_options(options);
        }
    };
    Entry::Other(name.to_owned(), is_on, Rc::new(run))
}

/// Groups of entries with lines between them.
pub(super) fn groups(groups: impl IntoIterator<Item = Vec<Entry>>) -> Vec<Entry> {
    let mut all: Vec<Entry> = Vec::new();
    for group in groups {
        if !all.is_empty() && !group.is_empty() {
            all.push(Entry::Line);
        }
        all.extend(group);
    }
    all
}

fn cases() -> Vec<Entry> {
    const CASES: [(&str, Case); 5] = [
        ("Sentence case.", Case::Sentence),
        ("lowercase", Case::Lower),
        ("UPPERCASE", Case::Upper),
        ("Capitalize Each Word", Case::Title),
        ("tOGGLE cASE", Case::Toggle),
    ];
    let entry = |(name, case): (&str, Case)| {
        edit(name, false, move |editor| {
            editor.change_case(case);
        })
    };
    CASES.map(entry).into()
}

fn line_spacings(session: &WordSession) -> Vec<Entry> {
    let paragraph = session.ask(Editor::format).paragraph;
    let is_auto = paragraph.line_rule.unwrap_or(LineRule::Auto) == LineRule::Auto;
    let now = is_auto.then_some(paragraph.line.unwrap_or(240));
    let lines = [
        ("1.0", 240),
        ("1.15", 276),
        ("1.5", 360),
        ("2.0", 480),
        ("2.5", 600),
        ("3.0", 720),
    ];
    let lines = lines.map(|(name, line)| {
        edit(name, now == Some(line), move |editor| {
            editor.format_paragraphs(&ParagraphProps {
                line: Some(line),
                line_rule: Some(LineRule::Auto),
                ..ParagraphProps::default()
            });
        })
    });
    let space = |what: &str, now: i32, set: fn(&mut ParagraphProps, i32)| {
        let has_space = now > 0;
        let verb = if has_space { "Remove" } else { "Add" };
        edit(
            format!("{verb} Space {what} Paragraph"),
            false,
            move |editor| {
                let mut props = ParagraphProps::default();
                set(&mut props, if has_space { 0 } else { 200 });
                editor.format_paragraphs(&props);
            },
        )
    };
    let (before, after) = (paragraph.before.unwrap_or(0), paragraph.after.unwrap_or(0));
    let spaces = vec![
        space("Before", before, |props, space| props.before = Some(space)),
        space("After", after, |props, space| props.after = Some(space)),
    ];
    groups([lines.into(), vec![C::ParagraphDialog.into()], spaces])
}

/// The sides with the lines of a table that are drawn or taken away.
type Sides = (&'static str, &'static [Side], bool);

fn borders() -> Vec<Entry> {
    use Side::*;
    const ALL: &[Side] = &[Top, Bottom, Left, Right, InsideHorizontal, InsideVertical];
    const NONE: &[Side] = &[
        Top,
        Bottom,
        Left,
        Right,
        InsideHorizontal,
        InsideVertical,
        Down,
        Up,
    ];
    const SINGLE: [Sides; 4] = [
        ("Bottom Border", &[Bottom], true),
        ("Top Border", &[Top], true),
        ("Left Border", &[Left], true),
        ("Right Border", &[Right], true),
    ];
    const SEVERAL: [Sides; 4] = [
        ("No Border", NONE, false),
        ("All Borders", ALL, true),
        ("Outside Borders", &[Top, Bottom, Left, Right], true),
        ("Inside Borders", &[InsideHorizontal, InsideVertical], true),
    ];
    const INSIDE: [Sides; 4] = [
        ("Inside Horizontal Border", &[InsideHorizontal], true),
        ("Inside Vertical Border", &[InsideVertical], true),
        ("Diagonal Down Border", &[Down], true),
        ("Diagonal Up Border", &[Up], true),
    ];
    let entry = |(name, sides, is_drawn): Sides| {
        edit(name, false, move |editor| {
            let border = is_drawn.then(|| Border::single(4, Color::Auto));
            editor.set_borders(sides, border);
        })
    };
    groups([
        SINGLE.map(entry).into(),
        SEVERAL.map(entry).into(),
        INSIDE.map(entry).into(),
        commands(&[C::ShowGridlines, C::BordersDialog]),
    ])
}

fn drop_caps(session: &Rc<WordSession>) -> Vec<Entry> {
    let now = session.ask(Editor::format).paragraph.frame;
    let now = now.and_then(|frame| frame.drop_cap);
    let line = session.line_height().unwrap_or(14.0) as f32;
    let entry = |(name, kind): (&str, Option<DropCap>)| {
        edit(name, kind.is_some() && now == kind, move |editor| {
            let look = kind.map(|kind| DropCapLook {
                kind,
                lines: 3,
                distance: 0,
                font: None,
            });
            editor.set_drop_cap(look.as_ref(), line);
        })
    };
    let kinds = [
        ("None", None),
        ("Dropped", Some(DropCap::Drop)),
        ("In Margin", Some(DropCap::Margin)),
    ];
    groups([kinds.map(entry).into(), vec![C::DropCapDialog.into()]])
}

fn page_numbers() -> Vec<Entry> {
    const PLACES: [(&str, Justification); 3] = [
        ("Left", Justification::Start),
        ("Center", Justification::Center),
        ("Right", Justification::End),
    ];
    let places = |make: fn(Justification) -> PageNumberPlace| {
        let number = |total: Option<[&'static str; 2]>, name: &'static str| {
            PLACES.map(|(side, align)| {
                edit(format!("{name}, {side}"), false, move |editor| {
                    editor.insert_page_number(make(align), total);
                })
            })
        };
        groups([
            number(None, "Number").into(),
            number(Some(["Page ", " of "]), "Page X of Y").into(),
        ])
    };
    let here = vec![
        edit("Number", false, |editor| {
            editor.insert_page_number(PageNumberPlace::Caret, None);
        }),
        edit("Page X of Y", false, |editor| {
            editor.insert_page_number(PageNumberPlace::Caret, Some(["Page ", " of "]));
        }),
    ];
    let remove = edit("Remove Page Numbers", false, |editor| {
        editor.remove_page_numbers();
    });
    groups([
        vec![
            Entry::Menu("Top of Page", places(PageNumberPlace::Header)),
            Entry::Menu("Bottom of Page", places(PageNumberPlace::Footer)),
            Entry::Menu("Current Position", here),
        ],
        vec![C::PageNumberDialog.into(), remove],
    ])
}

/// Fields with the properties of the document.
fn quick_parts() -> Vec<Entry> {
    let properties = DocumentProperty::ALL.map(|property| {
        edit(property.title(), false, move |editor| {
            editor.insert_property(property);
        })
    });
    groups([
        vec![Entry::Menu("Document Property", properties.into())],
        vec![C::FieldDialog.into(), C::DateDialog.into()],
    ])
}

fn paragraph_spacings(session: &WordSession) -> Vec<Entry> {
    let all = session.read(super::page::spacings);
    let all = all.into_iter().map(|(spacing, is_on)| {
        edit(spacing.name, is_on, move |editor| {
            editor.set_paragraph_spacing(spacing.after, spacing.line);
        })
    });
    groups([all.collect(), vec![C::ParagraphDialog.into()]])
}

fn page_size(session: &WordSession) -> PageSize {
    session.read(|editor| editor.section_format().size())
}

fn orientations(session: &WordSession) -> Vec<Entry> {
    let size = page_size(session);
    let is_wide = size.width > size.height;
    let entry = |(name, landscape): (&str, bool)| {
        edit(name, is_wide == landscape, move |editor| {
            editor.change_page(SectionScope::Selected, &mut |section| {
                *section = section.turned(landscape);
            });
        })
    };
    [("Portrait", false), ("Landscape", true)].map(entry).into()
}

fn page_sizes(session: &WordSession, is_metric: bool) -> Vec<Entry> {
    let now = page_size(session);
    let known = crate::dialogs::page::paper_of(&now);
    let length = |twips: i32| {
        let inches = f64::from(twips) / 1440.0;
        if is_metric {
            format!("{:.1} cm", inches * 2.54)
        } else {
            format!("{}\u{2033}", (inches * 100.0).round() / 100.0)
        }
    };
    let papers = crate::dialogs::page::PAPERS.iter().enumerate();
    let papers = papers.map(|(index, (name, width, height, code))| {
        let (width, height, code) = (*width, *height, *code);
        let text = format!("{name}   {} \u{D7} {}", length(width), length(height));
        edit(text, known == Some(index), move |editor| {
            editor.change_page(SectionScope::Selected, &mut |section| {
                let old = section.size();
                let landscape = old.width > old.height;
                let (width, height) = if landscape {
                    (height, width)
                } else {
                    (width, height)
                };
                section.page_size = Some(PageSize {
                    width,
                    height,
                    landscape,
                    code: Some(code),
                });
            });
        })
    });
    groups([papers.collect(), vec![C::PageSetupDialog.into()]])
}

fn line_numbers(session: &WordSession) -> Vec<Entry> {
    let now = session.read(Editor::section_format).line_numbers;
    let now = now.filter(|numbers| numbers.every > 0);
    let entry = |(name, restart): (&str, Option<LineNumberRestart>)| {
        let is_on = now.as_ref().map(|numbers| numbers.restart) == restart;
        edit(name, is_on, move |editor| {
            editor.change_page(SectionScope::Selected, &mut |section| {
                section.line_numbers = restart.map(|restart| LineNumbers {
                    every: 1,
                    start: 1,
                    distance: None,
                    restart,
                });
            });
        })
    };
    let kinds = [
        ("None", None),
        ("Continuous", Some(LineNumberRestart::Continuous)),
        ("Restart Each Page", Some(LineNumberRestart::NewPage)),
        ("Restart Each Section", Some(LineNumberRestart::NewSection)),
    ];
    let suppressed = session.ask(Editor::format).paragraph.suppress_line_numbers;
    let suppress = suppressed == Some(true);
    let own = edit("Suppress for Current Paragraph", suppress, move |editor| {
        editor.format_paragraphs(&ParagraphProps {
            suppress_line_numbers: Some(!suppress),
            ..ParagraphProps::default()
        });
    });
    groups([
        kinds.map(entry).into(),
        vec![own],
        vec![C::LineNumbersDialog.into()],
    ])
}

fn hyphenation(session: &WordSession) -> Vec<Entry> {
    let is_on = session.read(|editor| editor.document().settings.flag("autoHyphenation"));
    let entry = |(name, on): (&str, bool)| {
        edit(name, is_on == on, move |editor| {
            editor.change_settings(|settings| settings.set_flag("autoHyphenation", on));
        })
    };
    let kinds = [("None", false), ("Automatic", true)];
    groups([kinds.map(entry).into(), vec![C::OptionalHyphen.into()]])
}

/// The direction of the text on the pages, or in the selected cells.
fn text_directions(session: &WordSession) -> Vec<Entry> {
    let (in_table, now) = session.read(|editor| match cell_props(editor) {
        Some(cell) => (true, cell.text_direction),
        None => (false, editor.section_format().text_direction),
    });
    let entry = |(name, direction): (&str, Option<TextDirection>)| {
        let is_on = now.filter(|now| now.turns() != 0) == direction;
        edit(name, is_on, move |editor| {
            if in_table {
                let direction = Some(direction.unwrap_or(TextDirection::LrTb));
                editor.change_cells(|cell| cell.text_direction = direction);
            } else {
                editor.change_page(SectionScope::Selected, &mut |section| {
                    section.text_direction = direction;
                });
            }
        })
    };
    let upright = if in_table {
        TextDirection::TbRlV
    } else {
        TextDirection::TbRl
    };
    let mut kinds = vec![("Horizontal", None), ("Vertical", Some(upright))];
    if in_table {
        kinds.push(("Rotate All Text 90\u{b0}", Some(TextDirection::TbRl)));
    }
    kinds.push(("Rotate All Text 270\u{b0}", Some(TextDirection::BtLr)));
    groups([
        kinds.into_iter().map(entry).collect(),
        vec![C::PageSetupDialog.into()],
    ])
}

fn notes() -> Vec<Entry> {
    let go = |(name, endnote, forward): (&str, bool, bool)| {
        edit(name, false, move |editor| {
            editor.go_to_note(endnote, forward);
        })
    };
    groups([
        [
            ("Next Footnote", false, true),
            ("Previous Footnote", false, false),
        ]
        .map(go)
        .into(),
        [
            ("Next Endnote", true, true),
            ("Previous Endnote", true, false),
        ]
        .map(go)
        .into(),
        vec![C::NotesDialog.into()],
    ])
}

/// The sources that can be cited.
fn citations(session: &WordSession) -> Vec<Entry> {
    let sources = session.read(|editor| editor.document().sources());
    let known = sources.list.iter().map(|source| {
        let tag = source.tag().to_owned();
        edit(source.summary(), false, move |editor| {
            editor.insert_citation(&tag);
        })
    });
    groups([
        known.collect(),
        commands(&[C::SourceDialog, C::PlaceholderDialog, C::CitationDialog]),
    ])
}

fn citation_styles(session: &WordSession) -> Vec<Entry> {
    let now = session.read(|editor| editor.document().sources().style);
    let styles = CitationStyle::ALL.iter().map(|style| {
        edit(style.name(), now == Some(*style), move |editor| {
            let mut sources = editor.document().sources();
            sources.style = Some(*style);
            editor.set_sources(&sources);
        })
    });
    styles.collect()
}

/// Where the selected object is between the margins or the edges of the page.
fn alignments(session: &WordSession) -> Vec<Entry> {
    let anchor = session.read(|editor| {
        let at = editor.selected_object()?;
        editor.document().drawing_at(&at)?.anchor.clone()
    });
    let to_page = anchor
        .as_ref()
        .is_some_and(|anchor| anchor.horizontal.0 == HorizontalBase::Page);
    let bases = move |to_page: bool| {
        if to_page {
            (HorizontalBase::Page, VerticalBase::Page)
        } else {
            (HorizontalBase::Margin, VerticalBase::Margin)
        }
    };
    let change = |change: Rc<dyn Fn(&mut Anchor)>| {
        move |editor: &mut Editor| {
            let Some(at) = editor.selected_object() else {
                return;
            };
            editor.change_drawing(&at, |drawing| {
                let mut anchor = drawing.anchor.as_deref().cloned().unwrap_or_default();
                change(&mut anchor);
                drawing.set_anchor(Some(&anchor));
            });
        }
    };
    let across = [
        ("Align Left", AnchorAlign::Left),
        ("Align Center", AnchorAlign::Center),
        ("Align Right", AnchorAlign::Right),
    ];
    let across = across.map(|(name, align)| {
        let place = Place::Align(align);
        let is_on = anchor
            .as_ref()
            .is_some_and(|anchor| anchor.horizontal.1 == place);
        let set = move |anchor: &mut Anchor| anchor.horizontal = (bases(to_page).0, place);
        edit(name, is_on, change(Rc::new(set)))
    });
    let down = [
        ("Align Top", AnchorAlign::Top),
        ("Align Middle", AnchorAlign::Center),
        ("Align Bottom", AnchorAlign::Bottom),
    ];
    let down = down.map(|(name, align)| {
        let place = Place::Align(align);
        let is_on = anchor
            .as_ref()
            .is_some_and(|anchor| anchor.vertical.1 == place);
        let set = move |anchor: &mut Anchor| anchor.vertical = (bases(to_page).1, place);
        edit(name, is_on, change(Rc::new(set)))
    });
    let to = [("Align to Page", true), ("Align to Margin", false)].map(|(name, page)| {
        let is_on = anchor.is_some() && to_page == page;
        let set = move |anchor: &mut Anchor| {
            (anchor.horizontal.0, anchor.vertical.0) = bases(page);
        };
        edit(name, is_on, change(Rc::new(set)))
    });
    groups([
        across.into(),
        down.into(),
        to.into(),
        vec![C::ObjectDialog.into()],
    ])
}

fn settle(accept: bool) -> Vec<Entry> {
    let (one, name, all) = if accept {
        (
            C::AcceptChange,
            "Accept and Move to Next",
            C::AcceptAllChanges,
        )
    } else {
        (
            C::RejectChange,
            "Reject and Move to Next",
            C::RejectAllChanges,
        )
    };
    let name_all = if accept {
        "Accept All Changes and Stop Tracking"
    } else {
        "Reject All Changes and Stop Tracking"
    };
    let stop = edit(name_all, false, move |editor| {
        editor.settle_all(accept, &Default::default());
        editor.set_tracking(false);
    });
    groups([vec![Entry::Named(name, one)], vec![all.into(), stop]])
}

fn page_flows(session: &WordSession, mode: ZoomMode) -> Vec<Entry> {
    let now = session.view_options().flow;
    let flows = [
        ("One Page", PageFlow::Column),
        ("Two Pages", PageFlow::Side(2)),
        ("Three Pages", PageFlow::Side(3)),
        ("As Many As Fit", PageFlow::Rows),
    ];
    let flows =
        flows.map(|(name, flow)| view(name, now == flow, move |options| options.flow = flow));
    let zooms = [
        ("Whole Page", ZoomMode::WholePage),
        ("Page Width", ZoomMode::PageWidth),
        ("Text Width", ZoomMode::TextWidth),
    ];
    let zooms = zooms.map(|(name, zoom)| {
        let run = move |this: &WordEditor| this.set_zoom_mode(zoom);
        Entry::Other(name.to_owned(), mode == zoom, Rc::new(run))
    });
    groups([flows.into(), zooms.into()])
}

/// The levels that the selected paragraphs can have as headings.
fn outline_levels(format: &Format) -> Vec<Entry> {
    // Other text has a level below all headings.
    let now = format.paragraph.outline_level;
    let now = now.map(|level| (level < 9).then_some(level + 1));
    let levels = (1..=9).map(Some).map(|level| {
        let name = format!("Level {}", level.unwrap_or(1));
        let run = move |editor: &mut Editor| {
            editor.set_outline(level);
        };
        edit(name, now == Some(level), run)
    });
    let body = edit("Body Text", now == Some(None), |editor| {
        editor.set_outline(None);
    });
    groups([levels.collect(), vec![body]])
}

/// How many levels of headings an outline shows.
fn shown_levels(session: &WordSession) -> Vec<Entry> {
    let now = session.view_options().outlining.level;
    let entry = |name: String, level: Option<u8>| {
        let run = move |this: &WordEditor| {
            this.canvas().show_level(level);
        };
        Entry::Other(name, now == level, Rc::new(run))
    };
    let levels = (1..=9).map(|level| entry(format!("Level {level}"), Some(level)));
    groups([levels.collect(), vec![entry("All Levels".to_owned(), None)]])
}

impl F {
    /// Whether the flyout is a menu. The others have tiles or colors.
    pub fn is_menu(self) -> bool {
        matches!(
            self,
            F::PasteOptions
                | F::Find
                | F::Select
                | F::ChangeCase
                | F::AsianLayout
                | F::LineSpacing
                | F::Borders
                | F::DropCap
                | F::Object
                | F::PageNumber
                | F::QuickParts
                | F::Citation
                | F::CitationStyle
                | F::StartMerge
                | F::Recipients
                | F::MergeFields
                | F::MergeRules
                | F::FinishMerge
                | F::ContentControls
                | F::Links
                | F::InkEraser
                | F::ParagraphSpacing
                | F::Orientation
                | F::PageSize
                | F::Breaks
                | F::LineNumbers
                | F::Hyphenation
                | F::TextDirection
                | F::Notes
                | F::WrapText
                | F::BringForward
                | F::SendBackward
                | F::AlignObjects
                | F::GroupObjects
                | F::RotateObjects
                | F::ChartElements
                | F::ChartParts
                | F::AddNode
                | F::DiagramBranch
                | F::SelectCells
                | F::DeleteCells
                | F::FitTable
                | F::DeleteComments
                | F::Accept
                | F::Reject
                | F::Compare
                | F::PageFlow
                | F::OutlineLevel
                | F::ShownLevels
        )
    }
}

impl WordEditor {
    /// The entries of a flyout that is a menu, for what is selected now.
    pub(crate) fn flyout_menu(&self, flyout: F) -> Option<Vec<Entry>> {
        let session = self.session()?;
        Some(match flyout {
            F::PasteOptions => commands(&[C::Paste, C::PasteSource, C::PasteMerge, C::PasteText]),
            F::Find => commands(&[C::Find, C::Replace, C::GoTo]),
            F::Select => commands(&[C::SelectAll, C::SelectSimilar]),
            F::ChangeCase => groups([cases(), commands(&[C::SmallCaps, C::AllCaps, C::Hidden])]),
            F::AsianLayout => groups([
                commands(&[C::PhoneticDialog, C::EncloseDialog]),
                commands(&[
                    C::CombineCharactersDialog,
                    C::TwoLinesDialog,
                    C::LevelTextDialog,
                ]),
                commands(&[C::FitTextDialog]),
            ]),
            F::InkEraser => super::draw::erasers(self),
            F::LineSpacing => line_spacings(&session),
            F::Borders => borders(),
            F::DropCap => drop_caps(&session),
            F::Object => commands(&[C::InsertObject, C::InsertFile]),
            F::PageNumber => page_numbers(),
            F::QuickParts => quick_parts(),
            F::ContentControls => groups([
                commands(&[
                    C::RichTextControl,
                    C::TextControl,
                    C::PictureControl,
                    C::CheckBoxControl,
                    C::ComboBoxControl,
                    C::DropDownControl,
                    C::DateControl,
                    C::RepeatingControl,
                ]),
                vec![Entry::Menu(
                    "Legacy Form Fields",
                    groups([
                        commands(&[C::TextFormField, C::CheckBoxFormField, C::DropDownFormField]),
                        commands(&[
                            C::FormFieldDialog,
                            C::ShadeFormFields,
                            C::ResetFormFields,
                            C::ProtectDialog,
                        ]),
                    ]),
                )],
                commands(&[C::ControlDialog, C::MappingPane, C::RemoveControl]),
            ]),
            F::Links => groups([
                commands(&[C::LinkDialog, C::OpenLink, C::RemoveLink]),
                commands(&[C::BookmarkDialog, C::CrossReferenceDialog]),
            ]),
            F::ParagraphSpacing => paragraph_spacings(&session),
            F::Orientation => orientations(&session),
            F::PageSize => page_sizes(&session, self.is_metric()),
            F::Breaks => groups([
                commands(&[C::PageBreak, C::ColumnBreak, C::LineBreak]),
                vec![
                    Entry::Named("Section: Next Page", C::SectionNextPage),
                    Entry::Named("Section: Continuous", C::SectionContinuous),
                    Entry::Named("Section: Even Page", C::SectionEvenPage),
                    Entry::Named("Section: Odd Page", C::SectionOddPage),
                ],
            ]),
            F::LineNumbers => line_numbers(&session),
            F::Hyphenation => hyphenation(&session),
            F::TextDirection => text_directions(&session),
            F::Notes => notes(),
            F::Citation => citations(&session),
            F::CitationStyle => citation_styles(&session),
            F::StartMerge => super::mailings::kinds(&session),
            F::Recipients => super::mailings::recipients(&session),
            F::MergeFields => super::mailings::fields(&session),
            F::MergeRules => super::mailings::rules(),
            F::FinishMerge => super::mailings::endings(),
            F::WrapText => groups([
                commands(&[
                    C::WrapInline,
                    C::WrapSquare,
                    C::WrapTight,
                    C::WrapThrough,
                    C::WrapTopBottom,
                    C::WrapBehind,
                    C::WrapFront,
                ]),
                commands(&[C::ObjectDialog]),
            ]),
            F::BringForward => commands(&[C::BringForward, C::BringToFront, C::WrapFront]),
            F::SendBackward => commands(&[C::SendBackward, C::SendToBack, C::WrapBehind]),
            F::AlignObjects if session.read(|editor| editor.selected_objects().len()) > 1 => {
                groups([
                    commands(&[
                        C::AlignObjectsLeft,
                        C::AlignObjectsCenter,
                        C::AlignObjectsRight,
                    ]),
                    commands(&[
                        C::AlignObjectsTop,
                        C::AlignObjectsMiddle,
                        C::AlignObjectsBottom,
                    ]),
                    commands(&[C::DistributeHorizontally, C::DistributeVertically]),
                ])
            }
            F::AlignObjects => alignments(&session),
            F::GroupObjects => commands(&[C::GroupObjects, C::UngroupObjects]),
            F::RotateObjects => groups([
                commands(&[
                    C::RotateRight,
                    C::RotateLeft,
                    C::FlipVertical,
                    C::FlipHorizontal,
                ]),
                commands(&[C::ObjectDialog]),
            ]),
            F::ChartElements => super::charts::elements(&session),
            F::ChartParts => super::charts::parts(&session),
            F::AddNode => super::diagrams::nodes(),
            F::DiagramBranch => super::diagrams::branches(&session),
            F::SelectCells => {
                commands(&[C::SelectCell, C::SelectColumn, C::SelectRow, C::SelectTable])
            }
            F::DeleteCells => commands(&[
                C::DeleteCellsDialog,
                C::DeleteColumns,
                C::DeleteRows,
                C::DeleteTable,
            ]),
            F::FitTable => commands(&[C::FitContents, C::FitWindow, C::FixColumns]),
            F::DeleteComments => commands(&[C::DeleteComment, C::DeleteAllComments]),
            F::Accept => settle(true),
            F::Reject => settle(false),
            F::Compare => commands(&[C::CompareDialog, C::CombineDialog]),
            F::PageFlow => page_flows(&session, self.zoom_mode()),
            F::OutlineLevel => outline_levels(&self.canvas().format()?),
            F::ShownLevels => shown_levels(&session),
            _ => return None,
        })
    }

    /// Whether a flyout has something for what is selected.
    pub fn is_flyout_enabled(&self, flyout: F) -> bool {
        let Some(format) = self.canvas().format() else {
            return false;
        };
        self.is_flyout_enabled_for(flyout, &format)
    }

    /// [`is_flyout_enabled`](Self::is_flyout_enabled) for many flyouts after one look at the
    /// selection.
    pub fn is_flyout_enabled_for(
        &self,
        flyout: F,
        format: &ferroui_word_model::edit::Format,
    ) -> bool {
        let has = |commands: &[C]| {
            let canvas = self.canvas();
            let mut states = commands
                .iter()
                .map(|command| canvas.state(*command, format));
            states.any(|state| state.is_enabled)
        };
        let is_open = !self.is_read_only();
        let reads =
            |read: fn(&Editor) -> bool| self.session().is_some_and(|session| session.read(read));
        let diagram_look = || self.session().and_then(|session| session.diagram_look());
        let has_chart = || self.session().is_some_and(|session| session.has_chart());
        match flyout {
            F::Find | F::PageFlow | F::Select => true,
            F::ShownLevels => self.canvas().view() == WordView::Outline,
            F::PasteOptions => has(&[C::Paste]),
            F::Notes => true,
            F::Position | F::WrapText | F::RotateObjects | F::AlignObjects => {
                has(&[C::ObjectDialog])
            }
            F::GroupObjects => has(&[C::GroupObjects, C::UngroupObjects]),
            F::BringForward => has(&[C::BringForward, C::WrapFront]),
            F::SendBackward => has(&[C::SendBackward, C::WrapBehind]),
            F::ShapeFill => is_open && reads(look::has_area),
            F::ShapeOutline | F::ShapeEffects | F::PictureBorder | F::PictureEffects => {
                is_open && reads(look::has_line)
            }
            F::ShapeStyles | F::ChangeShape => {
                is_open
                    && reads(|editor| {
                        look::has_line(editor) && charts::chart_space(editor).is_none()
                    })
            }
            F::PictureStyles | F::PictureCorrections | F::PictureColor | F::PictureTransparency => {
                has(&[C::ChangePicture])
            }
            F::ChartParts => has_chart(),
            F::ChartElements
            | F::ChartLayouts
            | F::ChartStyles
            | F::ChartColors
            | F::ChartKinds => is_open && has_chart(),
            F::AddNode => has(&[C::AddNodeAfter]),
            F::DiagramLayouts | F::DiagramStyles | F::DiagramColors => {
                is_open && diagram_look().is_some()
            }
            F::DiagramBranch => is_open && diagram_look().is_some_and(|look| look.branch.is_some()),
            F::TableStyles | F::CellShading | F::SelectCells | F::DeleteCells | F::FitTable => {
                has(&[C::SelectTable])
            }
            F::FinishMerge => has(&[C::MergeToDocumentDialog]),
            F::DeleteComments => has(&[C::DeleteComment, C::DeleteAllComments]),
            F::Accept => has(&[C::AcceptChange]),
            F::Reject => has(&[C::RejectChange]),
            F::Compare => true,
            _ => is_open,
        }
    }
}
