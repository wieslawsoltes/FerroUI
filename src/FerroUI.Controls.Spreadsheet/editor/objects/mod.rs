//! The selected pictures, shapes and charts as the format pane and the commands read and change them.

mod characters;
mod diagram_pane;
#[cfg(test)]
mod diagram_tests;
mod diagrams;
mod pane;
mod selection;
#[cfg(test)]
mod tests;

use super::SpreadsheetEditor;
use crate::charts::{chart_of, object_of, with_chart_changed};
use crate::grid::{ShapeCaret, SpreadsheetGrid};
use crate::objects::{change_drawing, change_look, each_shape, first_shape, markup_of};
use diagram_pane::DiagramPane;
use ferroui_base::media::Color;
use ferroui_base::{Ref, WeakRef};
use ferroui_controls::Control;
use ferroui_controls_office::format::{FormatChart, FormatLook, FormatSession};
use ferroui_controls_office::ColorPalette;
use ferroui_drawingml::color::{ColorMap, DrawingColor, Rgba};
use ferroui_drawingml::effect::Effects;
use ferroui_drawingml::fill::Fill;
use ferroui_drawingml::line::Line;
use ferroui_drawingml::picture::{Blip, PictureFill};
use ferroui_drawingml::properties::{edit, Appearance, ShapeProperties, ShapeStyle, Styled, ThemeContext};
use ferroui_drawingml::theme::Theme;
use ferroui_drawingml::three_d::{Scene3D, Shape3D};
use ferroui_openxml::{Element, SmallStr};
use ferroui_openxml_charts::edit::ChartEditor;
use ferroui_openxml_charts::{ChartKind, ChartSpace, Part, Place};
use ferroui_spreadsheet_core::drawing::{Drawing, DrawingContent};
use ferroui_spreadsheet_core::edit::Result;
use ferroui_spreadsheet_core::{RangeRef, SheetId, Workbook};
use ferroui_spreadsheet_rendering::PaintedDiagram;
use ferroui_spreadsheet_xlsx::theme_of;
use pane::ObjectPane;
use selection::SelectionPane;
use std::cell::{OnceCell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

/// What is beside the cells in place of the fields of a pivot table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SidePane {
    Format,
    Selection,
    Diagram,
}

/// Something that is done after the change of the drawings, as a step of its own.
type Then = Box<dyn FnOnce(&SpreadsheetEditor)>;

/// What is selected in the one drawing that is selected.
#[derive(Clone, Default)]
pub(crate) struct Chosen {
    part: Option<Part>,
    node: Option<SmallStr>,
    /// The SmartArt graphic as it is on the screen.
    diagram: Option<Rc<PaintedDiagram>>,
    /// The place in the text of the shape that is typed into.
    caret: Option<ShapeCaret>,
}

impl Chosen {
    fn of(grid: &SpreadsheetGrid) -> Self {
        let diagram = grid.shown_diagram().map(|shown| shown.painted);
        Self { part: grid.chart_part(), node: grid.diagram_node(), diagram, caret: grid.shape_caret() }
    }
}

/// The selected drawings of a worksheet, and the selected part of a chart. Changes of it are written
/// to the workbook together.
pub(crate) struct Objects {
    sheet: SheetId,
    /// In the order in which they were selected.
    drawings: Vec<Drawing>,
    chosen: Chosen,
    theme: Rc<Theme>,
    map: ColorMap,
    chart: OnceCell<Option<Rc<ChartSpace>>>,
    look: OnceCell<Option<Rc<Appearance>>>,
    /// What the step that can be undone is called; `None` while nothing is changed.
    name: Option<&'static str>,
    /// The part that is selected afterwards.
    next_part: Option<Option<Part>>,
    then: Vec<Then>,
    numbers: [Option<f64>; 3],
    /// The columns of a slicer, and the height and the width of its buttons.
    slicer: Option<[f64; 3]>,
    is_metric: bool,
}

impl Objects {
    fn new(workbook: &Workbook, theme: Rc<Theme>, ids: &[u32], chosen: Chosen) -> Self {
        let known = workbook.active().map(|sheet| &sheet.drawings);
        let find = |id: &u32| known?.iter().find(|drawing| drawing.id == *id).cloned();
        Self {
            sheet: workbook.active_sheet,
            drawings: ids.iter().filter_map(find).collect(),
            chosen,
            theme,
            map: ColorMap::default(),
            chart: OnceCell::new(),
            look: OnceCell::new(),
            name: None,
            next_part: None,
            then: Vec::new(),
            numbers: [None; 3],
            slicer: None,
            is_metric: false,
        }
    }

