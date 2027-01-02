//! The commands for slides as a whole: adding, moving and deleting them, and how they look.

use super::{Editor, Selection};
use crate::model::{
    Background, CustomShow, Guide, PasteLook, PlaceholderKind, Presentation, Section, Shape, Sheet, SheetRef, SizeMode,
    ThemeFile,
};
use crate::timing::Timing;
use crate::transition::Transition;
use ferroui_drawingml::color::{ColorMap, ColorScheme, DrawingColor, SchemeColor};
use ferroui_drawingml::fill::Fill;
use ferroui_drawingml::properties::StyleReference;
use ferroui_drawingml::text::{CharacterProperties, ParagraphProperties, TextBody};
use ferroui_drawingml::theme::{FontScheme, Theme};
use ferroui_drawingml::transform::EmuRect;
use std::sync::Arc;

/// What stands at the bottom of slides.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Footers {
    /// The kind of a field such as `datetime1`, or a text that stays the same.
    pub date: Option<FooterDate>,
    pub has_number: bool,
    pub footer: Option<String>,
    /// Slides with the layout of a title have none of it.
    pub not_on_titles: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FooterDate {
    Today(String),
    Fixed(String),
}

/// What stands in the corners of pages of notes and of handouts.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PaperFooters {
    pub header: Option<String>,
    pub date: Option<FooterDate>,
    pub footer: Option<String>,
    pub has_number: bool,
}

/// The placeholder of a sheet with the date, the number, the header or the footer.
fn footer_of(sheet: &Sheet, kind: PlaceholderKind) -> Option<&Arc<Shape>> {
    sheet.shapes.iter().find(|shape| shape.placeholder.as_ref().is_some_and(|place| place.kind == kind))
}

fn text_of(shape: &Shape) -> String {
    shape.text.as_ref().map(|text| text.text()).unwrap_or_default()
}

fn date_of(shape: &Shape) -> FooterDate {
    let runs = shape.text.iter().flat_map(|text| &text.paragraphs).flat_map(|paragraph| &paragraph.runs);
    let mut kinds = runs.filter_map(|run| match &run.content {
        ferroui_drawingml::text::RunContent::Field(field) => field.kind.clone(),
        _ => None,
    });
    match kinds.next() {
        Some(kind) => FooterDate::Today(kind.to_string()),
        None => FooterDate::Fixed(text_of(shape)),
    }
}

/// Writes the fields of dates and numbers.
struct FooterWriter {
    id: String,
    now: Option<crate::render::SlideTime>,
}

impl FooterWriter {
    fn date(&self, date: &FooterDate) -> TextBody {
        match date {
            // Programs that do not know the kind show this text.
            FooterDate::Today(kind) => {
                let text = self.now.and_then(|now| now.format(kind)).unwrap_or_else(|| "‹date›".to_owned());
                TextBody::of_field(&self.id, kind, &text)
            }
            FooterDate::Fixed(text) => TextBody::new(text),
        }
    }

    fn number(&self) -> TextBody {
        TextBody::of_field(&self.id, "slidenum", "‹#›")
    }
}

/// A background for another sheet: the pictures in it get a relationship there.
fn moved_background(background: &Background, from: &Sheet, sheet: &mut Sheet) -> Background {
    let mut background = background.clone();
    let Background::Own { fill: Fill::Picture(picture), .. } = &mut background else { return background };
    let mut relate = |id: &str| {
        let uri = from.resolve(id)?;
        Some(sheet.relate(ferroui_openxml::rel::IMAGE, &uri))
    };
    let svg = picture.blip.svg().and_then(&mut relate);
    if svg.is_some() {
        picture.blip.set_svg(svg.as_deref());
    }
    if let Some(id) = picture.blip.embed.as_deref().and_then(&mut relate) {
        picture.blip.embed = Some(id);
    }
    background
}

/// Which colors of the theme are behind the text, and which are in front.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BackgroundTone {
    /// Dark text on the first light color.
    Light,
    /// Dark text on the second light color.
    SecondLight,
    /// Light text on the second dark color.
    SecondDark,
    /// Light text on the first dark color.
    Dark,
}

impl BackgroundTone {
    pub const ALL: [Self; 4] = [Self::Light, Self::SecondLight, Self::SecondDark, Self::Dark];

    fn colors(self) -> ColorMap {
        let light = ColorMap::default();
        match self {
            BackgroundTone::Light | BackgroundTone::SecondLight => light,
            BackgroundTone::SecondDark | BackgroundTone::Dark => ColorMap {
                background1: light.text1,
                text1: light.background1,
                background2: light.text2,
                text2: light.background2,
                others: light.others,
            },
        }
    }

