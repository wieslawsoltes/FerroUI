//! Shapes, pictures, controls and charts.

use super::probe::{changes, value_in_goal, As, Group, Member};
use super::text::{constant, flag, number, office_constant, quoted};
use super::{Part, Scene, Statement};
use ferroui_spreadsheet_core::drawing::{Drawing, DrawingContent, DrawingPayload};
use ferroui_spreadsheet_core::{SheetId, SheetKind, Worksheet};
use ferroui_spreadsheet_xlsx::shapes::object_of;
use ferroui_visualbasic_runtime::Value;
use std::any::Any;
use std::sync::Arc;

/// Whether two worksheets have the same drawings in the same order.
pub(super) fn are_same(old: &Worksheet, new: &Worksheet) -> bool {
    Arc::ptr_eq(&old.drawings, &new.drawings)
        || (old.drawings.len() == new.drawings.len()
            && old.drawings.iter().zip(&*new.drawings).all(|(old, new)| is_same(old, new)))
}

fn is_same(old: &Drawing, new: &Drawing) -> bool {
    let of = |own: &Drawing| {
        let flags = (own.flip_horizontal, own.flip_vertical, own.is_hidden, own.is_locked, own.is_printed);
        (own.id, own.name.clone(), own.description.clone(), own.anchor, own.rotation, flags)
    };
    of(old) == of(new)
        && match (&old.content, &new.content) {
            (DrawingContent::Control(old), DrawingContent::Control(new)) => old == new,
            (DrawingContent::Slicer(old), DrawingContent::Slicer(new)) => old == new,
            (DrawingContent::Picture(old), DrawingContent::Picture(new)) => old == new,
            (DrawingContent::Other(_), DrawingContent::Other(_)) => is_same_object(old, new),
            _ => false,
        }
}

fn is_same_object(old: &Drawing, new: &Drawing) -> bool {
    match (object_of(old), object_of(new)) {
        (Some(old), Some(new)) => {
            old.element == new.element
                && match (old.chart(), new.chart()) {
                    (Some(old), Some(new)) => match (old.markup(), new.markup()) {
                        (Some(old), Some(new)) => Arc::ptr_eq(old, new) || old == new,
                        _ => true,
                    },
                    (None, None) => true,
                    _ => false,
                }
        }
        // What another program made of it is known by its place in memory.
        (None, None) => match (&old.content, &new.content) {
            (DrawingContent::Other(old), DrawingContent::Other(new)) => std::ptr::eq(payload(old), payload(new)),
            _ => false,
        },
        _ => false,
    }
}

fn payload(own: &Arc<dyn DrawingPayload>) -> *const u8 {
    let own: &dyn Any = own.as_any();
    std::ptr::from_ref(own).cast()
}

/// How a statement names a drawing: by its name, or by its place where others have the same one.
fn key(sheet: &Worksheet, drawing: &Drawing) -> String {
    let same = sheet.drawings.iter().filter(|own| own.name.eq_ignore_ascii_case(&drawing.name)).count();
    if same == 1 && !drawing.name.is_empty() {
        return quoted(&drawing.name);
    }
    let place = sheet.drawings.iter().position(|own| own.id == drawing.id).unwrap_or_default();
    (place + 1).to_string()
}

/// The worksheets whose drawings are not the same.
fn changed<'a>(scene: &Scene<'a>) -> Vec<(&'a Worksheet, &'a Worksheet)> {
    super::sheets::changed(scene).filter(|(old, new)| !are_same(old, new)).collect()
}

// ---- the list ----

