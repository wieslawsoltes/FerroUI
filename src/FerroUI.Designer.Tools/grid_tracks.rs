//! Structural Grid edits preserve the authored definition representation and child cells.
//! A host can preview these commands without mutating either the document or live controls.
use crate::{Axis, GridLength, Result, ToolError, error, require};
use ferroui_designer_core::{Attribute, Document, Edit, Node, NodeId, NodeKind};
use std::collections::BTreeMap;

#[path = "grid_track_reorder.rs"]
mod reorder;

/// Indices refer to the current axis. Insertion is before `index`, including `len()` to append.
#[derive(Clone, Debug, PartialEq)]
pub enum GridTrackChange {
    Set {
        index: usize,
        length: GridLength,
    },
    Insert {
        index: usize,
        length: GridLength,
    },
    Remove {
        index: usize,
    },
    /// Move `count` consecutive tracks so their final first index is `destination`.
    Reorder {
        start: usize,
        count: usize,
        destination: usize,
    },
}

/// A literal length assignment at an index in the current Grid axis.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GridTrackLengthEdit {
    pub axis: Axis,
    pub index: usize,
    pub length: GridLength,
}

pub const MAX_GRID_TRACK_LENGTH_EDITS: usize = 128;
pub const MAX_GRID_TRACK_MOVE_LENGTH: usize = 128;

/// Effective placement along one axis, supplied by a native host after resolving styles.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GridTrackPlacement {
    pub index: usize,
    pub span: usize,
}

struct AxisInfo {
    collection: &'static str,
    definition: &'static str,
    length: &'static str,
    position: &'static str,
    span: &'static str,
}

impl AxisInfo {
    fn new(axis: Axis) -> Self {
        match axis {
            Axis::Horizontal => Self {
                collection: "ColumnDefinitions",
                definition: "ColumnDefinition",
                length: "Width",
                position: "Grid.Column",
                span: "Grid.ColumnSpan",
            },
            Axis::Vertical => Self {
                collection: "RowDefinitions",
                definition: "RowDefinition",
                length: "Height",
                position: "Grid.Row",
                span: "Grid.RowSpan",
            },
        }
    }
}

struct Definitions<'a> {
    owner: &'a Node,
    collection: Option<&'a Node>,
    nodes: Vec<&'a Node>,
    values: Vec<String>,
    attribute: Option<&'a Attribute>,
}

fn framework_namespace(namespace: Option<&str>) -> bool {
    matches!(
        namespace,
        None | Some(
            "https://github.com/ferroui"
                | "using:FerroUI.Controls"
                | "clr-namespace:FerroUI.Controls;assembly=FerroUI.Controls"
        )
    )
}

fn attribute<'a>(
    document: &Document,
    node: &'a Node,
    name: &str,
) -> Result<Option<&'a ferroui_designer_core::Attribute>> {
    let mut attributes = node.attributes.iter().filter(|attribute| {
        attribute.name.rsplit(':').next() == Some(name)
            && if name.contains('.') && !attribute.name.contains(':') {
                framework_namespace(
                    document
                        .ast()
                        .namespaces(node.id)
                        .get("")
                        .map(String::as_str),
                )
            } else {
                framework_namespace(attribute.namespace_uri.as_deref())
            }
    });
    let result = attributes.next();
    require(
        attributes.next().is_none(),
        format!("{name} is declared more than once"),
    )?;
    Ok(result)
}

fn property_elements<'a>(document: &'a Document, node: &Node, name: &str) -> Vec<&'a Node> {
    node.children
        .iter()
        .filter_map(|id| document.ast().node(*id))
        .filter(|child| {
            child.kind == NodeKind::PropertyElement
                && framework_namespace(child.namespace_uri.as_deref())
                && (child.local_name() == name || child.local_name().ends_with(&format!(".{name}")))
        })
        .collect()
}