    /// One of the three backgrounds of the theme, from 0 on.
    pub fn background(self, style: u32) -> Background {
        let color = match self {
            BackgroundTone::Light | BackgroundTone::Dark => SchemeColor::Background1,
            BackgroundTone::SecondLight | BackgroundTone::SecondDark => SchemeColor::Background2,
        };
        Background::Theme(StyleReference::new(1_001 + style.min(2), DrawingColor::scheme(color)))
    }
}

impl Editor {
    /// Runs a command on the document as a whole. `edit` gives the slides that are selected after
    /// it, or `None` when it changed nothing.
    fn run_slides(
        &mut self,
        name: &'static str,
        edit: impl FnOnce(&mut Self, &mut Presentation) -> Option<Vec<usize>>,
    ) -> bool {
        self.run(name, None, |editor| {
            let mut document = editor.state.document.clone();
            let Some(slides) = edit(editor, &mut document) else { return false };
            editor.state.document = document;
            editor.touch();
            let count = editor.state.document.slide_count();
            let mut slides: Vec<usize> = slides.into_iter().filter(|index| *index < count).collect();
            if slides.is_empty() && count > 0 {
                slides.push(editor.slide().unwrap_or(0).min(count - 1));
            }
            let shown = editor.slide();
            let current = shown.filter(|shown| slides.contains(shown)).or(slides.first().copied());
            editor.state.slides = slides;
            if let (Some(current), Some(_)) = (current, shown) {
                let is_notes = matches!(editor.state.view, SheetRef::Notes(_));
                let view = if is_notes { SheetRef::Notes(current) } else { SheetRef::Slide(current) };
                if editor.state.view != view {
                    editor.state.view = view;
                    editor.state.selection = Selection::default();
                }
            }
            editor.keep_selection();
            true
        })
    }

    /// Lets go of what is selected and is not there any more.
    pub(super) fn keep_selection(&mut self) {
        let sheet = self.sheet();
        let selection = &mut self.state.selection;
        let count = selection.shapes.len();
        selection.shapes.retain(|id| sheet.shape(*id).is_some());
        if selection.shapes.len() != count {
            (selection.text, selection.cells) = (None, None);
        }
    }

    /// The slides a command for slides is about.
    pub fn chosen_slides(&self) -> Vec<usize> {
        match self.slide() {
            Some(slide) if self.state.slides.is_empty() => vec![slide],
            _ => self.state.slides.clone(),
        }
    }

    /// Adds a slide behind the selected ones. Without a layout it gets the one of the slide before
    /// it, but the one for content behind a title slide.
    pub fn new_slide(&mut self, layout: Option<(usize, usize)>) -> bool {
        let at = self.chosen_slides().last().map_or(self.document().slide_count(), |last| last + 1);
        self.run_slides("New Slide", |_, document| {
            let before = at.checked_sub(1).and_then(|index| document.layout_of(&document.slide(index)));
            let (master, layout) = layout
                .or(before.map(|(master, layout)| {
                    let is_title = document
                        .layout(master, layout)
                        .is_some_and(|layout| matches!(layout.attribute("type"), Some("title" | "secHead")));
                    (master, if is_title { usize::from(document.layout_count(master) > 1) } else { layout })
                }))
                .unwrap_or((0, 0));
            let sections = document.sections();
            let section = at.checked_sub(1).and_then(|index| document.section_of(index));
            if !document.insert_slide(at, master, layout) {
                return None;
            }
            if let (false, Some(id)) = (sections.is_empty(), document.slide_id(at)) {
                let before = at.checked_sub(1).and_then(|index| document.slide_id(index));
                document.put_in_section(id, section.unwrap_or(0), before);
            }
            Some(vec![at])
        })
    }

    /// Copies the selected slides behind the last one of them.
    pub fn duplicate_slides(&mut self) -> bool {
        let slides = self.chosen_slides();
        let Some(at) = slides.last().map(|last| last + 1) else { return false };
        self.run_slides("Duplicate Slides", |_, document| {
            let source = document.clone();
            Some(document.import_slides(&source, &slides, at, PasteLook::Destination).collect())
        })
    }

    /// Copies the selected slides in front of the one that is at `to`.
    pub fn copy_slides_to(&mut self, to: usize) -> bool {
        let slides = self.chosen_slides();
        self.run_slides("Duplicate Slides", |_, document| {
            let source = document.clone();
            let to = to.min(document.slide_count());
            Some(document.import_slides(&source, &slides, to, PasteLook::Destination).collect())
        })
    }