/// Drawings that were added or deleted, and their order.
pub(super) fn list(scene: &Scene<'_>) -> Vec<Statement> {
    let mut statements = Vec::new();
    for (old, new) in changed(scene).into_iter().filter(|(_, new)| new.kind != SheetKind::Chart) {
        let sheet = scene.places.sheet(new.id);
        let has = |sheet: &Worksheet, id: u32| sheet.drawings.iter().any(|own| own.id == id);
        let gone: Vec<&Drawing> = old.drawings.iter().filter(|own| !has(new, own.id)).collect();
        let added: Vec<&Drawing> = new.drawings.iter().filter(|own| !has(old, own.id)).collect();
        let list = |drawings: &[&Drawing]| {
            let keys: Vec<String> = drawings.iter().map(|own| key(old, own)).collect();
            format!("{sheet}.Shapes.Range(Array({}))", keys.join(", "))
        };
        let kind = |own: &Drawing| {
            let place = format!("{}.Shapes({})", scene.named_sheet(new.id), key(new, own));
            value_in_goal(scene, &place, "Type").to_i32().unwrap_or_default()
        };
        const GROUP: i32 = 6;
        if let ([group], [_, _, ..]) = (&*added, &*gone) {
            if kind(group) == GROUP {
                statements.push(vec![format!("{}.Group.Select", list(&gone))]);
                continue;
            }
        }
        if let ([group], [_, _, ..]) = (&*gone, &*added) {
            if object_of(group).is_some_and(|own| own.element.local == "grpSp") {
                statements.push(vec![format!("{}.Ungroup.Select", list(&[group]))]);
                continue;
            }
        }
        match &*gone {
            [] => {}
            [one] => statements.push(vec![format!("{sheet}.Shapes({}).Delete", key(old, one))]),
            several => statements.push(vec![format!("{}.Delete", list(several))]),
        }
        for own in &added {
            statements.extend(add(scene, &sheet, new, own, kind(own)));
        }
        if gone.is_empty() && added.is_empty() {
            statements.extend(order(&sheet, old, new));
        }
    }
    statements
}

/// The statements that make a drawing. Its properties follow when it is there.
fn add(scene: &Scene<'_>, sheet: &str, new: &Worksheet, own: &Drawing, kind: i32) -> Vec<Statement> {
    let place = format!("{}.Shapes({})", scene.named_sheet(new.id), key(new, own));
    let value = |member: &str| value_in_goal(scene, &place, member);
    let long = |member: &str| value(member).to_i32().unwrap_or_default();
    let size = |member: &str| value(member).to_f64().unwrap_or_default();
    let (left, top, width, height) = (size("Left"), size("Top"), size("Width"), size("Height"));
    let text = |value: f64| number((value * 1e4).round() / 1e4);
    let area = [left, top, width, height].map(text).join(", ");
    let shapes = format!("{sheet}.Shapes");
    let select = if new.id == scene.goal.active_sheet { ".Select" } else { "" };
    let made = match &own.content {
        DrawingContent::Control(_) => {
            let kind = constant("XlFormControl", long("FormControlType"));
            format!("{shapes}.AddFormControl({kind}, {area}){select}")
        }
        DrawingContent::Slicer(slicer) => return add_slicer(scene, sheet, slicer, [left, top, width, height]),
        DrawingContent::Picture(_) => return missing("A picture", &format!("{shapes}.AddPicture"), &area),
        DrawingContent::Other(_) => match kind {
            CHART => return add_chart(scene, &shapes, &place, &area, select),
            17 => {
                let direction = long("TextFrame2.Orientation").max(1);
                format!("{shapes}.AddTextbox({}, {area}){select}", office_constant("MsoTextOrientation", direction))
            }
            _ if long("Connector") != 0 || kind == 9 => {
                let (mut from, mut to) = ((left, top), (left + width, top + height));
                if own.flip_horizontal {
                    std::mem::swap(&mut from.0, &mut to.0);
                }
                if own.flip_vertical {
                    std::mem::swap(&mut from.1, &mut to.1);
                }
                let ends = [from.0, from.1, to.0, to.1].map(text).join(", ");
                let form = long("ConnectorFormat.Type").max(1);
                format!("{shapes}.AddConnector({}, {ends}){select}", office_constant("MsoConnectorType", form))
            }
            1 => {
                let form = office_constant("MsoAutoShapeType", long("AutoShapeType").max(1));
                format!("{shapes}.AddShape({form}, {area}){select}")
            }
            13 => return missing("A picture", &format!("{shapes}.AddPicture"), &area),
            _ => return missing("An object", &format!("{shapes}.Add…"), &area),
        },
    };
    vec![vec![made]]
}

