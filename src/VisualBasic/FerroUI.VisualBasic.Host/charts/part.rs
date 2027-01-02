//! A part of a chart with its look, its text and its place.

use super::{area_of, failed, is_same, no, unable, ChartOwner};
use crate::drawing::{DrawnObject, FillFormat, GlowFormat, LineFormat, ShadowFormat, SoftEdgeFormat, TextFrame2, TextRange2};
use ferroui_drawingml::color::ColorMap;
use ferroui_drawingml::fill::Fill;
use ferroui_drawingml::line::Line;
use ferroui_drawingml::properties::{edit as set, ShapeProperties, ShapeStyle};
use ferroui_drawingml::text::{CharacterProperties, TextAlignment, TextAnchor, TextBody};
use ferroui_drawingml::theme::Theme;
use ferroui_geometry::Rect;
use ferroui_openxml::xml::Element;
use ferroui_openxml::Ns;
use ferroui_openxml_charts::edit::{data_of, ChartEditor, DataReference};
use ferroui_openxml_charts::model::{ChartText, ManualLayout, Title};
use ferroui_openxml_charts::{ChartColors, ChartSpace, Part};
use ferroui_visualbasic_runtime::{CallKind, ClassBuilder, Fault, HostObject, Library, Object, Outcome, Value};
use std::rc::Rc;
use std::sync::Arc;

/// Which part of a chart it is. A series is known by its number in the file (`c:idx`), which it
/// keeps when others come or go; points, labels and trendlines count from 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PartOf {
    /// A part without a series.
    Plain(Part),
    /// The labels of an axis.
    TickLabels(u32),
    Walls,
    Series(u32),
    Point(u32, usize),
    /// All labels of a series.
    Labels(u32),
    Label(u32, usize),
    LeaderLines(u32),
    Trendline(u32, usize),
    TrendlineLabel(u32, usize),
    ErrorBars(u32),
}

/// `ChartArea`, `Axis`, `Series`, `Point` and the other parts of a chart.
#[derive(Clone)]
pub struct ChartPart {
    pub(crate) chart: Rc<dyn ChartOwner>,
    pub(crate) of: PartOf,
}

impl PartialEq for ChartPart {
    fn eq(&self, other: &Self) -> bool {
        self.of == other.of && self.chart.key() == other.chart.key()
    }
}

impl HostObject for ChartPart {
    fn class(&self) -> (&'static str, &'static str) {
        (self.chart.library(), self.class_name())
    }

    fn is(&self, other: &dyn HostObject) -> bool {
        is_same(self, other)
    }
}

/// Where a series is in the chart.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Spot {
    pub group: usize,
    pub series: usize,
}

impl ChartPart {
    pub fn new(chart: &Rc<dyn ChartOwner>, of: PartOf) -> Self {
        Self { chart: chart.clone(), of }
    }

    /// The object for a part as the chart names it.
    pub fn of_part(chart: &Rc<dyn ChartOwner>, part: Part) -> Outcome<Self> {
        let space = chart.space()?;
        let index = |group: usize, series: usize| {
            space.series_at(group, series).map(|series| series.index).ok_or_else(|| Fault::error(9))
        };
        Ok(Self::new(
            chart,
            match part {
                Part::Series { group, series } => PartOf::Series(index(group, series)?),
                Part::Point { group, series, point } => PartOf::Point(index(group, series)?, point),
                Part::Label { group, series, point } => PartOf::Label(index(group, series)?, point),
                Part::Trendline { group, series, index: at } => PartOf::Trendline(index(group, series)?, at),
                Part::TrendlineLabel { group, series, index: at } => PartOf::TrendlineLabel(index(group, series)?, at),
                Part::ErrorBars { group, series, .. } => PartOf::ErrorBars(index(group, series)?),
                part => PartOf::Plain(part),
            },
        ))
    }