    pub fn delete_slides(&mut self) -> bool {
        let slides = self.chosen_slides();
        self.run_slides("Delete Slides", |_, document| {
            let first = *slides.first()?;
            document.delete_slides(&slides);
            Some(vec![first.min(document.slide_count().saturating_sub(1))])
        })
    }

    /// Moves the selected slides in front of the one that is at `to`.
    pub fn move_slides(&mut self, to: usize) -> bool {
        let slides = self.chosen_slides();
        self.run_slides("Move Slides", |editor, document| {
            let order = |document: &Presentation| {
                (0..document.slide_count()).filter_map(|index| document.slide_id(index)).collect::<Vec<_>>()
            };
            let (before, shown) = (order(document), editor.slide().and_then(|slide| document.slide_id(slide)));
            let sections = document.sections();
            let moved: Vec<usize> = document.move_slides(&slides, to).collect();
            if before == order(document) && sections == document.sections() {
                return None;
            }
            let is_notes = matches!(editor.state.view, SheetRef::Notes(_));
            if let Some(shown) = shown.and_then(|id| document.index_of(id)) {
                editor.state.view = if is_notes { SheetRef::Notes(shown) } else { SheetRef::Slide(shown) };
            }
            Some(moved)
        })
    }

    /// Leaves the selected slides out of the show, or takes them back in when all of them are out.
    pub fn toggle_slides_hidden(&mut self) -> bool {
        let slides = self.chosen_slides();
        self.run_slides("Hide Slide", |_, document| {
            let hides = !slides.iter().all(|index| document.slide(*index).is_hidden());
            for index in &slides {
                document.change_slide(*index, |sheet| sheet.set_hidden(hides));
            }
            Some(slides)
        })
    }

    pub fn set_layout(&mut self, master: usize, layout: usize) -> bool {
        let slides = self.chosen_slides();
        self.run_slides("Slide Layout", |_, document| {
            document.layout(master, layout)?;
            slides.iter().for_each(|index| document.set_layout(*index, master, layout));
            Some(slides)
        })
    }

    /// Gives the placeholders of the selected slides the places and the look of their layout again.
    pub fn reset_slides(&mut self) -> bool {
        let slides = self.chosen_slides();
        self.run_slides("Reset Slide", |_, document| {
            for index in &slides {
                let layout = document.layout_of(&document.slide(*index));
                document.change_slide(*index, |sheet| {
                    for shape in sheet.shapes.iter_mut().filter(|shape| shape.placeholder.is_some()) {
                        reset_shape(Arc::make_mut(shape));
                    }
                });
                if let Some((master, layout)) = layout {
                    document.set_layout(*index, master, layout);
                }
            }
            Some(slides)
        })
    }

    /// Sets the background of the selected slides, or of the whole presentation with `to_all`.
    /// `None` is the one of the layout. A picture in it is one of the sheet that is edited.
    pub fn set_background(&mut self, background: Option<&Background>, to_all: bool) -> bool {
        let (slides, view, from) = (self.chosen_slides(), self.view(), self.sheet());
        self.run_slides("Format Background", |_, document| {
            let own = |sheet: &mut Sheet| background.map(|background| moved_background(background, &from, sheet));
            match view {
                _ if to_all => {
                    for master in 0..document.master_count() {
                        if background.is_some() {
                            document.change_master(master, |sheet| sheet.background = own(sheet));
                        }
                        for layout in 0..document.layout_count(master) {
                            document.change_layout(master, layout, |sheet| sheet.background = None);
                        }
                    }
                    document.change_all(false, |sheet| sheet.background.take().is_some());
                }
                SheetRef::Slide(_) => {
                    for index in &slides {
                        document.change_slide(*index, |sheet| sheet.background = own(sheet));
                    }
                }
                _ => {
                    document.change_sheet(view, |sheet| sheet.background = own(sheet))?;
                }
            }
            Some(slides)
        })
    }