/// A line that says what was not recorded.
fn missing(what: &str, member: &str, area: &str) -> Vec<Statement> {
    vec![vec![format!("' {what} was inserted here, which a recorded macro does not have ({member}) at {area}")]]
}

const CHART: i32 = 3;

fn add_chart(scene: &Scene<'_>, shapes: &str, place: &str, area: &str, select: &str) -> Vec<Statement> {
    let chart = format!("{place}.Chart");
    let kind = value_in_goal(scene, &chart, "ChartType").to_i32().unwrap_or(51);
    let made = format!("{shapes}.AddChart2(-1, {}, {area}){select}", constant("XlChartType", kind));
    if select.is_empty() {
        return vec![vec![made]];
    }
    let mut lines = vec![made];
    if let Some(source) = scene.chart_source(&chart) {
        lines.push(format!("ActiveChart.SetSourceData Source:=Range({})", quoted(&source)));
    }
    vec![lines]
}

fn add_slicer(
    scene: &Scene<'_>,
    sheet: &str,
    slicer: &ferroui_spreadsheet_core::slicer::Slicer,
    area: [f64; 4],
) -> Vec<Statement> {
    use ferroui_spreadsheet_core::slicer::SlicerSource;
    let Some(cache) = scene.goal.slicer_caches.iter().find(|cache| cache.name == slicer.cache) else { return Vec::new() };
    let mut source = None;
    for own in scene.goal.sheets() {
        let place = scene.places.sheet(own.id);
        match &cache.source {
            SlicerSource::Table { table, .. } => {
                let found = own.tables.iter().find(|own| own.id == *table);
                source = source.or(found.map(|table| format!("{place}.ListObjects({})", quoted(&table.name))));
            }
            SlicerSource::Pivot { .. } => {
                let found = own.pivots.iter().find(|own| own.slicers.iter().any(|one| one.slicer == cache.name));
                source = source.or(found.map(|table| format!("{place}.PivotTables({})", quoted(&table.name))));
            }
        }
    }
    let Some(source) = source else { return Vec::new() };
    let [left, top, width, height] = area.map(|value| number((value * 1e4).round() / 1e4));
    let (field, caption) = (quoted(&cache.source_name), quoted(&slicer.caption));
    vec![vec![format!(
        "ActiveWorkbook.SlicerCaches.Add2({source}, {field}).Slicers.Add {sheet}, , {field}, {caption}, {top}, {left}, \
         {width}, {height}"
    )]]
}

/// Brings drawings to the front or sends them to the back.
fn order(sheet: &str, old: &Worksheet, new: &Worksheet) -> Vec<Statement> {
    let ids = |sheet: &Worksheet| sheet.drawings.iter().map(|own| own.id).collect::<Vec<_>>();
    let (mut from, to) = (ids(old), ids(new));
    let mut statements = Vec::new();
    let without = |list: &[u32], id: u32| list.iter().copied().filter(|own| *own != id).collect::<Vec<_>>();
    while from != to {
        let single = to.iter().copied().find(|id| without(&from, *id) == without(&to, *id));
        // One drawing that moved, or else all of them in their order.
        let Some(id) = single.or_else(|| to.iter().copied().find(|id| to.first() == Some(id))) else { break };
        let (was, is) = (from.iter().position(|own| *own == id), to.iter().position(|own| *own == id));
        let (Some(was), Some(is)) = (was, is) else { break };
        let last = to.len() - 1;
        let commands = match (single.is_some(), is) {
            (true, 0) => vec!["msoSendToBack"],
            (true, is) if is == last => vec!["msoBringToFront"],
            (true, is) if is > was => vec!["msoBringForward"; is - was],
            (true, is) => vec!["msoSendBackward"; was - is],
            (false, _) => Vec::new(),
        };
        let name = |id: u32| old.drawings.iter().find(|own| own.id == id).map(|own| key(old, own)).unwrap_or_default();
        if commands.is_empty() {
            statements.extend(to.iter().map(|id| vec![format!("{sheet}.Shapes({}).ZOrder msoBringToFront", name(*id))]));
            break;
        }
        statements.push(commands.iter().map(|command| format!("{sheet}.Shapes({}).ZOrder {command}", name(id))).collect());
        from.clone_from(&to);
    }
    statements
}

