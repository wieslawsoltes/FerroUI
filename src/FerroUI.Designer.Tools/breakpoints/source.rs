//! Resolve declaration ownership and the exact XAML namespace of each editable member.
use super::{
    fields,
    names::{attributes, Family},
    BreakpointKind, BreakpointRule,
};
use ferroui_designer_core::{Document, Node, NodeId, NodeKind};

pub(super) struct Declaration<'a> {
    pub(super) node: &'a Node,
    pub(super) kind: BreakpointKind,
    owner: &'a Node,
    group: Option<&'a Node>,
    state: Option<&'a Node>,
    behavior: Option<&'a Node>,
}

impl<'a> Declaration<'a> {
    pub(super) fn find(document: &'a Document, id: NodeId) -> Option<Self> {
        let node = document.ast().node(id)?;
        match node.local_name() {
            "AdaptiveTrigger" if Family::Controls.element(node, "AdaptiveTrigger") => {
                let slot = parent(document, node)?;
                let state = parent(document, slot)?;
                if !Family::Controls.slot(slot, "VisualState.StateTriggers")
                    || !Family::Controls.element(state, "VisualState")
                {
                    return None;
                }
                let group = skip_slot(
                    document,
                    parent(document, state)?,
                    Family::Controls,
                    "VisualStateGroup.States",
                )?;
                let collection = parent(document, group)?;
                if !Family::Controls.element(group, "VisualStateGroup")
                    || !Family::Controls.slot(collection, "VisualStateManager.VisualStateGroups")
                {
                    return None;
                }
                let owner = parent(document, collection)?;
                (owner.kind == NodeKind::Element).then_some(Self {
                    node,
                    owner,
                    kind: BreakpointKind::AdaptiveTrigger,
                    group: Some(group),
                    state: Some(state),
                    behavior: None,
                })
            }
            "AdaptiveClassSetter" | "AspectRatioClassSetter"
                if Family::Responsive.element(node, node.local_name()) =>
            {
                let (kind, behavior_tag, list_tag, setter_slot) =
                    if node.local_name() == "AdaptiveClassSetter" {
                        (
                            BreakpointKind::AdaptiveClass,
                            "AdaptiveBehavior",
                            "AdaptiveClassSetters",
                            "AdaptiveBehavior.Setters",
                        )
                    } else {
                        (
                            BreakpointKind::AspectRatioClass,
                            "AspectRatioBehavior",
                            "AspectRatioClassSetters",
                            "AspectRatioBehavior.Setters",
                        )
                    };
                let container = skip_element(
                    document,
                    parent(document, node)?,
                    Family::Responsive,
                    list_tag,
                )?;
                let behavior = skip_slot(document, container, Family::Responsive, setter_slot)?;
                if !Family::Responsive.element(behavior, behavior_tag) {
                    return None;
                }
                let owner = behavior_owner(document, behavior)?;
                Some(Self {
                    node,
                    owner,
                    kind,
                    group: None,
                    state: None,
                    behavior: Some(behavior),
                })
            }
            _ => None,
        }
    }

    pub(super) fn identity(
        &self,
    ) -> (
        BreakpointKind,
        NodeId,
        Option<NodeId>,
        Option<NodeId>,
        Option<NodeId>,
    ) {
        (
            self.kind,
            self.owner.id,
            id(self.group),
            id(self.state),
            id(self.behavior),
        )
    }

    pub(super) fn report(&self, document: &Document) -> BreakpointRule {
        let fields = fields::describe(document, self);
        let group_name = named(self.group);
        let state_name = named(self.state);
        let label = match self.kind {
            BreakpointKind::AdaptiveTrigger => state_name
                .clone()
                .unwrap_or_else(|| "Adaptive state".into()),
            BreakpointKind::AdaptiveClass | BreakpointKind::AspectRatioClass => fields
                .iter()
                .find(|field| field.key == "ClassName")
                .and_then(|field| field.value.clone())
                .unwrap_or_else(|| {
                    if self.kind == BreakpointKind::AdaptiveClass {
                        "Adaptive class".into()
                    } else {
                        "Aspect ratio class".into()
                    }
                }),
        };
        let reference = |node: &'a Node, name| reference(document, node, name);
        BreakpointRule {
            node: self.node.id,
            owner: self.owner.id,
            kind: self.kind,
            label,
            span: self.node.name_span,
            ordinal: parent(document, self.node).map_or(0, |parent| {
                parent
                    .children
                    .iter()
                    .take_while(|&&id| id != self.node.id)
                    .filter(|&&id| {
                        document
                            .ast()
                            .node(id)
                            .is_some_and(|node| node.kind == NodeKind::Element)
                    })
                    .count()
            }),
            group: id(self.group),
            state: id(self.state),
            behavior: id(self.behavior),
            group_name,
            state_name,
            source_control: self
                .behavior
                .and_then(|behavior| reference(behavior, "SourceControl")),
            target_control: self.behavior.and_then(|behavior| {
                reference(self.node, "TargetControl")
                    .or_else(|| reference(behavior, "TargetControl"))
            }),
            fields,
        }
    }