    /// Gives the selected slides, or all of them, one of the twelve backgrounds of the theme: three
    /// styles in four tones. The text gets the color that is readable on it.
    pub fn set_background_style(&mut self, tone: BackgroundTone, style: u32, to_all: bool) -> bool {
        let (background, colors) = (tone.background(style), tone.colors());
        let view = self.view();
        self.run("Background Styles", None, |editor| {
            if !editor.set_background(Some(&background), to_all) {
                return false;
            }
            let slides = editor.chosen_slides();
            editor.run_slides("Background Styles", |_, document| {
                let own = |document: &Presentation, slide: usize| {
                    let sheet = document.slide(slide);
                    let master = document.layout_of(&sheet).map_or(0, |(master, _)| master);
                    let same = document
                        .master(master)
                        .is_some_and(|master| master.colors.clone().unwrap_or_default() == colors);
                    (!same).then(|| colors.clone())
                };
                match view {
                    _ if to_all => {
                        for master in 0..document.master_count() {
                            document.change_master(master, |sheet| sheet.colors = Some(colors.clone()));
                        }
                        document.change_all(false, |sheet| sheet.colors.take().is_some());
                    }
                    SheetRef::Slide(_) => {
                        for index in &slides {
                            let own = own(document, *index);
                            document.change_slide(*index, |sheet| sheet.colors = own);
                        }
                    }
                    _ => {
                        document.change_sheet(view, |sheet| sheet.colors = Some(colors.clone()))?;
                    }
                }
                Some(slides)
            })
        })
    }

    /// Leaves the shapes of the master off the selected slides, or brings them back.
    pub fn set_shows_master_shapes(&mut self, shows: bool) -> bool {
        let (slides, view) = (self.chosen_slides(), self.view());
        self.run_slides("Format Background", |_, document| {
            match view {
                SheetRef::Slide(_) => slides.iter().for_each(|index| {
                    document.change_slide(*index, |sheet| sheet.set_shows_master_shapes(shows));
                }),
                _ => {
                    document.change_sheet(view, |sheet| sheet.set_shows_master_shapes(shows))?;
                }
            }
            Some(slides)
        })
    }

    /// The transition to the slide that is edited.
    pub fn transition(&self) -> Transition {
        let sheet = self.slide().and_then(|slide| self.document().sheet(SheetRef::Slide(slide)));
        sheet.map_or_else(
            || Transition::new(crate::transition::TransitionKind::None),
            |sheet| Transition::of_sheet(&sheet),
        )
    }

    /// Changes the transition to the selected slides, or to all slides.
    pub fn change_transition(&mut self, to_all: bool, change: impl Fn(&mut Transition)) -> bool {
        let slides = self.chosen_slides();
        let changed = if to_all { (0..self.document().slide_count()).collect() } else { slides.clone() };
        self.run_slides("Transition", |_, document| {
            for index in &changed {
                document.change_slide(*index, |sheet| {
                    let mut transition = Transition::of_sheet(sheet);
                    change(&mut transition);
                    transition.set_on(sheet);
                });
            }
            Some(slides)
        })
    }

    /// The animations of the slide that is edited.
    pub fn timing(&self) -> Timing {
        self.sheet().timing.as_deref().map(Timing::read).unwrap_or_default()
    }

    /// Changes the animations of the slide that is edited.
    pub fn change_timing(&mut self, name: &'static str, change: impl FnOnce(&mut Timing)) -> bool {
        self.run(name, None, |editor| {
            let before = editor.timing();
            let mut timing = before.clone();
            change(&mut timing);
            timing != before
                && editor.change_sheet(|sheet| sheet.timing = timing.write(&*sheet).map(Arc::new)).is_some()
        })
    }

    pub fn set_slide_size(&mut self, width: i64, height: i64, mode: SizeMode) -> bool {
        let slides = self.chosen_slides();
        self.run("Slide Size", None, |editor| {
            let is_changed = editor.run_slides("Slide Size", |_, document| {
                if document.slide_size() == (width, height) {
                    return None;
                }
                document.resize_slides(width, height, mode);
                Some(slides)
            });
            if is_changed {
                editor.refit_diagrams();
            }
            is_changed
        })
    }

    pub fn set_first_number(&mut self, number: i32) -> bool {
        let slides = self.chosen_slides();
        self.run_slides("Slide Size", |_, document| {
            document.set_first_number(number);
            Some(slides)
        })
    }

    /// The master of the sheet that is edited.
    pub fn master(&self) -> usize {
        match self.view() {
            SheetRef::Master(master) | SheetRef::Layout(master, _) => master,
            _ => {
                let slide = self.document().slide(self.slide().unwrap_or(0));
                self.document().layout_of(&slide).map_or(0, |(master, _)| master)
            }
        }
    }

    /// Gives the theme of the slide other colors.
    pub fn set_theme_colors(&mut self, colors: &ColorScheme) -> bool {
        let (slides, master) = (self.chosen_slides(), self.master());
        self.run_slides("Theme Colors", |_, document| {
            document.change_theme(master, |theme| theme.set_colors(colors.clone()));
            Some(slides)
        })
    }

    pub fn set_theme_fonts(&mut self, fonts: &FontScheme) -> bool {
        let (slides, master) = (self.chosen_slides(), self.master());
        self.run_slides("Theme Fonts", |_, document| {
            document.change_theme(master, |theme| theme.set_fonts(fonts.clone()));
            Some(slides)
        })
    }

