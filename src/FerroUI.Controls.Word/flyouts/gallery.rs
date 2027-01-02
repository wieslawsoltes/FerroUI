//! A gallery in a flyout: its tiles, what they do, and the commands under them.

use crate::commands::WordCommand;
use crate::word_editor::WordEditor;
use ferroui_base::layout::HorizontalAlignment;
use ferroui_base::{Ref, Thickness, WeakRef};
use ferroui_controls::primitives::ScrollBarVisibility;
use ferroui_controls::{Control, ScrollViewer, Separator, StackPanel};
use ferroui_controls_office::{
    flyout_row, ColorPalette, DrawTile, OfficeIcon, PaletteColor, Tile, TileGallery, TileGroup,
    TileLabels,
};
use ferroui_word_model::edit::{Action, Editor};
use std::rc::Rc;

/// How high a gallery gets before it scrolls.
const MAX_HEIGHT: f64 = 460.0;

/// The room in a flyout, which has a width that it does not exceed, and that for the scroll bar.
const MAX_WIDTH: f64 = 430.0;
const BAR: f64 = 14.0;

/// An edit that can be shown before it is made.
pub(super) type Run = Rc<dyn Fn(&mut Editor)>;

/// What a row does.
pub(super) type Act = Rc<dyn Fn(&WordEditor)>;

/// What the editor does after a choice was made, by its index.
pub(super) type After = Rc<dyn Fn(&WordEditor, usize)>;

/// Something a gallery offers.
pub(super) struct Choice {
    pub name: String,
    pub draw: DrawTile,
    pub run: Run,
}

impl Choice {
    pub fn new(
        name: impl Into<String>,
        draw: DrawTile,
        run: impl Fn(&mut Editor) + 'static,
    ) -> Self {
        Self {
            name: name.into(),
            draw,
            run: Rc::new(run),
        }
    }
}

/// Choices that belong together, under a title.
pub(super) struct Part {
    pub title: String,
    pub choices: Vec<Choice>,
}

/// Something under the tiles.
pub(super) enum Row {
    Command(WordCommand),
    /// A text, an icon, and what it does.
    Other(String, &'static str, Act),
}

pub(super) struct Gallery {
    pub parts: Vec<Part>,
    /// The size of a tile, without its label.
    pub tile: (f64, f64),
    pub columns: i32,
    pub labels: TileLabels,
    pub selected: Option<usize>,
    /// Whether the pages show what the tile under the pointer would do.
    pub previews: bool,
    /// What the editor does after one of the choices was made.
    pub after: Option<After>,
    pub rows: Vec<Row>,
}

impl Gallery {
    pub fn new(tile: (f64, f64), columns: i32) -> Self {
        Self {
            parts: Vec::new(),
            tile,
            columns,
            labels: TileLabels::None,
            selected: None,
            previews: true,
            after: None,
            rows: Vec::new(),
        }
    }

    pub fn part(mut self, title: impl Into<String>, choices: Vec<Choice>) -> Self {
        self.parts.push(Part {
            title: title.into(),
            choices,
        });
        self
    }

    pub fn labels(mut self, labels: TileLabels) -> Self {
        self.labels = labels;
        self
    }

    pub fn selected(mut self, selected: Option<usize>) -> Self {
        self.selected = selected;
        self
    }

    pub fn rows(mut self, commands: &[WordCommand]) -> Self {
        self.rows.extend(commands.iter().copied().map(Row::Command));
        self
    }

    pub fn row(
        mut self,
        text: &str,
        icon: &'static str,
        run: impl Fn(&WordEditor) + 'static,
    ) -> Self {
        self.rows
            .push(Row::Other(text.to_owned(), icon, Rc::new(run)));
        self
    }

    /// The way to all that the pane for the look of an object has.
    pub fn more(self, text: &str) -> Self {
        self.row(text, "FormatPane", |editor| {
            editor.run(WordCommand::FormatPane);
        })
    }

    /// For choices that are not seen where the caret is, or that take long.
    pub fn without_preview(mut self) -> Self {
        self.previews = false;
        self
    }

    pub fn after(mut self, run: impl Fn(&WordEditor, usize) + 'static) -> Self {
        self.after = Some(Rc::new(run));
        self
    }