fn definitions<'a>(
    document: &'a Document,
    panel: NodeId,
    axis: &AxisInfo,
) -> Result<Definitions<'a>> {
    require(document.is_valid(), "Grid editing requires valid XAML")?;
    let owner = document
        .ast()
        .node(panel)
        .ok_or_else(|| error("The Grid no longer exists"))?;
    require(
        owner.local_name() == "Grid" && framework_namespace(owner.namespace_uri.as_deref()),
        "This editor accepts framework Grid definitions; register an adapter for a custom panel",
    )?;
    let authored = attribute(document, owner, axis.collection)?;
    let collections = property_elements(document, owner, axis.collection);
    require(
        collections.len() <= 1 && (authored.is_none() || collections.is_empty()),
        "Grid definitions have more than one source; resolve the XAML before editing",
    )?;
    let collection = collections.first().copied();
    let mut nodes = Vec::new();
    let mut values = if let Some(authored) = authored {
        require(
            !authored.value.trim_start().starts_with('{'),
            "Grid definitions are bound; edit their source",
        )?;
        authored
            .value
            .split(',')
            .map(str::trim)
            .map(str::to_owned)
            .collect::<Vec<_>>()
    } else if let Some(collection) = collection {
        for child in document.ast().element_children(collection.id) {
            let child = document
                .ast()
                .node(child)
                .ok_or_else(|| error("Missing Grid definition"))?;
            require(
                child.local_name() == axis.definition
                    && framework_namespace(child.namespace_uri.as_deref()),
                "The Grid contains a custom definition; edit it in XAML",
            )?;
            nodes.push(child);
        }
        nodes
            .iter()
            .map(|node| {
                if !property_elements(document, node, axis.length).is_empty() {
                    Ok("(object value)".to_owned())
                } else {
                    Ok(attribute(document, node, axis.length)?
                        .map_or("*", |value| value.value.as_str())
                        .to_owned())
                }
            })
            .collect::<Result<Vec<_>>>()?
    } else {
        Vec::new()
    };
    // Empty definitions have one implicit star track in the native layout engine.
    if values.is_empty() || values.iter().all(|value| value.is_empty()) {
        values = vec!["*".into()];
    }
    Ok(Definitions {
        owner,
        collection,
        nodes,
        values,
        attribute: authored,
    })
}

/// Returns lexical lengths, including bindings on individual definitions. Inspectors can
/// display such values without replacing an expression or discarding definition metadata.
pub fn grid_track_values(document: &Document, panel: NodeId, axis: Axis) -> Result<Vec<String>> {
    Ok(definitions(document, panel, &AxisInfo::new(axis))?.values)
}

/// Plan distinct assignments on either axis against one stable definition snapshot.
/// Length changes keep child placements and untouched definition values in place.
pub fn plan_grid_track_lengths(
    document: &Document,
    panel: NodeId,
    tracks: &[GridTrackLengthEdit],
) -> Result<Vec<Edit>> {
    require(
        (1..=MAX_GRID_TRACK_LENGTH_EDITS).contains(&tracks.len()),
        format!("Select between one and {MAX_GRID_TRACK_LENGTH_EDITS} Grid tracks"),
    )?;
    let mut edits = Vec::new();
    for axis in [Axis::Vertical, Axis::Horizontal] {
        let mut lengths = BTreeMap::new();
        for track in tracks.iter().filter(|track| track.axis == axis) {
            track.length.validate()?;
            require(
                lengths.insert(track.index, track.length).is_none(),
                "A Grid track can appear only once in a length edit",
            )?;
        }
        if !lengths.is_empty() {
            edits.extend(plan_axis_lengths(document, panel, axis, lengths)?);
        }
    }
    let mut candidate = document.snapshot_without_history();
    candidate
        .apply("Validate Grid track lengths", edits.clone())
        .map_err(error)?;
    Ok(edits)
}

fn plan_axis_lengths(
    document: &Document,
    panel: NodeId,
    axis: Axis,
    lengths: BTreeMap<usize, GridLength>,
) -> Result<Vec<Edit>> {
    let info = AxisInfo::new(axis);
    let definitions = definitions(document, panel, &info)?;
    let mut changed = BTreeMap::new();
    for (index, length) in lengths {
        let value = definitions
            .values
            .get(index)
            .ok_or_else(|| error("Grid track index is out of range"))?;
        let current = GridLength::parse(value)
            .map_err(|_| error("This track is bound or object-valued; edit its source"))?;
        if current != length {
            changed.insert(index, length.to_xaml());
        }
    }
    if changed.is_empty() {
        return Ok(Vec::new());
    }
    if let Some(collection) = definitions.collection {
        return changed
            .into_iter()
            .map(|(index, value)| {
                if let Some(node) = definitions.nodes.get(index) {
                    let name = attribute(document, node, info.length)?
                        .map_or_else(|| info.length.to_owned(), |value| value.name.clone());
                    Ok(Edit::SetAttribute {
                        node: node.id,
                        name,
                        value,
                    })
                } else {
                    Ok(Edit::InsertChild {
                        parent: collection.id,
                        index,
                        source: definition_source(&definitions, &info, &value),
                    })
                }
            })
            .collect();
    }

    let original = definitions
        .attribute
        .map_or("*", |value| value.value.as_str());
    let compact = if original.split(',').count() == definitions.values.len() {
        original.split(',').collect::<Vec<_>>()
    } else {
        definitions.values.iter().map(String::as_str).collect()
    };
    let mut result = Vec::with_capacity(compact.len());
    for (index, part) in compact.into_iter().enumerate() {
        if let Some(length) = changed.get(&index) {
            result.push(with_track_token(part, length));
        } else {
            GridLength::parse(part)?;
            result.push(part.to_owned());
        }
    }
    Ok(vec![Edit::SetAttribute {
        node: panel,
        name: definitions
            .attribute
            .map_or(info.collection, |value| value.name.as_str())
            .to_owned(),
        value: result.join(","),
    }])
}