    /// Gives the presentation the design of another one, or only the selected slides.
    pub fn apply_design(&mut self, source: &Presentation, to_selected: bool) -> bool {
        let slides = self.chosen_slides();
        let changed = if to_selected { slides.clone() } else { (0..self.document().slide_count()).collect() };
        let is_master = !matches!(self.view(), SheetRef::Slide(_) | SheetRef::Notes(_));
        self.run_slides("Theme", |editor, document| {
            if !document.apply_design(source, &changed) {
                return None;
            }
            if is_master {
                // The master that was edited can be gone.
                editor.state.view = SheetRef::Master(document.master_count() - 1);
                editor.state.selection = Selection::default();
            }
            Some(slides)
        })
    }

    /// Gives the presentation the theme of a file: its masters, or only its colors, fonts and effects.
    pub fn apply_theme_file(&mut self, file: &ThemeFile, to_selected: bool) -> bool {
        let theme = match file {
            ThemeFile::Design(source) => return self.apply_design(source, to_selected),
            ThemeFile::Theme(theme) => theme,
        };
        let (slides, master) = (self.chosen_slides(), self.master());
        self.run_slides("Theme", |_, document| {
            document.change_theme(master, |own| *own = Theme::clone(theme));
            Some(slides)
        })
    }

    /// Inserts slides of another presentation behind the selected ones.
    pub fn insert_slides(&mut self, source: &Presentation, slides: &[usize], look: PasteLook) -> bool {
        let at = self.selected_slides().last().map_or(0, |last| last + 1);
        self.run("Reuse Slides", None, |editor| {
            let range = editor.state.document.import_slides(source, slides, at, look);
            editor.touch();
            if range.is_empty() {
                return false;
            }
            editor.state.view = SheetRef::Slide(range.end - 1);
            editor.state.slides = range.collect();
            editor.state.selection = Selection::default();
            true
        })
    }

    /// Changes the document in a way that no other command has.
    pub fn change_document(&mut self, name: &'static str, change: impl FnOnce(&mut Presentation) -> bool) -> bool {
        let slides = self.chosen_slides();
        self.run_slides(name, |_, document| change(document).then_some(slides))
    }

    pub fn set_guides(&mut self, guides: &[Guide]) -> bool {
        self.change_document("Guides", |document| {
            document.set_guides(guides);
            true
        })
    }

    pub fn set_custom_shows(&mut self, shows: &[CustomShow]) -> bool {
        self.change_document("Custom Shows", |document| {
            document.set_custom_shows(shows);
            true
        })
    }

    /// Begins a section with a slide.
    pub fn add_section(&mut self, slide: usize, name: &str) -> bool {
        let id = crate::model::new_guid((self.now, self.version(), 1));
        let first = crate::model::new_guid((self.now, self.version(), 2));
        self.change_document("Add Section", |document| {
            let all: Vec<u32> = (0..document.slide_count()).filter_map(|index| document.slide_id(index)).collect();
            let Some(at) = document.slide_id(slide) else { return false };
            let mut sections = document.sections();
            if sections.is_empty() {
                sections.push(Section { name: "Default Section".into(), id: first.as_str().into(), slides: all });
            }
            let Some(index) = sections.iter().position(|section| section.slides.contains(&at)) else { return false };
            let place = sections[index].slides.iter().position(|id| *id == at).unwrap_or(0);
            let rest = sections[index].slides.split_off(place);
            let section = Section { name: name.to_owned(), id: id.as_str().into(), slides: rest };
            sections.insert(index + 1, section);
            if sections[index].slides.is_empty() && sections[index].name == "Default Section" {
                sections.remove(index);
            }
            document.set_sections(&sections);
            true
        })
    }

    pub fn rename_section(&mut self, section: usize, name: &str) -> bool {
        self.change_document("Rename Section", |document| {
            let mut sections = document.sections();
            let Some(section) = sections.get_mut(section) else { return false };
            section.name = name.to_owned();
            document.set_sections(&sections);
            true
        })
    }

    /// Removes a section. Its slides go to the one before it, or are deleted.
    pub fn remove_section(&mut self, section: usize, with_slides: bool) -> bool {
        self.change_document("Remove Section", |document| {
            let mut sections = document.sections();
            if section >= sections.len() {
                return false;
            }
            let removed = sections.remove(section);
            if with_slides {
                let slides: Vec<usize> = removed.slides.iter().filter_map(|id| document.index_of(*id)).collect();
                document.delete_slides(&slides);
            } else if let Some(before) = sections.get_mut(section.saturating_sub(1)) {
                match section {
                    0 => drop(before.slides.splice(0..0, removed.slides)),
                    _ => before.slides.extend(removed.slides),
                }
            }
            document.set_sections(&sections);
            true
        })
    }