    /// The control of the gallery. `done` closes what it is in.
    pub fn control(self, editor: &WordEditor, done: &Rc<dyn Fn()>) -> Ref<Control> {
        let (tile, columns) = (self.tile, self.columns);
        let choices = Rc::new(FlyoutChoices::new(self, editor));
        let stack = StackPanel::new();
        stack.set_spacing(2.0);
        if choices.count() > 0 {
            let tiles = tiles(&choices, done);
            tiles.set_columns(columns);
            tiles.set_tile_size(fitting(tile.0, columns), tile.1);
            let scroll = ScrollViewer::new();
            scroll.set_horizontal_scroll_bar_visibility(ScrollBarVisibility::Disabled);
            scroll.set_max_height(MAX_HEIGHT);
            scroll.set_content(Some(Rc::new(tiles)));
            stack.children().add(scroll);
        }
        choices.add_rows(&stack, done);
        stack.upcast()
    }
}

/// A command under a gallery of the editor.
#[derive(Clone, Debug, PartialEq)]
pub struct FlyoutRow {
    pub text: String,
    /// The name of its icon, or nothing.
    pub icon: &'static str,
    pub is_enabled: bool,
    /// Whether it is on, for one that can be.
    pub is_checked: Option<bool>,
}

/// What a gallery of the editor offers for what is selected now, for a ribbon that shows it in a
/// control of its own.
pub struct FlyoutChoices {
    gallery: Gallery,
    editor: WeakRef<WordEditor>,
}

impl FlyoutChoices {
    pub(super) fn new(gallery: Gallery, editor: &WordEditor) -> Self {
        Self {
            gallery,
            editor: editor.to_ref().downgrade(),
        }
    }

    /// The tiles in their groups. What they show is made when they are first drawn.
    pub fn groups(&self) -> Vec<TileGroup> {
        let group = |part: &Part| {
            let tile = |choice: &Choice| Tile {
                name: choice.name.clone(),
                draw: Rc::clone(&choice.draw),
            };
            TileGroup::new(part.title.clone(), part.choices.iter().map(tile).collect())
        };
        self.gallery.parts.iter().map(group).collect()
    }

    /// The number of the tiles of all groups.
    pub fn count(&self) -> usize {
        let parts = self.gallery.parts.iter();
        parts.map(|part| part.choices.len()).sum()
    }

    /// The size of a tile that suits what it shows, without a label.
    pub fn tile_size(&self) -> (f64, f64) {
        self.gallery.tile
    }

    /// Where the tiles have their names.
    pub fn labels(&self) -> TileLabels {
        self.gallery.labels
    }

    /// The tile that what is selected has now.
    pub fn selected(&self) -> Option<usize> {
        self.gallery.selected
    }

    /// What is under the tiles.
    pub fn rows(&self) -> Vec<FlyoutRow> {
        let Some(editor) = self.editor.upgrade() else {
            return Vec::new();
        };
        let Some(format) = editor.canvas().format() else {
            return Vec::new();
        };
        let row = |row: &Row| match row {
            Row::Command(command) => {
                let state = editor.canvas().state(*command, &format);
                FlyoutRow {
                    text: command.menu_name(),
                    icon: command.icon(),
                    is_enabled: state.is_enabled,
                    is_checked: command.is_option().then_some(state.is_checked),
                }
            }
            Row::Other(text, icon, _) => FlyoutRow {
                text: text.clone(),
                icon,
                is_enabled: !editor.is_read_only(),
                is_checked: None,
            },
        };
        self.gallery.rows.iter().map(row).collect()
    }

    /// Does what a row stands for.
    pub fn pick_row(&self, index: usize) {
        let Some(editor) = self.editor.upgrade() else {
            return;
        };
        self.preview(None);
        editor.canvas().focus();
        match self.gallery.rows.get(index) {
            Some(Row::Command(command)) => {
                editor.run(*command);
            }
            Some(Row::Other(.., run)) => run(&editor),
            None => {}
        }
    }

    fn add_rows(self: &Rc<Self>, stack: &StackPanel, done: &Rc<dyn Fn()>) {
        let rows = self.rows();
        if !rows.is_empty() && stack.children().count() > 0 {
            stack.children().add(Separator::new());
        }
        for (index, row) in rows.into_iter().enumerate() {
            let icon = OfficeIcon::of(row.icon);
            let text = match row.is_checked {
                Some(true) => format!("{} \u{2713}", row.text),
                _ => row.text,
            };
            let button = flyout_row(&text, icon.as_deref().map(|icon| -> &Control { icon }));
            button.set_is_enabled(row.is_enabled);
            let (choices, done) = (Rc::clone(self), Rc::clone(done));
            button.click(move |_, _| {
                done();
                choices.pick_row(index);
            });
            stack.children().add(button);
        }
    }

