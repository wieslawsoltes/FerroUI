//! Standard Appium XML Page Source serializer (`GET /session/:id/source`).
//!
//! Renders the live FerroUI [`TreeNode`] visual/automation hierarchy as clean, standards-compliant
//! XML compatible with Appium Inspector, XPath locators, and W3C WebDriver clients.

use crate::protocol::{ElementInfo, TreeNode};

/// Serializes one or more top-level FerroUI [`TreeNode`]s as standard Appium XML page source.
pub fn to_appium_xml(roots: &[TreeNode]) -> String {
    let mut out = String::with_capacity(4096);
    out.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    out.push_str("<AppiumAUT>\n");
    for root in roots {
        write_node(root, 1, &mut out);
    }
    out.push_str("</AppiumAUT>\n");
    out
}

fn write_node(node: &TreeNode, depth: usize, out: &mut String) {
    for _ in 0..depth {
        out.push_str("  ");
    }
    let tag = sanitize_xml_tag(&node.info.type_name);
    out.push('<');
    out.push_str(&tag);
    write_attrs(&node.info, out);

    if node.children.is_empty() {
        out.push_str("/>\n");
    } else {
        out.push_str(">\n");
        for child in &node.children {
            write_node(child, depth + 1, out);
        }
        for _ in 0..depth {
            out.push_str("  ");
        }
        out.push_str("</");
        out.push_str(&tag);
        out.push_str(">\n");
    }
}

fn write_attrs(el: &ElementInfo, out: &mut String) {
    push_attr(out, "node-id", &el.node_id.to_string());
    push_attr(out, "type", &el.type_name);
    if let Some(id) = el.automation_id.as_ref().or(el.name.as_ref()) {
        push_attr(out, "id", id);
        push_attr(out, "accessibility-id", id);
        push_attr(out, "resource-id", id);
    }
    if let Some(ref name) = el.name {
        push_attr(out, "name", name);
    }
    if let Some(ref label) = el.automation_name {
        push_attr(out, "label", label);
        push_attr(out, "content-desc", label);
    }
    if let Some(ref role) = el.role {
        push_attr(out, "role", role);
    }
    if let Some(ref text) = el.text {
        push_attr(out, "text", text);
    }
    if let Some(ref value) = el.value {
        push_attr(out, "value", value);
    }
    if !el.classes.is_empty() {
        push_attr(out, "classes", &el.classes.join(" "));
    }
    push_attr(out, "enabled", if el.enabled { "true" } else { "false" });
    push_attr(out, "visible", if el.visible { "true" } else { "false" });
    push_attr(out, "displayed", if el.visible { "true" } else { "false" });
    push_attr(out, "focused", if el.focused { "true" } else { "false" });
    push_attr(out, "hittable", if el.hittable { "true" } else { "false" });
    if let Some(checked) = el.checked {
        push_attr(out, "checked", if checked { "true" } else { "false" });
    }
    if let Some(selected) = el.selected {
        push_attr(out, "selected", if selected { "true" } else { "false" });
    }
    if let Some(expanded) = el.expanded {
        push_attr(out, "expanded", if expanded { "true" } else { "false" });
    }
    if let Some(rv) = el.range_value {
        push_attr(out, "range-value", &format!("{rv}"));
    }
    let x = el.bounds.x.round() as i64;
    let y = el.bounds.y.round() as i64;
    let w = el.bounds.width.round() as i64;
    let h = el.bounds.height.round() as i64;
    push_attr(out, "x", &x.to_string());
    push_attr(out, "y", &y.to_string());
    push_attr(out, "width", &w.to_string());
    push_attr(out, "height", &h.to_string());
    push_attr(
        out,
        "bounds",
        &format!("[{x},{y}][{},{}]", x + w, y + h),
    );
}

fn push_attr(out: &mut String, name: &str, val: &str) {
    out.push(' ');
    out.push_str(name);
    out.push_str("=\"");
    for ch in val.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\n' => out.push_str("&#10;"),
            '\r' => out.push_str("&#13;"),
            '\t' => out.push_str("&#9;"),
            c if (c as u32) < 0x20 => {}
            c => out.push(c),
        }
    }
    out.push('"');
}

fn sanitize_xml_tag(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for (i, ch) in raw.chars().enumerate() {
        let valid = if i == 0 {
            ch.is_ascii_alphabetic() || ch == '_'
        } else {
            ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-' | '.')
        };
        if valid {
            out.push(ch);
        } else {
            out.push('_');
        }
    }
    if out.is_empty() {
        "Element".to_owned()
    } else {
        out
    }
}