    /// Moves a section with its slides in front of or behind the one beside it.
    pub fn move_section(&mut self, section: usize, down: bool) -> bool {
        self.change_document("Move Section", |document| {
            let mut sections = document.sections();
            let other = if down { section + 1 } else { section.wrapping_sub(1) };
            if section >= sections.len() || other >= sections.len() {
                return false;
            }
            sections.swap(section, other);
            let slides: Vec<usize> = sections[other].slides.iter().filter_map(|id| document.index_of(*id)).collect();
            let edge = match down {
                true => sections[section].slides.last().and_then(|id| Some(document.index_of(*id)? + 1)),
                false => sections[section].slides.first().and_then(|id| document.index_of(*id)),
            };
            if let Some(edge) = edge {
                document.move_slides(&slides, edge);
            }
            document.set_sections(&sections);
            true
        })
    }

    /// What stands at the bottom of the slide that is edited.
    pub fn footers(&self) -> Footers {
        // Notes and the masters of paper have others: `paper_footers`.
        let sheet = self.slide().map_or_else(|| self.sheet(), |slide| self.document().slide(slide));
        let find = |kind: PlaceholderKind| footer_of(&sheet, kind);
        Footers {
            date: find(PlaceholderKind::Date).map(|shape| date_of(shape)),
            has_number: find(PlaceholderKind::SlideNumber).is_some(),
            footer: find(PlaceholderKind::Footer).map(|shape| text_of(shape)),
            not_on_titles: false,
        }
    }

    /// Sets what stands at the bottom of the selected slides, or of all slides.
    pub fn set_footers(&mut self, footers: &Footers, to_all: bool) -> bool {
        let slides = self.chosen_slides();
        let changed = if to_all { (0..self.document().slide_count()).collect() } else { slides.clone() };
        let writer = self.footer_writer();
        self.run_slides("Header and Footer", |_, document| {
            for index in &changed {
                let slide = document.slide(*index);
                let Some((master, layout)) = document.layout_of(&slide) else { continue };
                let Some(layout) = document.layout(master, layout) else { continue };
                let is_bare = footers.not_on_titles && layout.attribute("type") == Some("title");
                document.change_slide(*index, |sheet| {
                    sheet.shapes.retain(|shape| shape.placeholder.as_ref().is_none_or(|place| !place.kind.is_footer()));
                    for shape in layout.shapes.iter().filter(|_| !is_bare) {
                        let Some(place) = &shape.placeholder else { continue };
                        let text = match place.kind {
                            PlaceholderKind::Date => footers.date.as_ref().map(|date| writer.date(date)),
                            PlaceholderKind::SlideNumber => footers.has_number.then(|| writer.number()),
                            PlaceholderKind::Footer => footers.footer.as_deref().map(TextBody::new),
                            _ => None,
                        };
                        let Some(text) = text else { continue };
                        let stem = shape.name.trim_end_matches(|last: char| last.is_ascii_digit() || last == ' ');
                        sheet.add_shape(Shape::placeholder(place.clone(), text), stem);
                    }
                });
            }
            Some(slides)
        })
    }

    fn footer_writer(&self) -> FooterWriter {
        FooterWriter { id: crate::model::new_guid((self.now, self.version())), now: self.now }
    }

    /// What stands in the corners of handouts and of pages of notes.
    pub fn paper_footers(&self) -> PaperFooters {
        let document = self.document();
        let Some(master) = document.handout_master().or_else(|| document.notes_master()) else {
            return PaperFooters { has_number: true, ..PaperFooters::default() };
        };
        let find = |kind| footer_of(&master, kind).filter(|_| master.shows_in_corner(kind).unwrap_or(true));
        PaperFooters {
            // An empty one is not seen, which is how it is in a new file.
            header: find(PlaceholderKind::Header).map(|shape| text_of(shape)).filter(|text| !text.is_empty()),
            date: find(PlaceholderKind::Date).map(|shape| date_of(shape)),
            footer: find(PlaceholderKind::Footer).map(|shape| text_of(shape)).filter(|text| !text.is_empty()),
            has_number: find(PlaceholderKind::SlideNumber).is_some(),
        }
    }