    pub(super) fn family(&self) -> Family {
        match self.kind {
            BreakpointKind::AdaptiveTrigger => Family::Controls,
            BreakpointKind::AdaptiveClass | BreakpointKind::AspectRatioClass => Family::Responsive,
        }
    }
}

fn reference(document: &Document, node: &Node, name: &str) -> Option<String> {
    let family = Family::Responsive;
    let slot = format!("{}.{name}", node.local_name());
    if let Some(property) = node
        .children
        .iter()
        .filter_map(|&id| document.ast().node(id))
        .find(|child| family.slot(child, &slot))
    {
        return document
            .source()
            .get(property.span.range())
            .map(str::to_owned);
    }
    match attributes(document, node, family, name).as_slice() {
        [attribute] => Some(attribute.value.clone()),
        _ => None,
    }
}

fn behavior_owner<'a>(document: &'a Document, behavior: &'a Node) -> Option<&'a Node> {
    let container = skip_element(
        document,
        parent(document, behavior)?,
        Family::Interactivity,
        "BehaviorCollection",
    )?;
    if Family::Interactivity.slot(container, "Interaction.Behaviors") {
        return parent(document, container).filter(|owner| owner.kind == NodeKind::Element);
    }
    let template = skip_slot(
        document,
        container,
        Family::Interactivity,
        "BehaviorCollectionTemplate.Content",
    )?;
    if !Family::Interactivity.element(template, "BehaviorCollectionTemplate") {
        return None;
    }
    let Some(container) = parent(document, template) else {
        return Some(template);
    };
    let setter = skip_slot(document, container, Family::Styling, "Setter.Value")?;
    if !Family::Styling.element(setter, "Setter") {
        return Some(template);
    }
    let token = setter.attribute("Property")?.trim();
    let token = token
        .strip_prefix('(')
        .and_then(|token| token.strip_suffix(')'))
        .unwrap_or(token);
    let (prefix, property) = token.split_once(':').unwrap_or(("", token));
    let namespaces = document.ast().namespaces(setter.id);
    if property != "Interaction.Behaviors"
        || !Family::Interactivity.namespace(namespaces.get(prefix).map(String::as_str))
        || (!prefix.is_empty() && !namespaces.contains_key(prefix))
    {
        return None;
    }
    let style = parent(document, setter)?;
    let style = if Family::Styling.slot(style, "Style.Setters")
        || Family::Styling.slot(style, "ControlTheme.Setters")
    {
        parent(document, style)?
    } else {
        style
    };
    (Family::Styling.element(style, "Style") || Family::Styling.element(style, "ControlTheme"))
        .then_some(style)
}

fn parent<'a>(document: &'a Document, node: &Node) -> Option<&'a Node> {
    document.ast().node(node.parent?)
}

fn skip_element<'a>(
    document: &'a Document,
    node: &'a Node,
    family: Family,
    name: &str,
) -> Option<&'a Node> {
    if family.element(node, name) {
        parent(document, node)
    } else {
        Some(node)
    }
}

fn skip_slot<'a>(
    document: &'a Document,
    node: &'a Node,
    family: Family,
    name: &str,
) -> Option<&'a Node> {
    if family.slot(node, name) {
        parent(document, node)
    } else {
        Some(node)
    }
}

fn id(node: Option<&Node>) -> Option<NodeId> {
    node.map(|node| node.id)
}

pub(super) fn is_responsive_behavior(document: &Document, id: NodeId) -> bool {
    document.ast().node(id).is_some_and(|node| {
        Family::Responsive.element(node, "AdaptiveBehavior")
            || Family::Responsive.element(node, "AspectRatioBehavior")
    })
}

fn named(node: Option<&Node>) -> Option<String> {
    node.and_then(Node::xaml_name)
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
}
