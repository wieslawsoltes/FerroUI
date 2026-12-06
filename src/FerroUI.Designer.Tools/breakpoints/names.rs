//! Resolve native breakpoint and property names without confusing foreign XML namespaces.
use ferroui_designer_core::{Attribute, Document, Node, NodeKind};

pub(super) fn attributes<'a>(
    document: &Document,
    node: &'a Node,
    family: Family,
    key: &str,
) -> Vec<&'a Attribute> {
    let namespaces = document.ast().namespaces(node.id);
    node.attributes
        .iter()
        .filter(|attribute| {
            if attribute.is_namespace() {
                return false;
            }
            if attribute.name == key {
                return true;
            }
            let (prefix, local) = attribute
                .name
                .split_once(':')
                .unwrap_or(("", &attribute.name));
            local.split_once('.') == Some((node.local_name(), key))
                && (prefix.is_empty() || namespaces.contains_key(prefix))
                && family.namespace(namespaces.get(prefix).map(String::as_str))
        })
        .collect()
}

#[derive(Clone, Copy)]
pub(super) enum Family {
    Controls,
    Interactivity,
    Responsive,
    Styling,
}

impl Family {
    pub(super) fn element(self, node: &Node, name: &str) -> bool {
        node.kind == NodeKind::Element
            && node.local_name() == name
            && self.namespace(node.namespace_uri.as_deref())
    }

    pub(super) fn slot(self, node: &Node, name: &str) -> bool {
        node.kind == NodeKind::PropertyElement
            && node.local_name() == name
            && self.namespace(node.namespace_uri.as_deref())
    }

    pub(super) fn namespace(self, uri: Option<&str>) -> bool {
        let (namespace, assembly) = match self {
            Self::Controls => ("FerroUI.Controls", "FerroUI.Controls"),
            Self::Interactivity => ("FerroUI.Xaml.Interactivity", "FerroUI.Xaml.Interactivity"),
            Self::Responsive => (
                "FerroUI.Xaml.Interactions.Responsive",
                "FerroUI.Xaml.Interactions.Responsive",
            ),
            Self::Styling => ("FerroUI.Styling", "FerroUI.Base"),
        };
        uri.is_none_or(|uri| {
            uri == "https://github.com/ferroui"
                || uri.strip_prefix("using:") == Some(namespace)
                || uri.strip_prefix("clr-namespace:").is_some_and(|uri| {
                    uri == namespace
                        || uri
                            .split_once(";assembly=")
                            .is_some_and(|(ns, name)| ns == namespace && name.trim() == assembly)
                })
        })
    }
}
