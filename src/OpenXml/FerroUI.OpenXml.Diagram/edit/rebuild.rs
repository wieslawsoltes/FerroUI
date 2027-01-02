//! Makes the presentation points and their connections, as Office saves them.

use crate::layout::{label_places, Graph, PresentationNode, Tree};
use crate::model::{
    Connection, ConnectionKind, LayoutItem, LayoutNode, Point, PointKind, Variables,
};
use crate::Diagram;
use ferroui_drawingml::xml::Named;
use ferroui_openxml::{Element, Ns, SmallStr};
use std::collections::{HashMap, HashSet};

/// The attributes of the properties of a presentation point that the layout gives.
const MADE: [&str; 6] = [
    "presAssocID",
    "presName",
    "presStyleLbl",
    "presStyleIdx",
    "presStyleCnt",
    "phldr",
];

/// The order of the variables in `dgm:presLayoutVars`.
const VARIABLES: [&str; 9] = [
    "orgChart",
    "chMax",
    "chPref",
    "bulletEnabled",
    "dir",
    "hierBranch",
    "animOne",
    "animLvl",
    "resizeHandles",
];

impl LayoutNode {
    /// The variables that the node has itself.
    pub(crate) fn variables(&self) -> Option<&Variables> {
        self.items.iter().find_map(|item| match item {
            LayoutItem::Variables(variables) => Some(variables),
            _ => None,
        })
    }
}

/// Writes the variables of a presentation point.
fn write_variables(variables: &Variables) -> Element {
    let mut list = Element::new(Ns::DGM, "presLayoutVars");
    let mut add = |name: &str, value: Option<String>| {
        if let Some(value) = value {
            list.push(Element::new(Ns::DGM, name).with_attr("val", value));
        }
    };
    let flag = |value: Option<bool>| value.map(|value| u8::from(value).to_string());
    let number = |value: Option<i32>| value.map(|value| value.to_string());
    add("orgChart", flag(variables.is_organization_chart));
    add("chMax", number(variables.child_maximum));
    add("chPref", number(variables.child_preference));
    add("bulletEnabled", flag(variables.bullets_enabled));
    let direction = |is_reversed| if is_reversed { "rev" } else { "norm" }.to_owned();
    add("dir", variables.is_reversed.map(direction));
    add(
        "hierBranch",
        variables.branch.map(|branch| branch.name().to_owned()),
    );
    list
}

impl Diagram {
    /// Brings everything in the data up to date after a change of the nodes or of the layout.
    pub(super) fn finish(&mut self) {
        for connection in 0..self.data.connections.len() {
            if self.data.connections[connection].kind == ConnectionKind::ParentOf {
                self.data.add_transitions(connection);
            }
        }
        self.make_presentation();
        self.name_definitions();
    }

    /// Writes into the data which definitions the diagram uses.
    pub(super) fn name_definitions(&mut self) {
        let category = |description: &crate::model::Description| {
            description
                .categories
                .first()
                .map(|category| category.name.clone())
        };
        let (layout, style) = (&self.layout.description, &self.style.description);
        let colors = &self.colors.description;
        let values = [
            ("loTypeId", Some(layout.id.clone())),
            ("loCatId", category(layout)),
            ("qsTypeId", Some(style.id.clone())),
            ("qsCatId", category(style)),
            ("csTypeId", Some(colors.id.clone())),
            ("csCatId", category(colors)),
        ];
        let Some(document) = self.data.document_mut() else {
            return;
        };
        for (name, value) in values {
            document.set_property(name, value.as_deref());
        }
    }