// ---- properties ----

const FONT: &[Member] = &[
    ("Name", As::Text),
    ("Size", As::Number),
    ("Bold", As::State),
    ("Italic", As::State),
    ("UnderlineStyle", As::Office("MsoTextUnderlineType")),
    ("Strike", As::Office("MsoTextStrike")),
    ("Fill.ForeColor", As::Color),
];

const FILL: &[Member] = &[("Visible", As::State), ("ForeColor", As::Color), ("Transparency", As::Number)];

const LINE: &[Member] = &[
    ("Visible", As::State),
    ("ForeColor", As::Color),
    ("Weight", As::Number),
    ("DashStyle", As::Office("MsoLineDashStyle")),
    ("Style", As::Office("MsoLineStyle")),
    ("Transparency", As::Number),
    ("BeginArrowheadStyle", As::Office("MsoArrowheadStyle")),
    ("EndArrowheadStyle", As::Office("MsoArrowheadStyle")),
];

/// What is recorded of a shape, in the order of the statements.
const SHAPE: [Group; 13] = [
    (
        "",
        &[
            ("AutoShapeType", As::Office("MsoAutoShapeType")),
            ("AlternativeText", As::Text),
            ("Visible", As::State),
            ("LockAspectRatio", As::State),
            ("OnAction", As::Text),
        ],
    ),
    ("Adjustments", &[("Item(1)", As::Number), ("Item(2)", As::Number), ("Item(3)", As::Number), ("Item(4)", As::Number)]),
    ("TextFrame2.TextRange.Characters", &[("Text", As::Text)]),
    (
        "TextFrame2",
        &[
            ("VerticalAnchor", As::Office("MsoVerticalAnchor")),
            ("Orientation", As::Office("MsoTextOrientation")),
            ("WordWrap", As::State),
            ("AutoSize", As::Office("MsoAutoSize")),
            ("MarginLeft", As::Number),
            ("MarginRight", As::Number),
            ("MarginTop", As::Number),
            ("MarginBottom", As::Number),
        ],
    ),
    ("TextFrame2.TextRange.Font", FONT),
    ("TextFrame2.TextRange.ParagraphFormat", &[("Alignment", As::Office("MsoParagraphAlignment"))]),
    ("Fill", FILL),
    ("Line", LINE),
    (
        "Shadow",
        &[
            ("Visible", As::State),
            ("ForeColor", As::Color),
            ("Transparency", As::Number),
            ("Blur", As::Number),
            ("OffsetX", As::Number),
            ("OffsetY", As::Number),
        ],
    ),
    ("Glow", &[("Radius", As::Number), ("Color", As::Color), ("Transparency", As::Number)]),
    ("SoftEdge", &[("Radius", As::Number)]),
    (
        "PictureFormat",
        &[
            ("Brightness", As::Number),
            ("Contrast", As::Number),
            ("CropLeft", As::Number),
            ("CropRight", As::Number),
            ("CropTop", As::Number),
            ("CropBottom", As::Number),
        ],
    ),
    (
        "ControlFormat",
        &[
            ("LinkedCell", As::Text),
            ("ListFillRange", As::Text),
            ("Min", As::Number),
            ("Max", As::Number),
            ("SmallChange", As::Number),
            ("LargeChange", As::Number),
            ("DropDownLines", As::Number),
            ("MultiSelect", As::Number),
            ("Value", As::Number),
            ("PrintObject", As::Flag),
        ],
    ),
];

/// A drawing of both states while it is compared.
struct Pair<'a> {
    sheet: &'a Worksheet,
    old: &'a Drawing,
    new: &'a Drawing,
    /// How both states name the drawing, or its chart.
    places: (String, String),
    /// The object of the statements, and the statement before that makes it the active one.
    object: String,
    first: Option<String>,
}