    fn write(&self, workbook: &mut Workbook) -> Result {
        let ids: Vec<u32> = self.drawings.iter().map(|drawing| drawing.id).collect();
        workbook.change_drawings(self.sheet, &ids, |drawing| {
            if let Some(changed) = self.drawings.iter().find(|changed| changed.id == drawing.id) {
                drawing.clone_from(changed);
            }
        })
    }

    fn context(&self) -> ThemeContext<'_> {
        ThemeContext { theme: &self.theme, map: &self.map }
    }

    fn first(&self) -> Option<&Drawing> {
        self.drawings.first()
    }

    /// The chart, when it is all that is selected.
    fn chart(&self) -> Option<&Rc<ChartSpace>> {
        let read = || match &self.drawings[..] {
            [drawing] => chart_of(drawing).map(Rc::new),
            _ => None,
        };
        self.chart.get_or_init(read).as_ref()
    }

    /// The part of the chart that is formatted: the selected one, or the ground.
    fn formatted_part(&self) -> Part {
        self.chosen.part.unwrap_or(Part::ChartArea)
    }

    /// The first shape among the selected drawings, and what it is in the theme.
    fn resolve_shape(&self) -> Option<Appearance> {
        let object = self.drawings.iter().filter(|drawing| !crate::charts::is_chart(drawing)).find_map(markup_of)?;
        let shape = first_shape(object.content())?;
        let properties = shape.child_local("spPr").map(ShapeProperties::read).unwrap_or_default();
        let style = shape.child_local("style").map(ShapeStyle::read);
        Some(Appearance::resolve(&[&properties], style.as_ref(), None, self.context()))
    }

    fn resolve_part(&self) -> Option<Appearance> {
        fn own<T>(value: T) -> Option<Styled<T>> {
            Some(Styled { value, placeholder: None })
        }
        let part = self.chart()?.properties_of(self.formatted_part())?;
        Some(Appearance {
            fill: part.fill.and_then(own),
            line: part.line.and_then(|line| own(Line::clone(&line))),
            effects: part.effects.and_then(own),
            scene: part.scene,
            shape: part.shape,
        })
    }

    /// What a gallery changes, when it is the same as what is selected now.
    pub(crate) fn scope(&self) -> ObjectScope {
        let ids = self.drawings.iter().map(|drawing| drawing.id).collect();
        ObjectScope { ids, chosen: self.chosen.clone(), theme: Rc::clone(&self.theme) }
    }

    pub(crate) fn has_chart(&self) -> bool {
        self.chart().is_some()
    }

    /// Whether it is a line, which has no fill.
    pub(crate) fn is_line(&self) -> bool {
        !<ObjectSession as FormatLook>::has_area(self)
    }

    pub(crate) fn change_effects(&mut self, change: &dyn Fn(&mut Effects)) {
        <ObjectSession as FormatLook>::change_effects(self, change);
    }

    /// The look of what is selected first, or of the selected part of a chart.
    pub(crate) fn look(&self) -> Option<&Rc<Appearance>> {
        let read = || match self.chart() {
            Some(_) => self.resolve_part(),
            None if self.has_diagram() => self.diagram_look(),
            None => self.resolve_shape(),
        };
        self.look.get_or_init(|| read().map(Rc::new)).as_ref()
    }

    fn is_picture(&self) -> bool {
        self.first().is_some_and(crate::charts::is_picture)
    }

    /// Notes a change with the name of its step.
    fn changed(&mut self, name: &'static str) {
        self.name.get_or_insert(name);
        (self.chart, self.look) = (OnceCell::new(), OnceCell::new());
    }

    /// Changes each of the selected drawings itself, such as its name.
    pub(crate) fn change_each(&mut self, name: &'static str, change: impl FnMut(&mut Drawing)) {
        self.drawings.iter_mut().for_each(change);
        self.changed(name);
    }

    /// Changes the markup of the selected shapes, lines and pictures, also of those in groups.
    fn change_shapes(&mut self, name: &'static str, change: &dyn Fn(&mut Element)) {
        self.drawings.iter_mut().for_each(|drawing| change_drawing(drawing, change));
        self.changed(name);
    }

    fn change_chart(&mut self, name: &'static str, change: impl FnOnce(&mut ChartEditor<'_>, &ChartSpace, Part) -> bool) -> bool {
        let (Some(space), part) = (self.chart().cloned(), self.formatted_part()) else { return false };
        let Some(object) = self.drawings.first().and_then(object_of) else { return false };
        let mut is_done = false;
        let Some(object) = with_chart_changed(object, |editor| is_done = change(editor, &space, part)) else { return false };
        if is_done {
            self.drawings[0].content = DrawingContent::Other(Arc::new(object));
            self.changed(name);
        }
        is_done
    }

    /// Fills the shapes, or the selected part of a chart.
    pub(crate) fn fill(&mut self, fill: &Fill) {
        if self.chart().is_some() {
            self.change_chart("Shape Fill", |chart, space, part| chart.set_fill(space, part, fill));
        } else if self.has_diagram() {
            self.change_diagram_look("Shape Fill", &|own, _| own.fill = Some(fill.clone()));
        } else {
            self.change_shapes("Shape Fill", &|shape| change_look(shape, |own| own.fill = Some(fill.clone())));
        }
    }

    pub(crate) fn outline(&mut self, change: &dyn Fn(&mut Line)) {
        if self.chart().is_some() {
            self.change_chart("Shape Outline", |chart, space, part| chart.change_line(space, part, change));
            return;
        }
        if self.has_diagram() {
            self.change_diagram_look("Shape Outline", &|own, seen| {
                let mut line = seen.line.as_ref().map(|line| line.value.clone()).unwrap_or_default();
                change(&mut line);
                own.line = Some(Arc::new(line));
            });
            return;
        }
        let Self { theme, map, .. } = self;
        let (theme, map) = (Rc::clone(theme), map.clone());
        self.change_shapes("Shape Outline", &|shape| {
            let style = shape.child_local("style").map(ShapeStyle::read);
            change_look(shape, |own| {
                let seen = Appearance::resolve(&[own], style.as_ref(), None, ThemeContext { theme: &theme, map: &map });
                let mut line = seen.line.map(|line| line.value).unwrap_or_default();
                change(&mut line);
                own.line = Some(Arc::new(line));
            });
        });
    }

    fn change_solid_look(&mut self, name: &'static str, change: &dyn Fn(&mut ShapeProperties, &Appearance)) {
        if self.has_diagram() {
            self.change_diagram_look(name, change);
            return;
        }
        let (theme, map) = (Rc::clone(&self.theme), self.map.clone());
        self.change_shapes(name, &|shape| {
            let style = shape.child_local("style").map(ShapeStyle::read);
            change_look(shape, |own| {
                let seen = Appearance::resolve(&[own], style.as_ref(), None, ThemeContext { theme: &theme, map: &map });
                change(own, &seen);
            });
        });
    }

    /// Fills the shapes, or the selected part of a chart, with an image.
    fn fill_with_image(&mut self, data: &Arc<[u8]>, content_type: &str) {
        if self.has_diagram() {
            return self.fill_node_with_image(data, content_type);
        }
        let part = self.chart().is_some().then(|| self.formatted_part());
        for drawing in &mut self.drawings {
            let Some(object) = markup_of(drawing) else { continue };
            let (object, relationship) = object.with_image(data, content_type);
            let fill = Fill::Picture(Box::new(PictureFill::stretched(Blip::embedded(relationship))));
            let object = match part {
                Some(part) => with_chart_changed(&object, |chart| {
                    chart.format(part, |own| edit::set_fill(own, Some(&fill)));
                }),
                None => Some(object.with_changes(|element| {
                    each_shape(element, &|shape| change_look(shape, |own| own.fill = Some(fill.clone())));
                })),
            };
            if let Some(object) = object {
                drawing.content = DrawingContent::Other(Arc::new(object));
            }
        }
        self.changed("Shape Fill");
    }

    fn does_later(&mut self, run: impl FnOnce(&SpreadsheetEditor) + 'static) {
        self.then.push(Box::new(run));
    }
}