    fn make_presentation(&mut self) {
        let graph = Graph::new(&self.data);
        let tree = Tree::new(&self.data, &graph, &self.layout);
        let labels = label_places(&graph, &tree);
        let mut taken: HashSet<SmallStr> = self
            .data
            .points
            .iter()
            .map(|point| point.id.clone())
            .collect();
        taken.extend(
            self.data
                .connections
                .iter()
                .map(|connection| connection.id.clone()),
        );
        let mut number = taken.len() as u64;
        let mut new_id = || loop {
            let id = super::id_of(number);
            number += 1;
            if taken.insert(id.clone()) {
                return id;
            }
        };
        let mut points: Vec<Point> = Vec::with_capacity(tree.nodes.len());
        for (index, node) in tree.nodes.iter().enumerate() {
            let old = node.saved.map(|saved| &self.data.points[saved]);
            let id = old.map_or_else(&mut new_id, |old| old.id.clone());
            let mut point = Point::new(id, PointKind::Presentation);
            if let Some(old) = old {
                point.shape = old.shape.clone();
                point.extensions = old.extensions.clone();
                point.properties = old.properties.clone();
                for name in MADE {
                    point.set_property(name, None);
                }
            }
            let shown = graph.nodes[node.context].point;
            let shown = shown.map(|point| &*self.data.points[point].id);
            point.set_property("presAssocID", shown);
            point.set_property("presName", Some(&node.definition.name));
            // Office writes the label of each shape, also when the layout says none.
            let has_shape = node.shape.is_some_and(|shape| shape.kind.is_some());
            let label = has_shape.then(|| &*labels.labels[index]);
            let place = labels.places[index];
            let has_label = label.is_some();
            point.set_property("presStyleLbl", label);
            let numbers = has_label.then(|| (place.index.to_string(), place.count.to_string()));
            point.set_property("presStyleIdx", numbers.as_ref().map(|numbers| &*numbers.0));
            let count = numbers.as_ref().map_or("0", |numbers| &*numbers.1);
            point.set_property("presStyleCnt", Some(count));
            let properties = point
                .properties
                .get_or_insert_with(|| Element::new(Ns::DGM, "prSet"));
            if properties.child(Ns::DGM, "presLayoutVars").is_none() {
                if let Some(variables) = node.definition.variables() {
                    let variables = write_variables(variables);
                    properties
                        .children
                        .insert(0, ferroui_openxml::xml::Node::Element(variables));
                }
            }
            points.push(point);
        }
        let layout: SmallStr = self.layout.id().into();
        let mut connections = Vec::new();
        let mut connect =
            |kind, source: &SmallStr, destination: &SmallStr, orders: (usize, usize)| {
                let mut connection = Connection::new(new_id(), kind, source, destination);
                connection.source_order = orders.0 as u32;
                connection.destination_order = orders.1 as u32;
                connection.layout = Some(layout.clone());
                connections.push(connection);
            };
        // The number of shapes that show each point.
        let mut counts: HashMap<usize, usize> = HashMap::new();
        for (index, node) in tree.nodes.iter().enumerate() {
            // Only shapes show something, and the whole always stands for the document.
            let has_shape = node.shape.is_some_and(|shape| shape.kind.is_some());
            let shown = if has_shape { &node.shown[..] } else { &[] };
            let whole = (index == 0 && shown.is_empty()).then_some(node.context);
            let shown = shown
                .iter()
                .copied()
                .chain(whole)
                .filter_map(|shown| graph.nodes[shown].point);
            for (order, point) in shown.enumerate() {
                let count = counts.entry(point).or_default();
                let source = &self.data.points[point].id;
                let orders = (*count, order);
                connect(
                    ConnectionKind::PresentationOf,
                    source,
                    &points[index].id,
                    orders,
                );
                *count += 1;
            }
        }
        for (index, node) in tree.nodes.iter().enumerate() {
            for (order, &child) in node.children.iter().enumerate() {
                let (source, destination) = (&points[index].id, &points[child].id);
                let kind = ConnectionKind::PresentationParentOf;
                connect(kind, source, destination, (order, 0));
            }
        }
        self.data
            .points
            .retain(|point| point.kind != PointKind::Presentation);
        self.data.points.append(&mut points);
        self.data
            .connections
            .retain(|connection| connection.kind == ConnectionKind::ParentOf);
        self.data.connections.append(&mut connections);
    }

    /// The presentation points for a node of the data whose layout nodes are of some kind.
    pub(super) fn presentation_of(
        &self,
        id: &str,
        is_wanted: impl Fn(&PresentationNode<'_>) -> bool,
    ) -> Vec<usize> {
        let graph = Graph::new(&self.data);
        let tree = Tree::new(&self.data, &graph, &self.layout);
        let nodes = tree.nodes.iter().filter(|node| {
            let point = graph.nodes[node.context].point;
            point.is_some_and(|point| *self.data.points[point].id == *id) && is_wanted(node)
        });
        nodes.filter_map(|node| node.saved).collect()
    }

    /// The presentation point of the whole diagram.
    pub(super) fn root_point(&self) -> Option<usize> {
        let graph = Graph::new(&self.data);
        Tree::new(&self.data, &graph, &self.layout)
            .nodes
            .first()?
            .saved
    }

    pub(super) fn root_variables(&self) -> Option<Variables> {
        let graph = Graph::new(&self.data);
        let tree = Tree::new(&self.data, &graph, &self.layout);
        tree.nodes.first().map(|root| root.variables)
    }

    /// Sets a variable in the properties of a presentation point.
    pub(super) fn set_variable(&mut self, point: usize, name: &str, value: &str) {
        let point = &mut self.data.points[point];
        let properties = point
            .properties
            .get_or_insert_with(|| Element::new(Ns::DGM, "prSet"));
        if properties.child(Ns::DGM, "presLayoutVars").is_none() {
            let list = Element::new(Ns::DGM, "presLayoutVars");
            properties
                .children
                .insert(0, ferroui_openxml::xml::Node::Element(list));
        }
        let Some(list) = properties.child_mut(Ns::DGM, "presLayoutVars") else {
            return;
        };
        if let Some(variable) = list.child_mut(Ns::DGM, name) {
            variable.set_attr(Ns::NONE, "val", value);
            return;
        }
        let order = |name: &str| VARIABLES.iter().position(|known| *known == name);
        let at = list
            .elements()
            .take_while(|child| order(&child.local) < order(name))
            .count();
        let variable = Element::new(Ns::DGM, name).with_attr("val", value);
        list.children
            .insert(at, ferroui_openxml::xml::Node::Element(variable));
    }
}