impl<'a> Pair<'a> {
    /// A drawing as far as the statements have come, unless it is as it has to be.
    fn of(scene: &Scene<'a>, sheet: SheetId, id: u32) -> Option<Self> {
        let (was, is) = (scene.state.sheet(sheet)?, scene.goal.sheet(sheet)?);
        let of = |sheet: &'a Worksheet| sheet.drawings.iter().find(|own| own.id == id);
        let (old, new) = (of(was)?, of(is)?);
        if is_same(old, new) {
            return None;
        }
        let place = scene.named_sheet(sheet);
        // The state has the names of before.
        let places = (format!("{place}.Shapes({})", key(was, old)), format!("{place}.Shapes({})", key(is, new)));
        let object = format!("{}.Shapes({})", scene.places.sheet(sheet), key(was, old));
        Some(Self { sheet: is, old, new, places, object, first: None })
    }

    /// The same for the chart in a drawing.
    fn of_chart(scene: &Scene<'a>, sheet: SheetId, id: u32) -> Option<Self> {
        let mut own = Self::of(scene, sheet, id)?;
        let is_active = sheet == scene.goal.active_sheet;
        let name = scene.places.sheet(sheet);
        if own.sheet.kind == SheetKind::Chart {
            let place = scene.named_sheet(sheet);
            own.places = (place.clone(), place);
            own.object = if is_active { "ActiveChart".to_owned() } else { name };
            return Some(own);
        }
        let key = key(scene.state.sheet(sheet)?, own.old);
        own.places = (format!("{}.Chart", own.places.0), format!("{}.Chart", own.places.1));
        let object = format!("{name}.ChartObjects({key})");
        if is_active {
            own.object = "ActiveChart".to_owned();
            own.first = Some(format!("{object}.Activate"));
        } else {
            own.object = format!("{object}.Chart");
        }
        Some(own)
    }

    /// Compares an object in the drawing.
    fn compare(&self, scene: &Scene<'_>, path: &str, group: Group) -> Vec<Statement> {
        let of = |place: &str| if path.is_empty() { place.to_owned() } else { format!("{place}.{path}") };
        let places = (of(&self.places.0), of(&self.places.1));
        self.written(changes(scene, (&places.0, &places.1), &of(&self.object), &[group]))
    }

    fn written(&self, mut statements: Vec<Statement>) -> Vec<Statement> {
        if let (Some(first), false) = (&self.first, statements.is_empty()) {
            statements.insert(0, vec![first.clone()]);
        }
        statements
    }
}

/// What differs between drawings that both states have.
pub(super) fn parts(scene: &Scene<'_>) -> Vec<Part> {
    let mut parts: Vec<Part> = Vec::new();
    for (_, new) in changed(scene) {
        let sheet = new.id;
        for drawing in new.drawings.iter() {
            let id = drawing.id;
            let Some(pair) = Pair::of(scene, sheet, id) else { continue };
            if new.kind != SheetKind::Chart {
                parts.push(Box::new(move |scene| Pair::of(scene, sheet, id).map(|pair| renamed(&pair)).unwrap_or_default()));
                parts.push(Box::new(move |scene| Pair::of(scene, sheet, id).map(|pair| place(scene, &pair)).unwrap_or_default()));
                parts.extend(SHAPE.map(|group| {
                    let part: Part = Box::new(move |scene| {
                        Pair::of(scene, sheet, id).map(|pair| pair.compare(scene, "", group)).unwrap_or_default()
                    });
                    part
                }));
            }
            if object_of(pair.new).is_some_and(|own| own.chart().is_some()) {
                parts.extend(chart_parts(scene, sheet, id));
            }
        }
    }
    parts
}

fn renamed(pair: &Pair<'_>) -> Vec<Statement> {
    if pair.old.name == pair.new.name {
        return Vec::new();
    }
    vec![vec![format!("{}.Name = {}", pair.object, quoted(&pair.new.name))]]
}