/// A change of what is selected, which is shown before it is made.
type ObjectChange<'a> = &'a dyn Fn(&mut Objects, &Workbook);

/// The drawings that a gallery changes, and the part of a chart.
#[derive(Clone)]
pub(crate) struct ObjectScope {
    ids: Rc<[u32]>,
    chosen: Chosen,
    theme: Rc<Theme>,
}

impl ObjectScope {
    /// A change of a workbook that changes the drawings.
    pub fn change(
        &self,
        change: impl Fn(&mut Objects) + 'static,
    ) -> impl Fn(&mut Workbook, SheetId, &[RangeRef]) -> Result + 'static {
        let own = self.clone();
        move |workbook: &mut Workbook, _, _: &[RangeRef]| {
            let mut objects = Objects::new(workbook, Rc::clone(&own.theme), &own.ids, own.chosen.clone());
            change(&mut objects);
            objects.write(workbook)
        }
    }
}

/// The selection of an editor for a form of the format pane.
#[derive(Default)]
pub(crate) struct ObjectSession {
    editor: RefCell<Option<WeakRef<SpreadsheetEditor>>>,
}

impl ObjectSession {
    pub(super) fn of(editor: &SpreadsheetEditor) -> Self {
        Self { editor: RefCell::new(Some(editor.to_ref().downgrade())) }
    }