fn with_track_token(slot: &str, value: &str) -> String {
    let leading = slot.len() - slot.trim_start().len();
    let trailing = slot.trim_end().len().max(leading);
    format!("{}{value}{}", &slot[..leading], &slot[trailing..])
}

/// Plans one atomic definition/cell edit. Inserts expand a child spanning the new track;
/// removals shrink spans and move children in a removed track to its surviving neighbour.
/// Bound cell positions are rejected because their future effective index is not knowable.
pub fn plan_grid_track_change(
    document: &Document,
    panel: NodeId,
    axis: Axis,
    change: GridTrackChange,
) -> Result<Vec<Edit>> {
    plan_change(document, panel, axis, change, None)
}

/// Native variant: every authored child must have a measured placement. Hosts must reject
/// active bindings before supplying these values, as a new local value would detach them.
pub fn plan_grid_track_change_with_placements(
    document: &Document,
    panel: NodeId,
    axis: Axis,
    change: GridTrackChange,
    placements: &BTreeMap<NodeId, GridTrackPlacement>,
) -> Result<Vec<Edit>> {
    plan_change(document, panel, axis, change, Some(placements))
}

fn plan_change(
    document: &Document,
    panel: NodeId,
    axis: Axis,
    change: GridTrackChange,
    placements: Option<&BTreeMap<NodeId, GridTrackPlacement>>,
) -> Result<Vec<Edit>> {
    let (index, added) = match change {
        GridTrackChange::Set { index, length } => {
            return plan_grid_track_lengths(
                document,
                panel,
                &[GridTrackLengthEdit {
                    axis,
                    index,
                    length,
                }],
            );
        }
        GridTrackChange::Insert { index, length } => (index, Some(length)),
        GridTrackChange::Remove { index } => (index, None),
        GridTrackChange::Reorder {
            start,
            count,
            destination,
        } => {
            return reorder::plan(
                document,
                panel,
                axis,
                start..start.saturating_add(count),
                destination,
                placements,
            );
        }
    };
    let info = AxisInfo::new(axis);
    let definitions = definitions(document, panel, &info)?;
    let count = definitions.values.len();
    let mut values = definitions.values.clone();
    if let Some(length) = added {
        require(index <= count, "Grid insertion index is out of range")?;
        require(
            count < 4096,
            "The layout editor supports at most 4096 tracks per axis",
        )?;
        length.validate()?;
        values.insert(index, length.to_xaml());
    } else {
        require(index < count, "Grid track index is out of range")?;
        require(count > 1, "Keep at least one track in each Grid axis")?;
        values.remove(index);
    }
    let mut edits = Vec::new();
    if let Some(collection) = definitions.collection {
        if definitions.nodes.is_empty() {
            // Materialize the implicit track alongside the inserted one in the existing
            // property element, retaining its comments and namespace context.
            for (index, value) in values.iter().enumerate() {
                edits.push(Edit::InsertChild {
                    parent: collection.id,
                    index,
                    source: definition_source(&definitions, &info, value),
                });
            }
        } else if let Some(length) = added {
            edits.push(Edit::InsertChild {
                parent: collection.id,
                index,
                source: definition_source(&definitions, &info, &length.to_xaml()),
            });
        } else {
            edits.push(Edit::RemoveNode {
                node: definitions.nodes[index].id,
            });
        }
    } else {
        // Compact attribute syntax cannot contain binding/object values for individual tracks.
        for value in &values {
            GridLength::parse(value)?;
        }
        edits.push(Edit::SetAttribute {
            node: panel,
            name: definitions
                .attribute
                .map_or(info.collection, |value| value.name.as_str())
                .to_owned(),
            value: values.join(","),
        });
    }
    for child in content_children(document, definitions.owner)? {
        let authored_position = integer_property(document, child, info.position, 0)?;
        let authored_span = integer_property(document, child, info.span, 1)?;
        let (position, span) = if let Some(placements) = placements {
            let resolved = placements
                .get(&child.id)
                .ok_or_else(|| error("A Grid child has no resolved placement"))?;
            (resolved.index, resolved.span)
        } else {
            (authored_position, authored_span)
        };
        require(span > 0, "Grid spans must be positive")?;
        // Native Grid clamps out-of-range positions/spans; preserve those effective cells.
        let start = position.min(count - 1);
        let end = start.saturating_add(span).min(count);
        let (new_start, new_span) = if added.is_some() {
            (
                start + usize::from(start >= index),
                end - start + usize::from(start < index && end > index),
            )
        } else {
            let new_start = (start - usize::from(start > index)).min(count - 2);
            (
                new_start,
                (end - start - usize::from(start <= index && index < end)).max(1),
            )
        };
        for (property, old, new) in [
            (info.position, position, new_start),
            (info.span, span, new_span),
        ] {
            if old != new {
                let name = attached_name(document, child, property, &mut edits)?;
                edits.push(Edit::SetAttribute {
                    node: child.id,
                    name,
                    value: new.to_string(),
                });
            }
        }
    }
    let mut candidate = document.clone();
    candidate
        .apply("Validate Grid track change", edits.clone())
        .map_err(error)?;
    Ok(edits)
}