/// Where a drawing is, its size and how it is turned.
fn place(scene: &Scene<'_>, pair: &Pair<'_>) -> Vec<Statement> {
    let Pair { old, new, places, object, .. } = pair;
    let mut statements = Vec::new();
    let text = |value: f64| number((value * 1e4).round() / 1e4);
    let read = |goal: bool, member: &str| {
        let value = if goal { value_in_goal(scene, &places.1, member) } else { scene.value(&places.0, member) };
        value.to_f64().unwrap_or_default()
    };
    if old.anchor != new.anchor {
        let placement = read(true, "Placement");
        if read(false, "Placement") != placement {
            statements.push(vec![format!("{object}.Placement = {}", constant("XlPlacement", placement as i32))]);
        }
        for (size, step) in [("Width", None), ("Height", None), ("Left", Some("IncrementLeft")), ("Top", Some("IncrementTop"))] {
            let (was, is) = (read(false, size), read(true, size));
            if (was - is).abs() < 1e-3 {
                continue;
            }
            statements.push(vec![match step {
                Some(step) => format!("{object}.{step} {}", text(is - was)),
                None => format!("{object}.{size} = {}", text(is)),
            }]);
        }
    }
    if old.rotation != new.rotation {
        let turn = f64::from(new.rotation - old.rotation) / 60_000.0;
        // The shorter way around.
        let turn = (turn + 180.0).rem_euclid(360.0) - 180.0;
        statements.push(vec![format!("{object}.IncrementRotation {}", text(turn))]);
    }
    for (has_turned, command) in [
        (old.flip_horizontal != new.flip_horizontal, "msoFlipHorizontal"),
        (old.flip_vertical != new.flip_vertical, "msoFlipVertical"),
    ] {
        if has_turned {
            statements.push(vec![format!("{object}.Flip {command}")]);
        }
    }
    if old.is_locked != new.is_locked {
        statements.push(vec![format!("{object}.Locked = {}", flag(new.is_locked))]);
    }
    statements
}

// ---- charts ----

/// What decides about the other properties is compared before them.
const CHART_KIND: [Group; 2] = [
    ("", &[("ChartType", As::Excel("XlChartType"))]),
    ("", &[("HasTitle", As::Flag), ("HasLegend", As::Flag), ("HasDataTable", As::Flag)]),
];

const CHART_PROPERTIES: [Group; 4] = [
    ("", &[("PlotVisibleOnly", As::Flag), ("DisplayBlanksAs", As::Excel("XlDisplayBlanksAs"))]),
    ("ChartTitle", &[("Text", As::Text), ("IncludeInLayout", As::Flag)]),
    ("Legend", &[("Position", As::Excel("XlLegendPosition")), ("IncludeInLayout", As::Flag)]),
    (
        "ChartGroups(1)",
        &[
            ("GapWidth", As::Number),
            ("Overlap", As::Number),
            ("VaryByCategories", As::Flag),
            ("DoughnutHoleSize", As::Number),
            ("FirstSliceAngle", As::Number),
            ("BubbleScale", As::Number),
        ],
    ),
];

const AXIS: [&[Member]; 2] = [
    &[
        ("HasTitle", As::Flag),
        ("HasMajorGridlines", As::Flag),
        ("HasMinorGridlines", As::Flag),
        ("ScaleType", As::Excel("XlScaleType")),
        ("ReversePlotOrder", As::Flag),
    ],
    &[
        ("AxisTitle.Text", As::Text),
        ("DisplayUnit", As::Excel("XlDisplayUnit")),
        ("MajorTickMark", As::Excel("XlTickMark")),
        ("MinorTickMark", As::Excel("XlTickMark")),
        ("TickLabelPosition", As::Excel("XlTickLabelPosition")),
        ("TickLabels.NumberFormat", As::Text),
        ("Crosses", As::Excel("XlAxisCrosses")),
    ],
];

const OLD_FONT: &[Member] =
    &[("Name", As::Text), ("Size", As::Number), ("Bold", As::Flag), ("Italic", As::Flag), ("Color", As::Number)];

const SERIES: [&[Member]; 2] = [
    &[("ChartType", As::Excel("XlChartType")), ("AxisGroup", As::Excel("XlAxisGroup")), ("HasDataLabels", As::Flag)],
    &[
        ("Smooth", As::Flag),
        ("MarkerStyle", As::Excel("XlMarkerStyle")),
        ("MarkerSize", As::Number),
        ("Explosion", As::Number),
        ("InvertIfNegative", As::Flag),
        ("HasErrorBars", As::Flag),
    ],
];