    fn editor(&self) -> Option<Ref<SpreadsheetEditor>> {
        self.editor.borrow().as_ref()?.upgrade()
    }

    fn objects(&self) -> Objects {
        let objects = self.editor().and_then(|editor| editor.objects());
        objects.unwrap_or_else(|| Objects::new(&Workbook::default(), Rc::new(Theme::office()), &[], Chosen::default()))
    }
}

impl SpreadsheetEditor {
    /// What is selected among the drawings; `None` without a session.
    pub(crate) fn objects(&self) -> Option<Objects> {
        let (session, grid) = (self.session()?, self.grid());
        let source = session.source();
        let ids = grid.selected_drawings();
        let chosen = Chosen::of(grid);
        let mut objects =
            session.read_workbook(|workbook| Objects::new(workbook, Rc::new(theme_of(source.theme(), workbook)), &ids, chosen));
        // The chart that is on the screen does not have to be read again.
        if let Some(chart) = Some(&ids[..]).filter(|ids| ids.len() == 1).and_then(|ids| grid.painted_chart(ids[0])) {
            objects.chart = OnceCell::from(Some(Rc::clone(&chart.space)));
        }
        objects.numbers = self.drawing_numbers();
        objects.slicer = self.slicer_numbers();
        objects.is_metric = self.is_metric();
        Some(objects)
    }

    /// Changes what is selected among the drawings as one step. Says whether something was changed.
    pub(crate) fn change_objects(&self, change: impl FnOnce(&mut Objects)) -> bool {
        let Some(session) = self.session().filter(|_| !self.is_read_only()) else { return false };
        // A preview is not what the change begins with.
        session.preview(None);
        let Some(mut objects) = self.objects().filter(|objects| !objects.drawings.is_empty()) else { return false };
        change(&mut objects);
        self.take_objects(objects)
    }

    /// Writes what was changed.
    fn take_objects(&self, mut objects: Objects) -> bool {
        let Some(session) = self.session().filter(|_| !self.is_read_only()) else { return false };
        let mut is_done = false;
        if let Some(name) = objects.name {
            is_done = session.edit(name, None, |workbook| objects.write(workbook)).is_some();
        }
        if let Some(part) = objects.next_part {
            self.grid().select_chart_part(part);
        }
        for run in std::mem::take(&mut objects.then) {
            run(self);
            is_done = true;
        }
        is_done
    }
}

/// The panes for drawings, which are made when they are shown first.
#[derive(Default)]
pub(super) struct ObjectPanes {
    format: OnceCell<ObjectPane>,
    selection: OnceCell<Rc<SelectionPane>>,
    diagram: OnceCell<DiagramPane>,
}

impl SpreadsheetEditor {
    /// Whether the pane that formats shapes, pictures and charts is beside the cells.
    pub fn shows_format_pane(&self) -> bool {
        self.side.get() == Some(SidePane::Format)
    }

    pub fn set_shows_format_pane(&self, value: bool) {
        self.show_side(SidePane::Format, value);
    }

    /// Whether the pane with the names of all drawings is beside the cells.
    pub fn shows_selection_pane(&self) -> bool {
        self.side.get() == Some(SidePane::Selection)
    }

    pub fn set_shows_selection_pane(&self, value: bool) {
        self.show_side(SidePane::Selection, value);
    }