    /// Sets what stands in the corners of handouts and of all pages of notes.
    pub fn set_paper_footers(&mut self, footers: &PaperFooters) -> bool {
        let writer = self.footer_writer();
        self.change_document("Header and Footer", |document| {
            document.ensure_notes_master();
            document.ensure_handout_master();
            let size = document.notes_size();
            let text = |kind| match kind {
                PlaceholderKind::Header => footers.header.as_deref().map(TextBody::new),
                PlaceholderKind::Date => footers.date.as_ref().map(|date| writer.date(date)),
                PlaceholderKind::Footer => footers.footer.as_deref().map(TextBody::new),
                _ => footers.has_number.then(|| writer.number()),
            };
            for (master, first) in [(SheetRef::NotesMaster, [0, 1, 4, 5]), (SheetRef::HandoutMaster, [0, 1, 2, 3])] {
                document.change_sheet(master, |sheet| {
                    sheet.show_in_corners(|kind| text(kind).is_some());
                    for (kind, index) in crate::model::CORNERS.into_iter().zip(first) {
                        let Some(text) = text(kind) else { continue };
                        let id = footer_of(sheet, kind).map(|shape| shape.id);
                        let id = id.unwrap_or_else(|| sheet.add_corner(kind, index, size));
                        sheet.change_shape(id, |shape| shape.text_mut().paragraphs = text.paragraphs);
                    }
                });
            }
            let Some(master) = document.notes_master() else { return true };
            for slide in 0..document.slide_count() {
                if document.notes_sheet(slide).is_some() {
                    document.change_sheet(SheetRef::Notes(slide), |sheet| sheet.take_corners(&master));
                }
            }
            true
        })
    }

    /// Edits the layout or the master of the slide, or goes back to the slides.
    pub fn show_masters(&mut self, shows: bool) {
        let view = match (shows, self.view()) {
            (true, SheetRef::Slide(index) | SheetRef::Notes(index)) => {
                let layout = self.document().layout_of(&self.document().slide(index));
                layout.map_or(SheetRef::Master(0), |(master, layout)| SheetRef::Layout(master, layout))
            }
            (false, SheetRef::Master(_) | SheetRef::Layout(..)) => {
                SheetRef::Slide(self.state.slides.first().copied().unwrap_or(0))
            }
            _ => return,
        };
        self.set_view(view);
    }

    /// Adds a layout behind the one that is edited, as a copy of it.
    pub fn duplicate_layout(&mut self) -> bool {
        let (master, layout) = match self.view() {
            SheetRef::Layout(master, layout) => (master, layout),
            SheetRef::Master(master) => (master, self.document().layout_count(master).saturating_sub(1)),
            _ => return false,
        };
        self.run("Duplicate Layout", None, |editor| {
            let Some(new) = editor.state.document.duplicate_layout(master, layout) else { return false };
            editor.show_new_sheet(SheetRef::Layout(master, new))
        })
    }

    /// Adds a layout behind the one that is edited, with the title and the footers of its master.
    pub fn insert_layout(&mut self) -> bool {
        let (master, at) = match self.view() {
            SheetRef::Layout(master, layout) => (master, layout + 1),
            SheetRef::Master(master) => (master, 0),
            _ => return false,
        };
        self.run("Insert Layout", None, |editor| {
            let Some(new) = editor.state.document.insert_layout(master, at) else { return false };
            editor.show_new_sheet(SheetRef::Layout(master, new))
        })
    }

    /// Adds a master with the usual layouts.
    pub fn insert_master(&mut self) -> bool {
        matches!(self.view(), SheetRef::Layout(..) | SheetRef::Master(_))
            && self.run("Insert Slide Master", None, |editor| {
                let Some(new) = editor.state.document.insert_master() else { return false };
                editor.show_new_sheet(SheetRef::Master(new))
            })
    }

    /// Shows a layout or a master that came, or the one in the place of one that went.
    fn show_new_sheet(&mut self, view: SheetRef) -> bool {
        self.touch();
        self.state.view = view;
        self.state.selection = Selection::default();
        true
    }

    /// Whether the layout or the master that is edited can go: no slide uses it, and a master is not
    /// the only one.
    pub fn can_delete_layout(&self) -> bool {
        match self.view() {
            SheetRef::Master(_) if self.document().master_count() < 2 => false,
            view @ (SheetRef::Layout(..) | SheetRef::Master(_)) => !self.document().is_used(view),
            _ => false,
        }
    }