const LABELS: &[Member] = &[
    ("ShowValue", As::Flag),
    ("ShowSeriesName", As::Flag),
    ("ShowCategoryName", As::Flag),
    ("ShowPercentage", As::Flag),
    ("ShowLegendKey", As::Flag),
    ("NumberFormat", As::Text),
    ("Position", As::Excel("XlDataLabelPosition")),
];

/// Charts with more series have only the first ones recorded.
const MOST_SERIES: usize = 32;

/// Statements for what differs between two states of a chart.
type Compare = Box<dyn Fn(&Scene<'_>, &Pair<'_>) -> Vec<Statement>>;

/// The parts of a chart that are compared one after the other.
fn chart_parts(scene: &Scene<'_>, sheet: SheetId, id: u32) -> Vec<Part> {
    let mut parts: Vec<Part> = Vec::new();
    let mut add = |own: Compare| {
        parts.push(Box::new(move |scene| Pair::of_chart(scene, sheet, id).map(|pair| own(scene, &pair)).unwrap_or_default()));
    };
    for group in CHART_KIND {
        add(Box::new(move |scene, pair| pair.compare(scene, "", group)));
    }
    add(Box::new(|scene, pair| pair.written(list_of_series(scene, pair))));
    let count = Pair::of_chart(scene, sheet, id).map_or(0, |pair| {
        value_in_goal(scene, &pair.places.1, "FullSeriesCollection.Count").to_i32().unwrap_or_default().max(0) as usize
    });
    for at in 1..=count.min(MOST_SERIES) {
        let path = format!("FullSeriesCollection({at})");
        let own = path.clone();
        add(Box::new(move |scene, pair| pair.written(cells_of_series(scene, pair, &own))));
        let members = SERIES.iter().map(|members| ("", *members));
        for group in members.chain([("Format.Fill", FILL), ("Format.Line", LINE), ("DataLabels", LABELS)]) {
            let path = path.clone();
            add(Box::new(move |scene, pair| pair.compare(scene, &path, group)));
        }
    }
    for group in CHART_PROPERTIES {
        add(Box::new(move |scene, pair| pair.compare(scene, "", group)));
    }
    for (kind, group) in
        [("xlCategory", "xlPrimary"), ("xlValue", "xlPrimary"), ("xlCategory", "xlSecondary"), ("xlValue", "xlSecondary")]
    {
        add(Box::new(move |scene, pair| {
            let member = format!("HasAxis({kind}, {group})");
            let has = |value: Value| value.to_bool().unwrap_or(false);
            let is = has(value_in_goal(scene, &pair.places.1, &member));
            if has(scene.value(&pair.places.0, &member)) == is {
                return Vec::new();
            }
            pair.written(vec![vec![format!("{}.{member} = {}", pair.object, flag(is))]])
        }));
        let axis = if group == "xlPrimary" { format!("Axes({kind})") } else { format!("Axes({kind}, {group})") };
        let own = axis.clone();
        add(Box::new(move |scene, pair| pair.written(scale(scene, pair, &own))));
        let members = AXIS.iter().map(|members| ("", *members));
        for group in members.chain([("Format.Line", LINE), ("TickLabels.Font", OLD_FONT)]) {
            let axis = axis.clone();
            add(Box::new(move |scene, pair| pair.compare(scene, &axis, group)));
        }
    }
    for part in ["ChartArea", "PlotArea", "ChartTitle", "Legend"] {
        let text: &[Group] = match part {
            "ChartTitle" | "Legend" => &[("Format.TextFrame2.TextRange.Font", FONT)],
            _ => &[],
        };
        for group in [("Format.Fill", FILL), ("Format.Line", LINE)].into_iter().chain(text.iter().copied()) {
            add(Box::new(move |scene, pair| pair.compare(scene, part, group)));
        }
    }
    parts
}