    /// Whether the pane with the text of the selected SmartArt graphic is beside the cells.
    pub fn shows_diagram_pane(&self) -> bool {
        self.side.get() == Some(SidePane::Diagram)
    }

    pub fn set_shows_diagram_pane(&self, value: bool) {
        self.show_side(SidePane::Diagram, value);
    }

    /// Shows the text of the selected SmartArt graphic with the caret in that of a node.
    pub(super) fn write_in_diagram(&self) -> bool {
        self.set_shows_diagram_pane(true);
        self.panes.diagram.get().is_some_and(|pane| pane.go_to_selected(self))
    }

    fn show_side(&self, pane: SidePane, value: bool) {
        let next = match value {
            true => Some(pane),
            false => self.side.get().filter(|shown| *shown != pane),
        };
        if self.side.replace(next) != next {
            self.update_side();
            self.post_status();
        }
    }

    /// Shows the pane for drawings in place of the list of fields, and what is in it.
    pub(super) fn update_side(&self) {
        let shown = self.side.get();
        let children = self.side_host.children();
        let show = |control: &Ref<Control>, pane: SidePane| {
            if !children.contains(control) {
                children.add(control.clone());
            }
            control.set_is_visible(shown == Some(pane));
        };
        if shown == Some(SidePane::Format) {
            self.panes.format.get_or_init(|| ObjectPane::new(self));
        }
        if shown == Some(SidePane::Selection) {
            self.panes.selection.get_or_init(|| SelectionPane::new(self));
        }
        if shown == Some(SidePane::Diagram) {
            self.panes.diagram.get_or_init(|| DiagramPane::new(self));
        }
        if let Some(pane) = self.panes.diagram.get() {
            show(pane.control(), SidePane::Diagram);
            if shown == Some(SidePane::Diagram) {
                pane.update();
            }
        }
        if let Some(pane) = self.panes.format.get() {
            show(pane.control(), SidePane::Format);
            if shown == Some(SidePane::Format) {
                pane.update();
            }
        }
        if let Some(pane) = self.panes.selection.get() {
            show(pane.control(), SidePane::Selection);
            if shown == Some(SidePane::Selection) {
                pane.update();
            }
        }
        self.update_fields();
    }
}

impl SpreadsheetEditor {
    /// Shows what a change of the selected drawings would do; `None` ends it.
    fn show_objects(&self, change: Option<ObjectChange<'_>>) {
        let Some(session) = self.session().filter(|_| !self.is_read_only()) else { return };
        let Some(change) = change else { return session.preview(None) };
        let (ids, chosen, source) = (self.grid().selected_drawings(), Chosen::of(self.grid()), session.source());
        session.preview(Some(&|workbook: &mut Workbook| {
            let mut objects = Objects::new(workbook, Rc::new(theme_of(source.theme(), workbook)), &ids, chosen.clone());
            change(&mut objects, workbook);
            objects.write(workbook)
        }));
    }

    pub(super) fn preview_objects(&self, change: Option<impl Fn(&mut Objects, &Workbook)>) {
        self.show_objects(change.as_ref().map(|change| change as _));
    }
}

impl FormatSession for ObjectSession {
    type Editor = Objects;

    fn read<T>(&self, read: impl FnOnce(&Objects) -> T) -> T {
        read(&self.objects())
    }

    fn edit<T>(&self, edit: impl FnOnce(&mut Objects) -> T) -> T {
        let editor = self.editor();
        // A preview is not what the change begins with.
        if let Some(session) = editor.as_ref().and_then(|editor| editor.session()) {
            session.preview(None);
        }
        let mut objects = self.objects();
        let result = edit(&mut objects);
        if let Some(editor) = editor {
            editor.take_objects(objects);
        }
        result
    }

    fn preview(&self, edit: Option<&dyn Fn(&mut Objects)>) {
        if let Some(editor) = self.editor() {
            editor.show_objects(
                edit.map(|edit| move |objects: &mut Objects, _: &Workbook| edit(objects)).as_ref().map(|edit| edit as _),
            );
        }
    }

    fn set_scheme(editor: &Objects, palette: &ColorPalette) {
        palette.set_scheme(&editor.theme.colors, &editor.map);
    }

    fn resolve(editor: &Objects, color: &DrawingColor, style: Option<Rgba>) -> Color {
        color.resolve(&editor.context().colors(style)).to_color()
    }
}