    fn run(&self, index: usize) -> Option<Run> {
        let mut choices = self.gallery.parts.iter().flat_map(|part| &part.choices);
        choices.nth(index).map(|choice| Rc::clone(&choice.run))
    }

    /// Shows on the pages what a tile would do, or the document as it is. Galleries whose tiles
    /// say enough show nothing.
    pub fn preview(&self, index: Option<usize>) {
        let editor = self.editor.upgrade();
        let Some(session) = editor.and_then(|editor| editor.session()) else {
            return;
        };
        let index = index.filter(|_| self.gallery.previews);
        match index.and_then(|index| self.run(index)) {
            Some(run) => session.preview(Some(&|editor: &mut Editor| run(editor))),
            None => session.preview(None),
        }
    }

    /// Does what a tile stands for.
    pub fn pick(&self, index: usize) -> bool {
        let Some(editor) = self.editor.upgrade() else {
            return false;
        };
        let (Some(session), Some(run)) = (editor.session(), self.run(index)) else {
            return false;
        };
        session.preview(None);
        if editor.is_read_only() {
            return false;
        }
        session.edit(|editor| editor.change(Action::Format, |editor| run(editor)));
        if let Some(after) = &self.gallery.after {
            after(&editor, index);
        }
        editor.canvas().focus();
        true
    }
}

/// The width of tiles with which all columns fit into a flyout.
pub(super) fn fitting(width: f64, columns: i32) -> f64 {
    width.min(((MAX_WIDTH - BAR) / f64::from(columns)).floor())
}

fn tiles(choices: &Rc<FlyoutChoices>, done: &Rc<dyn Fn()>) -> Ref<TileGallery> {
    let tiles = TileGallery::new();
    let (width, height) = choices.tile_size();
    tiles.set_tile_size(width, height);
    tiles.set_labels(choices.labels());
    tiles.set_horizontal_alignment(HorizontalAlignment::Left);
    tiles.set_margin(Thickness::new(0.0, 0.0, BAR, 0.0));
    tiles.set_groups(choices.groups());
    tiles.set_selected(choices.selected());
    let seen = Rc::clone(choices);
    tiles.previewed(move |index| seen.preview(index)).detach();
    let (choices, done) = (Rc::clone(choices), Rc::clone(done));
    tiles
        .picked(move |index| {
            done();
            choices.pick(index);
        })
        .detach();
    tiles
}

/// Puts commands under what a flyout has in it.
pub(super) fn add_rows(
    stack: &StackPanel,
    rows: Vec<Row>,
    editor: &WordEditor,
    done: &Rc<dyn Fn()>,
) {
    let gallery = Gallery {
        rows,
        ..Gallery::new((0.0, 0.0), 1)
    };
    Rc::new(FlyoutChoices::new(gallery, editor)).add_rows(stack, done);
}

/// A palette whose colors are seen on the page while the pointer is over them.
pub(super) fn palette(
    editor: &WordEditor,
    (automatic, none): (bool, Option<&str>),
    selected: Option<PaletteColor>,
    done: &Rc<dyn Fn()>,
    set: impl Fn(&mut Editor, PaletteColor) + 'static,
    picked: impl Fn(&WordEditor, PaletteColor) + 'static,
) -> Ref<ColorPalette> {
    let palette = ColorPalette::new();
    if let Some(session) = editor.session() {
        let colors = crate::colors::Colors::of(&session);
        palette.set_scheme(&colors.scheme, &colors.map);
    }
    if automatic {
        palette.set_automatic(Some(ferroui_base::media::Color::from_rgb(0, 0, 0)));
    }
    palette.set_none(none);
    palette.set_selected(selected);
    let set = Rc::new(set);
    let (weak, change) = (editor.to_ref().downgrade(), Rc::clone(&set));
    palette
        .previewed(move |color| {
            let editor = weak.upgrade();
            let Some(session) = editor.and_then(|editor| editor.session()) else {
                return;
            };
            match color {
                Some(color) => {
                    session.preview(Some(&|editor: &mut Editor| change(editor, color)));
                }
                None => session.preview(None),
            }
        })
        .detach();
    let (weak, done) = (editor.to_ref().downgrade(), Rc::clone(done));
    palette
        .picked(move |color| {
            let Some(editor) = weak.upgrade() else { return };
            let Some(session) = editor.session() else {
                return;
            };
            done();
            session.preview(None);
            session.edit(|editor| set(editor, color));
            picked(&editor, color);
            editor.canvas().focus();
        })
        .detach();
    palette
}