    /// Deletes the layout that is edited, or the master with its layouts, unless a slide uses it.
    pub fn delete_layout(&mut self) -> bool {
        let view = self.view();
        let is_layout = matches!(view, SheetRef::Layout(..));
        self.run(if is_layout { "Delete Layout" } else { "Delete Master" }, None, |editor| {
            let document = &mut editor.state.document;
            let next = match view {
                SheetRef::Layout(master, layout) if document.delete_layout(master, layout) => {
                    layout.checked_sub(1).map_or(SheetRef::Master(master), |before| SheetRef::Layout(master, before))
                }
                SheetRef::Master(master) if document.delete_master(master) => {
                    SheetRef::Master(master.min(document.master_count().saturating_sub(1)))
                }
                _ => return false,
            };
            editor.show_new_sheet(next)
        })
    }

    /// Names the layout that is edited. The name of a master is the one of its theme.
    pub fn rename_layout(&mut self, name: &str) -> bool {
        match self.view() {
            SheetRef::Layout(..) => self.run("Rename Layout", None, |editor| {
                editor.change_sheet(|sheet| sheet.name = name.to_owned()).is_some()
            }),
            SheetRef::Master(master) => self.run("Rename Master", None, |editor| {
                editor.state.document.change_theme(master, |theme| theme.set_name(name));
                editor.touch();
                true
            }),
            _ => false,
        }
    }

    /// What the layout or the master that is edited is called.
    pub fn layout_name(&self) -> Option<String> {
        match self.view() {
            SheetRef::Layout(..) => Some(self.sheet().name.clone()),
            SheetRef::Master(master) => Some(self.document().theme(master).name().to_owned()),
            _ => None,
        }
    }

    /// Whether the layout or the master that is edited has all of some placeholders: the title, the
    /// text or the footers.
    pub fn has_placeholders(&self, kinds: &[PlaceholderKind]) -> bool {
        let sheet = self.sheet();
        matches!(self.view(), SheetRef::Layout(..) | SheetRef::Master(_))
            && kinds.iter().all(|kind| sheet.has_placeholder(*kind))
    }

    /// Gives the layout or the master that is edited the title, the text or the footers, or takes
    /// them away.
    pub fn set_placeholders(&mut self, kinds: &[PlaceholderKind], has: bool) -> bool {
        if !matches!(self.view(), SheetRef::Layout(..) | SheetRef::Master(_)) {
            return false;
        }
        self.run("Master Layout", None, |editor| {
            let document = editor.state.document.clone();
            let change = |sheet: &mut Sheet| {
                // All of them change.
                kinds.iter().filter(|kind| document.set_placeholder(sheet, **kind, has)).count() > 0
            };
            let is_changed = editor.change_sheet(change).unwrap_or(false);
            if is_changed {
                editor.state.selection = Selection::default();
            }
            is_changed
        })
    }

    /// Adds a placeholder to the layout that is edited, which slides with the layout get.
    pub fn insert_placeholder(&mut self, kind: PlaceholderKind, is_vertical: bool, bounds: EmuRect) -> Option<u32> {
        let SheetRef::Layout(..) = self.view() else { return None };
        let (shape, name) = Presentation::new_placeholder(&self.sheet(), kind, is_vertical, bounds);
        self.insert_shape("Insert Placeholder", shape, name)
    }

    /// Whether the master that is edited, or the one of the layout, stays when no slide uses it.
    pub fn preserves_master(&self) -> bool {
        let (SheetRef::Layout(master, _) | SheetRef::Master(master)) = self.view() else { return false };
        self.document().master(master).and_then(|sheet| Some(sheet.attribute("preserve")? != "0")).unwrap_or(false)
    }

    pub fn set_preserves_master(&mut self, preserves: bool) -> bool {
        let (SheetRef::Layout(master, _) | SheetRef::Master(master)) = self.view() else { return false };
        self.run("Preserve Master", None, |editor| {
            let value = preserves.then_some("1");
            editor.state.document.change_master(master, |sheet| sheet.set_attribute("preserve", value));
            editor.touch();
            true
        })
    }
}

/// Takes everything off a placeholder that it does not get from its layout, except its content.
fn reset_shape(shape: &mut Shape) {
    if matches!(shape.content, crate::model::ShapeContent::Shape) {
        shape.properties = Arc::default();
    } else {
        shape.set_transform(None);
    }
    shape.style = None;
    let Some(text) = &mut shape.text else { return };
    let text = Arc::make_mut(text);
    (text.properties, text.list_style) = (Arc::default(), Arc::default());
    let all = text.all();
    text.change_characters(all, |own| {
        *own = CharacterProperties {
            language: own.language.clone(),
            click: own.click.clone(),
            hover: own.hover.clone(),
            ..CharacterProperties::default()
        };
    });
    text.change_paragraphs(all, |own| {
        *own = ParagraphProperties { level: own.level, ..ParagraphProperties::default() };
    });
}