impl FormatLook for ObjectSession {
    fn look(editor: &Objects) -> Option<Rc<Appearance>> {
        editor.look().cloned()
    }

    fn has_area(editor: &Objects) -> bool {
        if editor.chart().is_some() {
            return !editor.formatted_part().is_line();
        }
        if editor.has_diagram() {
            return editor.look().is_some();
        }
        let is_area = |object: ferroui_spreadsheet_xlsx::DrawingObject| {
            first_shape(object.content()).is_some_and(|shape| shape.local != "cxnSp")
        };
        editor.first().and_then(markup_of).is_some_and(is_area)
    }

    fn has_line(editor: &Objects) -> bool {
        editor.look().is_some()
    }

    /// A chart has a depth of its own.
    fn can_be_solid(editor: &Objects) -> bool {
        Self::has_area(editor) && editor.chart().is_none()
    }

    fn set_fill(editor: &mut Objects, fill: &Fill) {
        editor.fill(fill);
    }

    fn has_automatic_look(editor: &Objects) -> bool {
        editor.chart().is_some()
    }

    fn clear_fill(editor: &mut Objects) {
        editor.change_chart("Shape Fill", |chart, space, part| chart.clear_fill(space, part));
    }

    fn clear_line(editor: &mut Objects) {
        editor.change_chart("Shape Outline", |chart, _, part| chart.clear_line(part));
    }

    fn change_line(editor: &mut Objects, change: &dyn Fn(&mut Line)) {
        editor.outline(change);
    }

    fn change_effects(editor: &mut Objects, change: &dyn Fn(&mut Effects)) {
        if editor.chart().is_some() {
            editor.change_chart("Shape Effects", |chart, space, part| chart.change_effects(space, part, change));
            return;
        }
        editor.change_solid_look("Shape Effects", &|own, seen| {
            let mut effects = seen.effects.as_ref().map(|effects| Effects::clone(&effects.value)).unwrap_or_default();
            change(&mut effects);
            own.effects = Some(Arc::new(effects));
        });
    }

    fn change_solid(editor: &mut Objects, change: &dyn Fn(&mut Shape3D)) {
        editor.change_solid_look("3-D Format", &|own, seen| {
            let mut solid = seen.shape.as_deref().cloned().unwrap_or_default();
            change(&mut solid);
            own.shape = Some(Arc::new(solid));
            if own.scene.is_none() {
                own.scene = seen.scene.clone().or_else(|| Some(Arc::new(Scene3D::default())));
            }
        });
    }

    fn change_scene(editor: &mut Objects, change: &dyn Fn(&mut Scene3D)) {
        editor.change_solid_look("3-D Rotation", &|own, seen| {
            let mut scene = seen.scene.as_deref().cloned().unwrap_or_default();
            change(&mut scene);
            own.scene = Some(Arc::new(scene));
        });
    }
}

impl FormatChart for ObjectSession {
    fn read_chart<T>(editor: &Objects, read: impl FnOnce(&ChartSpace) -> T) -> Option<T> {
        editor.chart().map(|chart| read(chart))
    }

    fn chart_part(editor: &Objects) -> Option<Part> {
        editor.chosen.part
    }

    fn change_chart(editor: &mut Objects, name: &'static str, change: impl FnOnce(&mut ChartEditor<'_>) -> bool) -> bool {
        editor.change_chart(name, |chart, _, _| change(chart))
    }

    fn series_kind(editor: &Objects) -> Option<(usize, ChartKind, bool)> {
        let (part, space) = (editor.chosen.part?, editor.chart()?);
        let mut markup = object_of(editor.first()?)?.chart()?.markup()?.as_ref().clone();
        ChartEditor::new(&mut markup, Place::Worksheet).ok()?.series_kind(space, part)
    }

    fn set_series_kind(editor: &mut Objects, index: usize, kind: ChartKind, is_secondary: bool) -> bool {
        let order = editor.chart().and_then(|chart| chart.series().nth(index).map(|(_, series)| series.order));
        let is_done = editor.change_chart("Series Chart Type", |chart, _, _| {
            chart.set_series_kind(index, kind, is_secondary);
            true
        });
        // The series can be in another group now.
        let part = order.and_then(|order| editor.chart()?.part_of_order(order));
        editor.next_part = Some(part);
        is_done
    }
}