    pub(crate) fn class_name(&self) -> &'static str {
        match self.of {
            PartOf::Plain(part) => match part {
                Part::ChartArea => "ChartArea",
                Part::PlotArea => "PlotArea",
                Part::Title => "ChartTitle",
                Part::Legend => "Legend",
                Part::LegendEntry(_) => "LegendEntry",
                Part::Axis(_) => "Axis",
                Part::AxisTitle(_) => "AxisTitle",
                Part::AxisUnit(_) => "DisplayUnitLabel",
                Part::MajorGrid(_) | Part::MinorGrid(_) => "Gridlines",
                Part::SeriesLines(_) => "SeriesLines",
                Part::DropLines(_) => "DropLines",
                Part::HighLowLines(_) => "HiLoLines",
                Part::UpBars(_) => "UpBars",
                Part::DownBars(_) => "DownBars",
                Part::DataTable => "DataTable",
                Part::Floor => "Floor",
                Part::SideWall | Part::BackWall => "Walls",
                Part::Series { .. } | Part::ErrorBars { .. } => "Series",
                Part::Point { .. } => "Point",
                Part::Label { .. } | Part::TrendlineLabel { .. } => "DataLabel",
                Part::Trendline { .. } => "Trendline",
            },
            PartOf::TickLabels(_) => "TickLabels",
            PartOf::Walls => "Walls",
            PartOf::Series(_) => "Series",
            PartOf::Point(..) => "Point",
            PartOf::Labels(_) => "DataLabels",
            PartOf::Label(..) | PartOf::TrendlineLabel(..) => "DataLabel",
            PartOf::LeaderLines(_) => "LeaderLines",
            PartOf::Trendline(..) => "Trendline",
            PartOf::ErrorBars(_) => "ErrorBars",
        }
    }

    pub(crate) fn object(&self, of: PartOf) -> Value {
        Object::new(Self::new(&self.chart, of)).into()
    }

    pub(crate) fn space(&self) -> Outcome<Rc<ChartSpace>> {
        self.chart.space()
    }

    /// The number of the series that it belongs to.
    pub(crate) fn index(&self) -> Outcome<u32> {
        match self.of {
            PartOf::Series(index)
            | PartOf::Point(index, _)
            | PartOf::Labels(index)
            | PartOf::Label(index, _)
            | PartOf::LeaderLines(index)
            | PartOf::Trendline(index, _)
            | PartOf::TrendlineLabel(index, _)
            | PartOf::ErrorBars(index) => Ok(index),
            _ => Err(Fault::error(438)),
        }
    }

    pub(crate) fn spot(&self, space: &ChartSpace) -> Outcome<Spot> {
        let index = self.index()?;
        let groups = space.chart.plot.groups.iter().enumerate();
        let mut found = groups.filter_map(|(group, content)| {
            let series = content.series.iter().position(|series| series.index == index)?;
            Some(Spot { group, series })
        });
        found.next().ok_or_else(|| failed("The specified object has been deleted."))
    }

    /// The part in the chart as it is now.
    pub(crate) fn part(&self, space: &ChartSpace) -> Outcome<Part> {
        let spot = || self.spot(space);
        Ok(match self.of {
            PartOf::Plain(part) => part,
            PartOf::TickLabels(axis) => Part::Axis(axis),
            PartOf::Walls => Part::BackWall,
            PartOf::Series(_) | PartOf::Labels(_) | PartOf::LeaderLines(_) => {
                let Spot { group, series } = spot()?;
                Part::Series { group, series }
            }
            PartOf::Point(_, point) => {
                let Spot { group, series } = spot()?;
                Part::Point { group, series, point }
            }
            PartOf::Label(_, point) => {
                let Spot { group, series } = spot()?;
                Part::Label { group, series, point }
            }
            PartOf::Trendline(_, index) => {
                let Spot { group, series } = spot()?;
                Part::Trendline { group, series, index }
            }
            PartOf::TrendlineLabel(_, index) => {
                let Spot { group, series } = spot()?;
                Part::TrendlineLabel { group, series, index }
            }
            PartOf::ErrorBars(_) => {
                let Spot { group, series } = spot()?;
                Part::ErrorBars { group, series, index: 0 }
            }
        })
    }

    /// Changes the chart. The work gets the part as it is there.
    pub(crate) fn edit(&self, mut work: impl FnMut(&mut ChartEditor<'_>, &ChartSpace, Part) -> bool) -> Outcome<bool> {
        let part = self.part(&*self.space()?)?;
        self.chart.edit(&mut |editor, space| work(editor, space, part))
    }

    /// The same for the number of the series among all.
    pub(crate) fn edit_series(&self, mut work: impl FnMut(&mut ChartEditor<'_>, usize) -> bool) -> Outcome<bool> {
        let space = self.space()?;
        let spot = self.spot(&space)?;
        let number = space.series_number(spot.group, spot.series);
        self.chart.edit(&mut |editor, _| work(editor, number))
    }

    pub(crate) fn set(&self, what: &str, work: impl FnMut(&mut ChartEditor<'_>, &ChartSpace, Part) -> bool) -> Outcome<()> {
        if self.edit(work)? {
            Ok(())
        } else {
            Err(unable(what, self.class_name()))
        }
    }

    /// What a title or a label says, with its formula.
    pub(crate) fn title(&self, space: &ChartSpace) -> Outcome<Option<Title>> {
        let axis = |id: u32| space.axis(id);
        Ok(match self.of {
            PartOf::Plain(Part::Title) => space.chart.title.clone(),
            PartOf::Plain(Part::AxisTitle(id)) => axis(id).and_then(|axis| axis.title.clone()),
            PartOf::Plain(Part::AxisUnit(id)) => {
                axis(id).and_then(|axis| axis.display_unit.as_ref()).and_then(|unit| unit.label.clone())
            }
            PartOf::TrendlineLabel(_, index) => {
                let spot = self.spot(space)?;
                let series = space.series_at(spot.group, spot.series);
                series.and_then(|series| series.trendlines.get(index)).and_then(|line| line.label.clone())
            }
            _ => None,
        })
    }

    fn has_title(&self) -> bool {
        matches!(
            self.of,
            PartOf::Plain(Part::Title | Part::AxisTitle(_) | Part::AxisUnit(_)) | PartOf::Label(..) | PartOf::TrendlineLabel(..)
        )
    }

    /// The text of a label that says what the data are.
    fn label_text(&self, space: &ChartSpace, point: usize) -> Outcome<String> {
        let spot = self.spot(space)?;
        let series = space.series_at(spot.group, spot.series).ok_or_else(|| Fault::error(9))?;
        let (shared, own) = match &series.labels {
            Some(labels) => {
                let own = labels.points.iter().find(|label| label.index as usize == point);
                (labels.format.clone(), own.map(|label| label.format.clone()))
            }
            None => return Ok(String::new()),
        };
        let shows = |read: fn(&ferroui_openxml_charts::model::LabelFormat) -> Option<bool>| {
            own.as_ref().and_then(read).or_else(|| read(&shared)).unwrap_or(false)
        };
        let mut data = Vec::new();
        self.chart.with_data(&mut |source| data = data_of(space, source))?;
        let at = space.series().map(|(_, series)| series.order).filter(|order| *order < series.order).count();
        let data = data.into_iter().nth(at).unwrap_or_default();
        let dates = if space.date_1904 { ferroui_spreadsheet_core::DateSystem::Date1904 } else { Default::default() };
        let code = own.as_ref().and_then(|own| own.number_format.clone()).or_else(|| shared.number_format.clone());
        let text_at = |reference: &DataReference, code: Option<Arc<str>>| {
            let mut cell = reference.cells.cells.get(point).cloned().unwrap_or_default();
            cell.format = code.or(cell.format);
            cell.text(dates).map(|text| text.to_string()).unwrap_or_default()
        };
        let mut parts = Vec::new();
        if shows(|own| own.shows_series) {
            parts.push(series.name().unwrap_or_default());
        }
        if shows(|own| own.shows_category) {
            parts.push(data.categories.as_ref().map(|of| text_at(of, None)).unwrap_or_else(|| (point + 1).to_string()));
        }
        if shows(|own| own.shows_value) {
            parts.push(text_at(&data.values, code));
        }
        if shows(|own| own.shows_percent) {
            let values = || series.values.values.iter().flatten().map(|value| value.abs());
            let (all, own) = (values().sum::<f64>(), series.values.values.get(point).copied().flatten().unwrap_or(0.0));
            parts.push(format!("{:.0}%", if all > 0.0 { own.abs() / all * 100.0 } else { 0.0 }));
        }
        let separator = own.and_then(|own| own.separator).or(shared.separator).unwrap_or_else(|| ", ".into());
        Ok(parts.join(&separator))
    }

    /// The text of a label that a macro or the user gave it.
    fn own_label(&self, space: &ChartSpace, point: usize) -> Outcome<Option<Arc<TextBody>>> {
        let spot = self.spot(space)?;
        let labels = space.series_at(spot.group, spot.series).and_then(|series| series.labels.as_ref());
        Ok(labels.and_then(|labels| labels.points.iter().find(|own| own.index as usize == point)?.text.clone()))
    }

    /// Gives a title or a label another text.
    pub(crate) fn set_text(&self, text: &str) -> Outcome<()> {
        TextRange2::all(Rc::new(self.clone())).set_text(text)
    }

    /// Changes `c:dLbls` of a series, and the labels of single points, which say all for themselves.
    pub(crate) fn change_labels(&self, change: impl Fn(&mut Element)) -> Outcome<bool> {
        let is_one = matches!(self.of, PartOf::Label(..));
        self.edit(|editor, _, part| {
            let mut is_done = is_one;
            let found = editor.change_element(part, |element| {
                if is_one {
                    return change(element);
                }
                let Some(labels) = element.child_mut(Ns::C, "dLbls") else { return };
                is_done = true;
                let own = labels.elements_mut().filter(|child| child.local == "dLbl" && child.child(Ns::C, "delete").is_none());
                own.for_each(&change);
                change(labels);
            });
            found && is_done
        })
    }

    /// Where it is, in points.
    pub(crate) fn area(&self, is_inner: bool) -> Outcome<Rect> {
        let part = self.part(&*self.space()?)?;
        area_of(&*self.chart, part, is_inner)
    }

    pub(crate) fn move_to(&self, change: impl Fn(&mut Rect), is_inner: bool) -> Outcome<()> {
        let mut area = self.area(true)?;
        if !is_inner && self.of == PartOf::Plain(Part::PlotArea) {
            // The file says the place of the inner one.
            let (inner, outer) = (area, self.area(false)?);
            let mut new = outer;
            change(&mut new);
            let less = (outer.width - inner.width, outer.height - inner.height);
            area = Rect::new(
                new.x + inner.x - outer.x,
                new.y + inner.y - outer.y,
                (new.width - less.0).max(1.0),
                (new.height - less.1).max(1.0),
            );
        } else {
            change(&mut area);
        }
        let (width, height) = self.chart.size()?;
        let (width, height) = (width.max(1.0), height.max(1.0));
        let area = Rect::new(area.x / width, area.y / height, area.width / width, area.height / height);
        self.set("Left", |editor, _, part| editor.set_layout(part, Some(area)))
    }

    /// The colors that the series have that do not say one.
    fn automatic_color(&self, space: &ChartSpace, part: Part) -> Option<ferroui_drawingml::color::DrawingColor> {
        let (group, series, point) = match part {
            Part::Series { group, series } => (group, series, None),
            Part::Point { group, series, point } => (group, series, Some(point)),
            _ => return None,
        };
        let content = space.chart.plot.groups.get(group)?;
        let index = match point.filter(|_| content.varies_colors && content.series.len() == 1) {
            Some(point) => point,
            None => content.series.get(series)?.index as usize,
        };
        Some(ChartColors::default().color(index, space.series().count()))
    }
}

/// Puts what was changed of a look into `c:spPr`.
fn write_look(element: &mut Element, known: &ShapeProperties, new: &ShapeProperties) {
    if new.fill != known.fill {
        set::set_fill(element, new.fill.as_ref());
    }
    if new.line != known.line {
        set::set_line(element, new.line.as_deref());
    }
    if new.effects != known.effects {
        set::set_effects(element, new.effects.as_deref());
    }
}

/// The child with the look, which is made where it is missing.
fn look_in(parent: &mut Element) -> &mut Element {
    if parent.child(Ns::C, "spPr").is_none() {
        parent.push(Element::new(Ns::C, "spPr"));
    }
    parent.child_mut(Ns::C, "spPr").expect("it was there or is new")
}

/// A text for parts that have the look of one only.
const SAMPLE: &str = "x";

impl DrawnObject for ChartPart {
    fn library(&self) -> &'static str {
        self.chart.library()
    }

    fn application(&self) -> Object {
        self.chart.application()
    }

    fn parent(&self) -> Object {
        Object::new(self.clone())
    }

    fn theme(&self) -> Outcome<(Rc<Theme>, ColorMap)> {
        self.chart.theme()
    }

    fn properties(&self) -> Outcome<(ShapeProperties, Option<ShapeStyle>)> {
        let space = self.space()?;
        let part = self.part(&space)?;
        let labels = || {
            let spot = self.spot(&space)?;
            Ok::<_, Fault>(space.series_at(spot.group, spot.series).and_then(|series| series.labels.clone()))
        };
        let mut own = match self.of {
            PartOf::Labels(_) => labels()?.and_then(|labels| labels.format.properties.as_deref().cloned()),
            PartOf::LeaderLines(_) => labels()?.and_then(|labels| labels.leader_lines.clone()),
            _ => space.properties_of(part),
        }
        .unwrap_or_default();
        if let (true, PartOf::Series(_) | PartOf::Point(..)) = (space.fills_marks(part), self.of) {
            own.fill = self.marker(&space)?.and_then(|marker| marker.properties.fill);
            if own.line.is_none() {
                let color = self.automatic_color(&space, part).map(Fill::Solid);
                own.line = Some(Arc::new(Line { width: Some(28_575), fill: color, ..Line::default() }));
            }
        }
        if own.fill.is_none() {
            own.fill = self.automatic_color(&space, part).map(Fill::Solid);
        }
        Ok((own, None))
    }

    fn change(&self, change: &mut dyn FnMut(&mut ShapeProperties)) -> Outcome<()> {
        let known = DrawnObject::properties(self)?.0;
        let mut new = known.clone();
        change(&mut new);
        if new == known {
            return Ok(());
        }
        match self.of {
            PartOf::Labels(_) | PartOf::Label(..) => {
                self.change_labels(|labels| write_look(look_in(labels), &known, &new))?;
                return Ok(());
            }
            PartOf::LeaderLines(_) => {
                self.change_labels(|labels| {
                    if labels.local != "dLbls" {
                        return;
                    }
                    if labels.child(Ns::C, "leaderLines").is_none() {
                        labels.push(Element::new(Ns::C, "leaderLines"));
                    }
                    if let Some(lines) = labels.child_mut(Ns::C, "leaderLines") {
                        write_look(look_in(lines), &known, &new);
                    }
                })?;
                return Ok(());
            }
            _ => {}
        }
        let is_done = self.edit(|editor, space, part| {
            let mut is_done = true;
            // What a whole series gets, its points get too.
            let mut parts = vec![part];
            if let (PartOf::Series(_), Part::Series { group, series }) = (self.of, part) {
                let own = space.series_at(group, series).map(|series| series.points.as_slice()).unwrap_or_default();
                let points = own.iter().map(|point| Part::Point { group, series, point: point.index as usize });
                parts.extend(points);
            }
            for part in parts {
                if new.fill != known.fill {
                    is_done &= match &new.fill {
                        Some(fill) => editor.set_fill(space, part, fill),
                        None => editor.clear_fill(space, part),
                    };
                }
                let rest = ShapeProperties { fill: known.fill.clone(), ..new.clone() };
                if rest != known {
                    is_done &= editor.format(part, |element| write_look(element, &known, &rest));
                }
            }
            is_done
        })?;
        if is_done {
            Ok(())
        } else {
            Err(unable("Format", self.class_name()))
        }
    }

    fn text(&self) -> Outcome<TextBody> {
        let space = self.space()?;
        if let PartOf::Label(_, point) = self.of {
            return Ok(match self.own_label(&space, point)? {
                Some(body) => TextBody::clone(&body),
                None => TextBody::new(&self.label_text(&space, point)?),
            });
        }
        if !self.has_title() {
            return Ok(TextBody::new(SAMPLE));
        }
        let title = self.title(&space)?.ok_or_else(|| failed("This object has no title."))?;
        Ok(match &title.text {
            Some(ChartText::Rich(body)) => TextBody::clone(body),
            _ => TextBody::new(&space.title_text(self.part(&space)?).unwrap_or_default()),
        })
    }

    fn change_text(&self, change: &mut dyn FnMut(&mut TextBody)) -> Outcome<()> {
        if self.has_title() {
            let mut body = DrawnObject::text(self)?;
            change(&mut body);
            if let PartOf::Label(..) = self.of {
                self.change_labels(|label| {
                    let text = Element::new(Ns::C, "tx").with_child(body.write(Ns::C, "rich"));
                    label.children.retain(|node| {
                        !matches!(node, ferroui_openxml::xml::Node::Element(child) if child.local == "tx" && child.ns == Ns::C)
                    });
                    label.push(text);
                })?;
                return Ok(());
            }
            return self.set("Text", |editor, _, part| editor.set_title_body(part, &body));
        }
        let mut body = TextBody::new(SAMPLE);
        change(&mut body);
        let Some((_, _, changed)) = body.characters_in(body.all()).into_iter().next() else { return Ok(()) };
        if *changed == CharacterProperties::default() {
            return Ok(());
        }
        let write = |element: &mut Element| {
            let mut own = CharacterProperties::read(element);
            own.apply(&changed);
            *element = own.write(&element.local);
        };
        let is_done = match self.of {
            PartOf::Labels(_) => self.edit_series(|editor, number| editor.format_labels(number, write))?,
            _ => self.edit(|editor, space, part| match part {
                Part::ChartArea => editor.change_characters(space, part, &|own, _| own.apply(&changed)),
                part => editor.format_text(part, write),
            })?,
        };
        if is_done {
            Ok(())
        } else {
            Err(unable("Font", self.class_name()))
        }
    }

    fn usual_characters(&self) -> Outcome<CharacterProperties> {
        let space = self.space()?;
        let part = match (self.of, self.part(&space)?) {
            // What all labels have that do not say it themselves.
            (PartOf::Labels(_), Part::Series { group, series }) => Part::Label { group, series, point: usize::MAX },
            (_, part) => part,
        };
        Ok(space.characters_of(part))
    }

    fn indexed_color(&self, index: i32) -> Option<u32> {
        self.chart.indexed_color(index)
    }
}

/// The look of a part: `Fill`, `Line` and the effects.
pub struct ChartFormat(pub Rc<dyn DrawnObject>);

impl HostObject for ChartFormat {
    fn class(&self) -> (&'static str, &'static str) {
        (self.0.library(), "ChartFormat")
    }
}

pub(super) fn add(library: &mut Library) {
    library.class::<ChartFormat>("ChartFormat", |class| {
        crate::drawing::common(class, |this| &this.0);
        class
            .get("Fill As FillFormat", |_, this| Ok(Object::new(FillFormat(this.0.clone())).into()))
            .get("Line As LineFormat", |_, this| Ok(Object::new(LineFormat(this.0.clone())).into()))
            .get("Shadow As ShadowFormat", |_, this| Ok(Object::new(ShadowFormat(this.0.clone())).into()))
            .get("Glow As GlowFormat", |_, this| Ok(Object::new(GlowFormat(this.0.clone())).into()))
            .get("SoftEdge As SoftEdgeFormat", |_, this| Ok(Object::new(SoftEdgeFormat(this.0.clone())).into()))
            .get("TextFrame2 As TextFrame2", |_, this| Ok(Object::new(TextFrame2(this.0.clone())).into()));
    });
}

/// The object of a call, for members that are made in a loop.
pub(crate) fn this<'c>(call: &'c ferroui_visualbasic_runtime::Call<'_>) -> Outcome<&'c ChartPart> {
    call.this.as_ref().and_then(|this| this.downcast::<ChartPart>()).ok_or_else(|| Fault::error(91))
}

/// `Application`, `Parent`, `Select`, `Name` and the look, which all parts have.
pub(super) fn add_common(class: &mut ClassBuilder<'_, ChartPart>) {
    class
        .get("Application As Object", |_, this| Ok(this.chart.application().into()))
        .get("Creator As Long", |_, _| Ok(Value::Long(i32::from_be_bytes(*b"XCEL"))))
        .get("Parent As Object", |_, this| match this.of {
            PartOf::Point(index, _) | PartOf::Labels(index) | PartOf::Trendline(index, _) | PartOf::ErrorBars(index) => {
                Ok(this.object(PartOf::Series(index)))
            }
            PartOf::Label(index, point) => Ok(this.object(PartOf::Point(index, point))),
            PartOf::LeaderLines(index) => Ok(this.object(PartOf::Series(index))),
            PartOf::TrendlineLabel(index, line) => Ok(this.object(PartOf::Trendline(index, line))),
            PartOf::TickLabels(axis)
            | PartOf::Plain(Part::AxisTitle(axis) | Part::MajorGrid(axis) | Part::MinorGrid(axis) | Part::AxisUnit(axis)) => {
                Ok(this.object(PartOf::Plain(Part::Axis(axis))))
            }
            PartOf::Plain(Part::LegendEntry(_)) => Ok(this.object(PartOf::Plain(Part::Legend))),
            _ => Ok(this.chart.object().into()),
        })
        .function("Select([Replace]) As Variant", |_, this| {
            let part = this.part(&*this.space()?)?;
            this.chart.select(part).map(|()| Value::TRUE)
        })
        .get("Format As ChartFormat", |_, this| Ok(Object::new(ChartFormat(Rc::new(this.clone()))).into()))
        .get("Border As Object", |_, this| this.chart.border(Rc::new(this.clone())))
        .get("Interior As Object", |_, this| this.chart.interior(Rc::new(this.clone())))
        .get("Shadow As Boolean", |_, this| {
            let own = DrawnObject::properties(this)?.0;
            Ok(Value::Boolean(own.effects.is_some_and(|effects| effects.outer_shadow.is_some())))
        })
        .function("ClearFormats As Variant", |_, this| {
            this.edit(|editor, _, part| {
                editor.change_element(part, |element| {
                    element.children.retain(|node| {
                    !matches!(node, ferroui_openxml::xml::Node::Element(child) if matches!(&*child.local, "spPr" | "dPt"))
                });
                })
            })?;
            Ok(Value::TRUE)
        });
}

/// `Delete`
pub(super) fn add_delete(class: &mut ClassBuilder<'_, ChartPart>) {
    class.function("Delete As Variant", |_, this| {
        let is_done = match this.of {
            PartOf::Labels(_) => this.edit_series(|editor, number| {
                editor.set_labels(Some(number), None, None);
                true
            })?,
            PartOf::TickLabels(axis) => super::axis::hide_labels(this, axis)?,
            _ => this.edit(|editor, _, part| editor.delete(part))?,
        };
        if is_done {
            Ok(Value::TRUE)
        } else {
            Err(no("Delete", this.class_name()))
        }
    });
}

/// `Left`, `Top`, `Width`, `Height` and `Position`
pub(super) fn add_place(class: &mut ClassBuilder<'_, ChartPart>, is_inner: bool) {
    type Side = (&'static str, fn(&Rect) -> f64, fn(&mut Rect, f64));
    const SIDES: [Side; 4] = [
        ("Left", |area| area.x, |area, value| area.x = value),
        ("Top", |area| area.y, |area, value| area.y = value),
        ("Width", |area| area.width, |area, value| area.width = value.max(0.0)),
        ("Height", |area| area.height, |area, value| area.height = value.max(0.0)),
    ];
    let before = if is_inner { "Inside" } else { "" };
    for (name, read, write) in SIDES {
        class.member(CallKind::Get, format!("{before}{name} As Double"), move |call| {
            Ok(Value::Double(read(&this(call)?.area(is_inner)?)))
        });
        class.member(CallKind::Let, format!("{before}{name}(Value As Double)"), move |call| {
            let value = call.number(0)?;
            this(call)?.move_to(|area| write(area, value), is_inner).map(|()| Value::Empty)
        });
    }
    if is_inner {
        return;
    }
    fn layout(this: &ChartPart) -> Outcome<Option<ManualLayout>> {
        let space = this.space()?;
        Ok(match this.of {
            PartOf::Plain(Part::PlotArea) => space.chart.plot.layout,
            PartOf::Plain(Part::Legend) => space.chart.legend.as_ref().and_then(|legend| legend.layout),
            _ => this.title(&space)?.and_then(|title| title.layout),
        })
    }
    const AUTOMATIC: i32 = -4105;
    const CUSTOM: i32 = -4114;
    if class.has("Position") {
        return;
    }
    class.get("Position As Long", |_, this| Ok(Value::Long(if layout(this)?.is_some() { CUSTOM } else { AUTOMATIC }))).set(
        "Position(Value As Long)",
        |call, this| {
            if call.long(0)? == AUTOMATIC {
                this.edit(|editor, _, part| editor.set_layout(part, None))?;
            }
            Ok(())
        },
    );
}

/// `Font`, for what has one look for its text.
pub(super) fn add_font(class: &mut ClassBuilder<'_, ChartPart>) {
    class.get("Font As Object", |_, this| this.chart.font(Rc::new(this.clone())));
}

const SIDES: [(TextAlignment, i32); 5] = [
    (TextAlignment::Left, -4131),
    (TextAlignment::Center, -4108),
    (TextAlignment::Right, -4152),
    (TextAlignment::Justify, -4130),
    (TextAlignment::Distribute, -4117),
];
const HEIGHTS: [(TextAnchor, i32); 5] = [
    (TextAnchor::Top, -4160),
    (TextAnchor::Center, -4108),
    (TextAnchor::Bottom, -4107),
    (TextAnchor::Justify, -4130),
    (TextAnchor::Distribute, -4117),
];

/// How a text is turned: `xlUpward` and the like, or degrees from -90 to 90.
pub(super) fn add_orientation(class: &mut ClassBuilder<'_, ChartPart>) {
    const DEGREE: f64 = 60_000.0;
    fn change_body(this: &ChartPart, change: impl Fn(&mut Element)) -> Outcome<()> {
        let in_body = |element: &mut Element| {
            let body = element.child_mut(Ns::C, "tx").and_then(|text| text.child_mut(Ns::C, "rich"));
            let body = body.and_then(|body| body.child_mut(Ns::A, "bodyPr"));
            body.map(&change).is_some()
        };
        if matches!(this.of, PartOf::Labels(_)) {
            this.change_labels(|labels| {
                if let Some(body) = labels.child_mut(Ns::C, "txPr").and_then(|text| text.child_mut(Ns::A, "bodyPr")) {
                    change(body);
                }
            })?;
            return Ok(());
        }
        this.set("Orientation", |editor, _, part| {
            // This makes the text that says only the look.
            editor.format_text(part, |_| {});
            editor.change_element(part, |element| {
                if !in_body(element) {
                    if let Some(body) = element.child_mut(Ns::C, "txPr").and_then(|text| text.child_mut(Ns::A, "bodyPr")) {
                        change(body);
                    }
                }
            })
        })
    }
    class
        .get("Orientation As Variant", |_, this| {
            let mut turn = None;
            this.edit(|editor, _, part| {
                editor.change_element(part, |element| {
                    let own = element.child_local("txPr").or_else(|| element.child_local("tx")?.child_local("rich"));
                    let body = own.and_then(|own| own.child_local("bodyPr"));
                    turn = body.and_then(|body| body.attr("rot")?.parse::<f64>().ok());
                });
                false
            })?;
            Ok(Value::Long(match turn {
                // What is not turned by hand says so with a number of its own.
                None | Some(-60_000_000.0) => -4105,
                Some(0.0) => -4128,
                Some(turn) => -(turn / DEGREE).round() as i32,
            }))
        })
        .set("Orientation(Value As Variant)", |call, this| {
            let turn = match call.long(0)? {
                -4105 => -1000,
                -4128 => 0,
                -4171 => -90,
                -4170 => 90,
                degrees @ -90..=90 => -degrees,
                -4166 => {
                    return change_body(this, |body| {
                        body.set_attr(Ns::NONE, "rot", "0");
                        body.set_attr(Ns::NONE, "vert", "wordArtVert");
                    })
                }
                _ => return Err(unable("Orientation", this.class_name())),
            };
            change_body(this, |body| {
                body.set_attr(Ns::NONE, "rot", (turn * DEGREE as i32).to_string());
                body.set_attr(Ns::NONE, "vert", "horz");
            })
        });
}

/// `Text`, `Caption`, `Characters`, `Font` and how the text lies.
pub(super) fn add_text(class: &mut ClassBuilder<'_, ChartPart>) {
    add_font(class);
    add_orientation(class);
    fn read(this: &ChartPart) -> Outcome {
        Ok(Value::text(DrawnObject::text(this)?.text().replace('\n', "\r")))
    }
    fn formula(this: &ChartPart) -> Outcome<Option<String>> {
        Ok(match this.title(&*this.space()?)?.and_then(|title| title.text) {
            Some(ChartText::Cell { formula, .. }) if !formula.is_empty() => Some(format!("={formula}")),
            _ => None,
        })
    }
    fn set_formula(call: &mut ferroui_visualbasic_runtime::Call<'_>, this: &ChartPart) -> Outcome<()> {
        let text = call.string(0)?;
        match text.trim().strip_prefix('=') {
            Some(formula) => {
                let formula = this.chart.formula_of(call.machine, &Value::text(formula))?.unwrap_or_else(|| formula.to_owned());
                let data = super::reference_of(&*this.chart, &formula)?;
                this.set("Formula", |editor, _, part| editor.set_title_reference(part, &data))
            }
            None => this.set_text(&text),
        }
    }
    class
        .get("Text As String", |_, this| read(this))
        .set("Text(Value As String)", |call, this| this.set_text(&call.string(0)?))
        .get("Caption As String", |_, this| read(this))
        .set("Caption(Value As String)", |call, this| this.set_text(&call.string(0)?))
        .get("Characters([Start], [Length]) As Object", |call, this| this.chart.characters(call, Rc::new(this.clone())));
    for name in ["Formula", "FormulaLocal"] {
        class.member(CallKind::Get, format!("{name} As String"), |call| {
            let this = this(call)?;
            Ok(match formula(this)? {
                Some(formula) => Value::text(formula),
                None => read(this)?,
            })
        });
        class.member(CallKind::Let, format!("{name}(Value As String)"), |call| {
            let this = this(call)?.clone();
            set_formula(call, &this).map(|()| Value::Empty)
        });
    }
    class
        .get("HorizontalAlignment As Variant", |_, this| {
            let side = DrawnObject::text(this)?.paragraphs.first().and_then(|own| own.properties.alignment);
            Ok(super::kinds::number(&SIDES, &side.unwrap_or(TextAlignment::Center)))
        })
        .set("HorizontalAlignment(Value As Variant)", |call, this| {
            let side = super::kinds::of_number(&SIDES, call.long(0)?)?;
            TextRange2::all(Rc::new(this.clone())).change_paragraphs(|own| own.alignment = Some(side))
        })
        .get("VerticalAlignment As Variant", |_, this| {
            Ok(super::kinds::number(&HEIGHTS, &DrawnObject::text(this)?.properties.anchor.unwrap_or(TextAnchor::Center)))
        })
        .set("VerticalAlignment(Value As Variant)", |call, this| {
            let anchor = super::kinds::of_number(&HEIGHTS, call.long(0)?)?;
            DrawnObject::change_text(this, &mut |body| Arc::make_mut(&mut body.properties).anchor = Some(anchor))
        })
        .get("IncludeInLayout As Boolean", |_, this| {
            Ok(Value::Boolean(!this.title(&*this.space()?)?.is_some_and(|title| title.is_overlay)))
        })
        .set("IncludeInLayout(Value As Boolean)", |call, this| {
            let is_over = !call.flag(0)?;
            this.set("IncludeInLayout", |editor, _, part| editor.set_overlay(part, is_over))
        })
        .get("ReadingOrder As Long", |_, _| Ok(Value::Long(-5002)))
        .set("ReadingOrder(Value As Long)", |_, _| Ok(()));
}