fn attached_name(
    document: &Document,
    node: &Node,
    property: &str,
    edits: &mut Vec<Edit>,
) -> Result<String> {
    if let Some(value) = attribute(document, node, property)? {
        return Ok(value.name.clone());
    }
    let namespaces = document.ast().namespaces(node.id);
    if framework_namespace(namespaces.get("").map(String::as_str)) {
        return Ok(property.to_owned());
    }
    if let Some((prefix, _)) = namespaces
        .iter()
        .find(|(prefix, uri)| !prefix.is_empty() && framework_namespace(Some(uri.as_str())))
    {
        return Ok(format!("{prefix}:{property}"));
    }
    let mut prefix = "ui".to_owned();
    let mut suffix = 1;
    while namespaces.contains_key(&prefix) {
        prefix = format!("ui{suffix}");
        suffix += 1;
    }
    let name = format!("xmlns:{prefix}");
    if !edits.iter().any(|edit| matches!(edit, Edit::SetAttribute { node: id, name: existing, .. } if *id == node.id && existing == &name)) {
        edits.push(Edit::SetAttribute { node: node.id, name, value: "https://github.com/ferroui".into() });
    }
    Ok(format!("{prefix}:{property}"))
}

fn definition_source(definitions: &Definitions<'_>, info: &AxisInfo, value: &str) -> String {
    let prefix = definitions
        .collection
        .unwrap_or(definitions.owner)
        .name
        .rsplit_once(':')
        .map(|(prefix, _)| prefix);
    let name = prefix.map_or_else(
        || info.definition.to_owned(),
        |prefix| format!("{prefix}:{}", info.definition),
    );
    format!("<{name} {}=\"{value}\" />", info.length)
}

fn content_children<'a>(document: &'a Document, grid: &Node) -> Result<Vec<&'a Node>> {
    let collections = property_elements(document, grid, "Children");
    require(
        collections.len() <= 1,
        "The Grid has more than one Children collection",
    )?;
    let mut children = Vec::new();
    for id in document.ast().element_children(grid.id) {
        if let Some(node) = document.ast().node(id) {
            if node.kind == NodeKind::Element {
                children.push(node);
            } else if collections
                .first()
                .is_some_and(|collection| collection.id == id)
            {
                children.extend(
                    document
                        .ast()
                        .element_children(id)
                        .into_iter()
                        .filter_map(|id| document.ast().node(id))
                        .filter(|node| node.kind == NodeKind::Element),
                );
            }
        }
    }
    Ok(children)
}

fn integer_property(document: &Document, node: &Node, name: &str, default: usize) -> Result<usize> {
    require(
        property_elements(document, node, name).is_empty(),
        format!("{name} has an object value; edit its source before changing tracks"),
    )?;
    match attribute(document, node, name)? {
        None => Ok(default),
        Some(value) => value.value.trim().parse().map_err(|_| {
            ToolError(format!(
                "{name} is bound or invalid; edit its source before changing tracks"
            ))
        }),
    }
}

#[cfg(test)]
#[path = "grid_tracks_tests.rs"]
mod tests;
