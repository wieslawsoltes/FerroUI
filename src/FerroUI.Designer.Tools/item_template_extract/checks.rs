//! Prove the template still resolves its names, resources and base URI.
use super::*;

const XML: &str = "http://www.w3.org/XML/1998/namespace";

pub(super) fn template(
    document: &Document,
    root: &Node,
    property: ItemTemplateMember,
) -> Result<()> {
    require(
        property.accepts(root)
            && key_attribute(root).is_none()
            && root.xaml_name().is_none()
            && directive(root, "Class").is_none(),
        "Choose an anonymous inline template of the expected type",
    )?;
    if property == ItemTemplateMember::Template {
        require(
            component_property_attribute(document, root.id, "TargetType")?.is_some(),
            "Declare the control template's TargetType before extracting it",
        )?;
    }
    for node in document
        .ast()
        .subtree(root.id)
        .filter(|node| node.is_element())
    {
        if resource_object(node) && references::object_resource_key(document, node)?.is_none() {
            return Err(ToolError(
                "The template contains a resource without an exact string key".into(),
            ));
        }
        for attribute in node
            .attributes
            .iter()
            .filter(|attribute| !attribute.is_namespace())
        {
            if attribute.name.rsplit([':', '.']).next() == Some("ElementName") {
                prove_name(
                    document,
                    root,
                    node,
                    &attribute.markup().map_err(ToolError)?,
                    false,
                )?;
            } else if attribute.value.starts_with('{') {
                prove_markup(
                    document,
                    root,
                    node,
                    &attribute.markup().map_err(ToolError)?,
                )?;
            }
        }
        if node.local_name().rsplit('.').next() == Some("ElementName")
            || qualified_xaml_reference(node)
        {
            return Err(ToolError(
                "This template has a name reference that cannot be checked in source".into(),
            ));
        }
    }
    Ok(())
}

fn prove_markup(document: &Document, root: &Node, node: &Node, value: &MarkupValue) -> Result<()> {
    let MarkupValue::Extension(extension) = value else {
        return Ok(());
    };
    let (prefix, name) = extension
        .name
        .rsplit_once(':')
        .unwrap_or(("", &extension.name));
    if matches!(name, "Reference" | "ReferenceExtension")
        && document
            .ast()
            .namespaces(node.id)
            .get(prefix)
            .is_some_and(|uri| uri == XAML)
    {
        let target = extension
            .arguments
            .iter()
            .find(|argument| argument.name.is_none() || argument.name.as_deref() == Some("Name"))
            .ok_or_else(|| {
                ToolError("The template contains an unresolved named reference".into())
            })?;
        prove_name(document, root, node, &target.value, false)?;
    }
    let binding = matches!(
        name,
        "Binding" | "ReflectionBinding" | "CompiledBinding" | "Bind"
    );
    for argument in &extension.arguments {
        if binding && argument.name.as_deref() == Some("ElementName") {
            prove_name(document, root, node, &argument.value, false)?;
        } else if binding && matches!(argument.name.as_deref(), None | Some("Path")) {
            if let MarkupValue::Literal(path) = &argument.value {
                if path.trim_start().starts_with('#') {
                    prove_name(document, root, node, &argument.value, true)?;
                }
            }
        }
        prove_markup(document, root, node, &argument.value)?;
    }
    Ok(())
}

fn prove_name(
    document: &Document,
    root: &Node,
    node: &Node,
    value: &MarkupValue,
    path: bool,
) -> Result<()> {
    let MarkupValue::Literal(name) = value else {
        return Err(ToolError(
            "The template contains a computed name reference".into(),
        ));
    };
    let name = if path {
        name.trim_start()
            .trim_start_matches('#')
            .split(['.', '[', '?'])
            .next()
            .unwrap_or_default()
    } else {
        name.trim()
    };
    let ast = document.ast();
    let scope = ast.name_scope(node.id);
    require(
        !name.is_empty()
            && ast
                .subtree(root.id)
                .filter(|target| {
                    target.xaml_name() == Some(name) && ast.name_scope(target.id) == scope
                })
                .count()
                == 1,
        "The template refers to a name outside its own unambiguous scope",
    )
}

fn resource_object(node: &Node) -> bool {
    framework(node)
        && matches!(
            node.local_name(),
            "StaticResource"
                | "StaticResourceExtension"
                | "DynamicResource"
                | "DynamicResourceExtension"
        )
}

fn qualified_xaml_reference(node: &Node) -> bool {
    node.namespace_uri.as_deref() == Some(XAML)
        && matches!(node.local_name(), "Reference" | "ReferenceExtension")
}