/// The numbers of an axis that are given, and those that are automatic again.
fn scale(scene: &Scene<'_>, pair: &Pair<'_>, axis: &str) -> Vec<Statement> {
    const NUMBERS: [&str; 4] = ["MinimumScale", "MaximumScale", "MajorUnit", "MinorUnit"];
    let members: Vec<String> = NUMBERS.iter().flat_map(|name| [format!(".{name}IsAuto"), format!(".{name}")]).collect();
    let was = scene.shadow.read(scene.state, &format!("{}.{axis}", pair.places.0), &members);
    let is = scene.shadow.read(scene.goal, &format!("{}.{axis}", pair.places.1), &members);
    let mut statements = Vec::new();
    for (name, (was, is)) in NUMBERS.iter().zip(was.chunks(2).zip(is.chunks(2))) {
        let is_auto = |own: &[Value]| own[0].to_bool().unwrap_or(true);
        let value = |own: &[Value]| own[1].to_f64().ok();
        let line = match (is_auto(was), is_auto(is), value(is)) {
            (false, true, _) => format!("{name}IsAuto = True"),
            (is_new, false, Some(new)) if is_new || value(was) != Some(new) => format!("{name} = {}", number(new)),
            _ => continue,
        };
        statements.push(vec![format!("{}.{axis}.{line}", pair.object)]);
    }
    statements
}

/// Series that were added or deleted.
fn list_of_series(scene: &Scene<'_>, pair: &Pair<'_>) -> Vec<Statement> {
    let count = |value: Value| value.to_i32().unwrap_or_default().max(0) as usize;
    let was = count(scene.value(&pair.places.0, "FullSeriesCollection.Count"));
    let is = count(value_in_goal(scene, &pair.places.1, "FullSeriesCollection.Count"));
    let object = &pair.object;
    if was != is {
        // All of the cells at once, where the chart has them so.
        if let Some(source) = scene.chart_source(&pair.places.1) {
            return vec![vec![format!("{object}.SetSourceData Source:=Range({})", quoted(&source))]];
        }
    }
    let gone = (is..was).rev().map(|at| format!("{object}.FullSeriesCollection({}).Delete", at + 1));
    gone.chain((was..is).map(|_| format!("{object}.SeriesCollection.NewSeries"))).map(|line| vec![line]).collect()
}

/// The name and the cells of a series.
fn cells_of_series(scene: &Scene<'_>, pair: &Pair<'_>, path: &str) -> Vec<Statement> {
    let text = |value: Value| value.to_str().unwrap_or_default();
    let before = text(scene.value(&format!("{}.{path}", pair.places.0), "Formula"));
    let after = text(value_in_goal(scene, &format!("{}.{path}", pair.places.1), "Formula"));
    if before == after {
        return Vec::new();
    }
    let (before, after) = (arguments_of(&before), arguments_of(&after));
    let mut statements = Vec::new();
    for (place, name) in [(0, "Name"), (1, "XValues"), (2, "Values"), (4, "BubbleSizes")] {
        let Some(own) = after.get(place).filter(|own| before.get(place) != Some(*own) && !own.is_empty()) else { continue };
        // A name can be a text of its own.
        let value = match own.strip_prefix('"').and_then(|own| own.strip_suffix('"')) {
            Some(text) => quoted(&text.replace("\"\"", "\"")),
            None => quoted(&format!("={own}")),
        };
        statements.push(vec![format!("{}.{path}.{name} = {value}", pair.object)]);
    }
    statements
}

/// The arguments of `=SERIES(…)`.
pub(super) fn arguments_of(formula: &str) -> Vec<String> {
    let inner = formula.trim_start_matches('=').split_once('(').map_or("", |(_, rest)| rest);
    let inner = inner.strip_suffix(')').unwrap_or(inner);
    let mut parts = vec![String::new()];
    let (mut depth, mut quote) = (0, None);
    for sign in inner.chars() {
        match (sign, quote) {
            ('"' | '\'', None) => quote = Some(sign),
            (sign, Some(open)) if sign == open => quote = None,
            ('(' | '{', None) => depth += 1,
            (')' | '}', None) => depth -= 1,
            (',', None) if depth == 0 => {
                parts.push(String::new());
                continue;
            }
            _ => {}
        }
        if let Some(part) = parts.last_mut() {
            part.push(sign);
        }
    }
    parts
}