pub(super) fn destination(
    document: &Document,
    template: &Node,
    owner: NodeId,
) -> Result<AuthoredResourceScope> {
    let host = element(document, owner)?;
    let ast = document.ast();
    let source = template
        .parent
        .and_then(|id| ast.node(id))
        .ok_or_else(|| ToolError("The template's property element changed".into()))?;
    require(
        host.kind == NodeKind::Element
            && ancestors(document, source)
                .skip(1)
                .any(|node| node.id == owner)
            && ast.name_scope(template.id) == ast.name_scope(owner),
        "Choose a resource owner in the consumer's current authored scope",
    )?;
    require(
        component_property_attribute(document, owner, "Resources")?.is_none(),
        "Choose a resource scope without an expression-backed Resources assignment",
    )?;
    let container = authoring::resource_container(document, owner)?;
    if let Some(container) = container {
        require(
            element(document, container)?.span.end <= template.span.start,
            "The destination Resources must precede the template consumer",
        )?;
    }
    let target = element(document, container.unwrap_or(owner))?;
    let bases = |node| {
        ancestors(document, node)
            .filter_map(|ancestor| {
                dictionary_context::attribute(ancestor, XML, "base")
                    .map(|attribute| attribute.value.as_str())
            })
            .collect::<Vec<_>>()
    };
    require(
        bases(source) == bases(target),
        "Moving this template would change its relative asset base",
    )?;
    Ok(AuthoredResourceScope {
        owner,
        container: target.id,
    })
}

fn ancestors<'a>(document: &'a Document, start: &'a Node) -> impl Iterator<Item = &'a Node> {
    std::iter::successors(Some(start), |node| document.ast().node(node.parent?))
}

pub(super) fn fresh_key(
    document: &Document,
    sources: &ResourceCopySources<'_>,
    owner: NodeId,
    key: &str,
) -> Result<()> {
    authoring::validate_key(key)?;
    require(
        !key.starts_with("\\{"),
        "Choose a template key without a leading backslash and brace",
    )?;
    let old = references::resolve(sources.scope(document), owner, key, None)?;
    require(
        old.candidates.is_empty() && !old.external,
        "The template key is already visible or has an unknown provider",
    )?;
    for document in
        std::iter::once(document).chain(sources.includes.iter().map(|include| include.document))
    {
        for node in document.ast().elements() {
            require(
                literal_key(node).as_deref() != Some(key)
                    && !references::resource_uses(document, node)?
                        .iter()
                        .any(|(_, _, used)| used == key),
                "Choose a key unused by the current document and its accepted dictionaries",
            )?;
        }
    }
    Ok(())
}

pub(super) fn dependencies(
    before: &Document,
    original: NodeId,
    after: &Document,
    copied: NodeId,
    sources: &ResourceCopySources<'_>,
) -> Result<()> {
    let original = before
        .ast()
        .subtree(original)
        .filter(|node| node.is_element())
        .collect::<Vec<_>>();
    let copied = after
        .ast()
        .subtree(copied)
        .filter(|node| node.is_element())
        .collect::<Vec<_>>();
    require(
        original.len() == copied.len(),
        "Extraction changed the template's authored structure",
    )?;
    let mapping = original
        .iter()
        .zip(&copied)
        .map(|(old, new)| (old.id, new.id))
        .collect::<BTreeMap<_, _>>();
    for (old, new) in original.into_iter().zip(copied) {
        let uses = references::resource_uses(before, old)?;
        require(
            uses == references::resource_uses(after, new)?,
            "Extraction changed a resource expression",
        )?;
        for (_, _, key) in uses {
            let previous = references::resolve(sources.scope(before), old.id, &key, None)?;
            let current = references::resolve(sources.scope(after), new.id, &key, None)?;
            let expected = previous
                .provider()
                .or_else(|| previous.unique())
                .map(|location| remap(location, &mapping));
            let actual = current.provider().or_else(|| current.unique());
            let expected_candidates = previous
                .candidates
                .iter()
                .copied()
                .map(|location| remap(location, &mapping))
                .collect::<BTreeSet<_>>();
            require(
                expected.is_some()
                    && expected == actual
                    && expected_candidates == current.candidates,
                format!(
                    "Moving this template would change the resource '{key}' or its scope cannot be proven"
                ),
            )?;
        }
    }
    Ok(())
}

fn remap<'a>(
    mut location: ComponentResourceLocation<'a>,
    mapping: &BTreeMap<NodeId, NodeId>,
) -> ComponentResourceLocation<'a> {
    if location.uri.is_none() {
        location.node = mapping
            .get(&location.node)
            .copied()
            .unwrap_or(location.node);
    }
    location
}
