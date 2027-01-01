//! Pure-Rust XPath 1.0 evaluator plus Appium native mobile locator evaluators
//! (`-android uiautomator`, `-ios predicate string`, `-ios class chain`) over FerroUI's live
//! [`TreeNode`] UI hierarchy.

use crate::error::{AutomationError, Result};
use crate::protocol::{ElementInfo, TreeNode};
use std::collections::HashSet;

// -----------------------------------------------------------------------------
// Flattened indexed tree with parent links so XPath axes (child, descendant,
// parent, ancestor, following-sibling, preceding-sibling) evaluate cleanly.
// -----------------------------------------------------------------------------

struct FlatNode<'a> {
    info: &'a ElementInfo,
    parent: Option<usize>,
    children: Vec<usize>,
}

struct FlatTree<'a> {
    nodes: Vec<FlatNode<'a>>,
    roots: Vec<usize>,
}

impl<'a> FlatTree<'a> {
    fn from_roots(tree_roots: &'a [TreeNode]) -> Self {
        let mut flat = Self {
            nodes: Vec::new(),
            roots: Vec::new(),
        };
        for r in tree_roots {
            let idx = flat.insert(r, None);
            flat.roots.push(idx);
        }
        flat
    }

    fn insert(&mut self, node: &'a TreeNode, parent: Option<usize>) -> usize {
        let idx = self.nodes.len();
        self.nodes.push(FlatNode {
            info: &node.info,
            parent,
            children: Vec::new(),
        });
        let mut child_indices = Vec::with_capacity(node.children.len());
        for ch in &node.children {
            let cidx = self.insert(ch, Some(idx));
            child_indices.push(cidx);
        }
        self.nodes[idx].children = child_indices;
        idx
    }

    fn all_indices(&self) -> Vec<usize> {
        (0..self.nodes.len()).collect()
    }

    fn descendants_strict(&self, start: usize, out: &mut Vec<usize>) {
        for &c in &self.nodes[start].children {
            out.push(c);
            self.descendants_strict(c, out);
        }
    }

    fn descendants_inclusive(&self, start: usize, out: &mut Vec<usize>) {
        out.push(start);
        for &c in &self.nodes[start].children {
            self.descendants_inclusive(c, out);
        }
    }

    fn attr_value(&self, idx: usize, attr: &str) -> Option<String> {
        let el = self.nodes[idx].info;
        match attr {
            "id" | "resource-id" | "automation-id" | "data-testid" => el
                .automation_id
                .clone()
                .or_else(|| el.name.clone()),
            "accessibility-id" => el
                .automation_id
                .clone()
                .or_else(|| el.name.clone())
                .or_else(|| el.automation_name.clone()),
            "name" => el.name.clone().or_else(|| el.automation_name.clone()),
            "label" | "content-desc" | "automation-name" | "aria-label" => {
                el.automation_name.clone().or_else(|| el.text.clone())
            }
            "text" => el.text.clone().or_else(|| el.automation_name.clone()),
            "value" | "aria-valuenow" => el
                .value
                .clone()
                .or_else(|| el.text.clone())
                .or_else(|| el.range_value.map(|v| format!("{v}"))),
            "type" | "class" | "tag" | "data-ferroui-type" => Some(el.type_name.clone()),
            "classes" => Some(el.classes.join(" ")),
            "role" => {
                let raw = el.role.as_deref().unwrap_or(&el.type_name);
                Some(xpath_role_to_aria(raw, &el.type_name).to_owned())
            }
            "enabled" => Some(el.enabled.to_string()),
            "disabled" => (!el.enabled).then(|| "true".to_owned()),
            "aria-disabled" => Some((!el.enabled).to_string()),
            "visible" | "displayed" => Some(el.visible.to_string()),
            "hidden" => (!el.visible).then(|| "true".to_owned()),
            "focused" => Some(el.focused.to_string()),
            "hittable" | "clickable" => Some(el.hittable.to_string()),
            "checked" | "aria-checked" => el.checked.map(|b| b.to_string()),
            "selected" | "aria-selected" => el.selected.or(el.checked).map(|b| b.to_string()),
            "expanded" | "aria-expanded" => el.expanded.map(|b| b.to_string()),
            "x" => Some(format!("{}", el.bounds.x.round() as i64)),
            "y" => Some(format!("{}", el.bounds.y.round() as i64)),
            "width" => Some(format!("{}", el.bounds.width.round() as i64)),
            "height" => Some(format!("{}", el.bounds.height.round() as i64)),
            "bounds" => Some(format!(
                "[{},{}][{},{}]",
                el.bounds.x.round() as i64,
                el.bounds.y.round() as i64,
                el.bounds.right().round() as i64,
                el.bounds.bottom().round() as i64
            )),
            "node-id" => Some(el.node_id.to_string()),
            _ => None,
        }
    }

    fn text_value(&self, idx: usize) -> String {
        let el = self.nodes[idx].info;
        el.text
            .clone()
            .or_else(|| el.automation_name.clone())
            .or_else(|| el.value.clone())
            .unwrap_or_default()
    }
}

fn xpath_role_to_aria<'a>(role: &'a str, type_name: &str) -> &'a str {
    if type_name.eq_ignore_ascii_case("ToggleSwitch") {
        return "switch";
    }
    match role.to_ascii_lowercase().as_str() {
        "button" | "splitbutton" => "button",
        "checkbox" => "checkbox",
        "radiobutton" => "radio",
        "combobox" => "combobox",
        "comboboxitem" | "listitem" => "option",
        "list" => "listbox",
        "edit" => "textbox",
        "hyperlink" => "link",
        "image" => "img",
        "menu" => "menu",
        "menubar" => "menubar",
        "menuitem" => "menuitem",
        "progressbar" => "progressbar",
        "scrollbar" => "scrollbar",
        "slider" => "slider",
        "spinner" => "spinbutton",
        "statusbar" => "status",
        "tab"
            if role == "tab"
                && !type_name.eq_ignore_ascii_case("TabControl")
                && !type_name.eq_ignore_ascii_case("TabStrip") =>
        {
            "tab"
        }
        "tab" => "tablist",
        "tabitem" => "tab",
        "text" => "text",
        "toolbar" => "toolbar",
        "tooltip" => "tooltip",
        "tree" => "tree",
        "treeitem" => "treeitem",
        "datagrid" | "table" | "calendar" => "grid",
        "dataitem" => "row",
        "header" => "rowgroup",
        "headeritem" => "columnheader",
        "document" => "document",
        "separator" => "separator",
        "group" | "expander" => "group",
        "window" | "pane" | "scrollviewer" => "region",
        "titlebar" => "banner",
        "switch" => "switch",
        _ => role,
    }
}

// =============================================================================
// 1. XPath 1.0 Evaluator
// =============================================================================

#[derive(Clone, Debug)]
enum Axis {
    Child,
    Descendant,
    DescendantOrSelf,
    SelfNode,
    Parent,
    Ancestor,
    FollowingSibling,
    PrecedingSibling,
}

#[derive(Clone, Debug)]
struct Step {
    axis: Axis,
    node_test: String,
    predicates: Vec<Expr>,
}

#[derive(Clone, Debug)]
enum Expr {
    StringLit(String),
    Number(f64),
    Bool(bool),
    Attr(String),
    Func { name: String, args: Vec<Expr> },
    Compare { op: CmpOp, lhs: Box<Expr>, rhs: Box<Expr> },
    And(Box<Expr>, Box<Expr>),
    Or(Box<Expr>, Box<Expr>),
    Not(Box<Expr>),
    Path(Vec<Step>),
}

#[derive(Clone, Copy, Debug)]
enum CmpOp {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

#[derive(Clone, Debug)]
enum XVal {
    Str(String),
    Num(f64),
    Bool(bool),
    Present(bool),
}

impl XVal {
    fn as_str(&self) -> String {
        match self {
            Self::Str(s) => s.clone(),
            Self::Num(n) => {
                if n.fract() == 0.0 {
                    format!("{}", *n as i64)
                } else {
                    format!("{n}")
                }
            }
            Self::Bool(b) | Self::Present(b) => b.to_string(),
        }
    }

    fn as_num(&self) -> Option<f64> {
        match self {
            Self::Num(n) => Some(*n),
            Self::Str(s) => s.trim().parse::<f64>().ok(),
            Self::Bool(b) => Some(if *b { 1.0 } else { 0.0 }),
            Self::Present(b) => Some(if *b { 1.0 } else { 0.0 }),
        }
    }

    fn as_bool(&self, pos_1based: usize) -> bool {
        match self {
            Self::Bool(b) | Self::Present(b) => *b,
            Self::Num(n) => (*n as usize) == pos_1based && *n >= 1.0,
            Self::Str(s) => !s.is_empty(),
        }
    }
}

/// Evaluates an XPath 1.0 expression (including `|` unions, axes, functions, and positional
/// predicates) against the given UI tree roots, returning all matching elements in document order.
pub fn eval_xpath(roots: &[TreeNode], xpath: &str) -> Result<Vec<ElementInfo>> {
    eval_xpath_scoped(roots, xpath, false)
}

/// Evaluates an XPath 1.0 expression with optional element-root context scoping (`scoped_to_root`:
/// when `true`, the context node is `roots[0]`, matching `POST /element/:id/element` and BiDi
/// `startNodes`, so `.//Tag` and `./Tag` search descendants without returning `roots[0]` itself).
pub fn eval_xpath_scoped(
    roots: &[TreeNode],
    xpath: &str,
    scoped_to_root: bool,
) -> Result<Vec<ElementInfo>> {
    let trimmed = xpath.trim();
    if trimmed.is_empty() {
        return Err(AutomationError::invalid_input("empty XPath expression"));
    }
    let flat = FlatTree::from_roots(roots);
    let branches = split_top_level(trimmed, '|');
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    let ctx_start = if scoped_to_root && !flat.roots.is_empty() {
        Some(flat.roots[0])
    } else {
        None
    };
    for branch in branches {
        let steps = parse_xpath_path(branch.trim())?;
        let matches = eval_steps(&flat, &steps, ctx_start);
        for idx in matches {
            if seen.insert(idx) {
                out.push(flat.nodes[idx].info.clone());
            }
        }
    }
    Ok(out)
}

fn eval_steps(flat: &FlatTree<'_>, steps: &[Step], context_start: Option<usize>) -> Vec<usize> {
    // Virtual document root is represented by `None` before the first step.
    let mut current: Vec<Option<usize>> = match context_start {
        Some(idx) => vec![Some(idx)],
        None => vec![None],
    };

    for step in steps {
        let mut next: Vec<Option<usize>> = Vec::new();
        let mut seen = HashSet::new();
        for &ctx in &current {
            if matches!(step.axis, Axis::SelfNode) && ctx.is_none() {
                // `.` at virtual document root preserves document-root context so `.//Tag` and
                // `./Root` resolve identically to `//Tag` and `/Root`.
                if !next.contains(&None) {
                    next.push(None);
                }
                continue;
            }
            let mut candidates = Vec::new();
            match step.axis {
                Axis::Child => match ctx {
                    None => candidates.extend(flat.roots.iter().copied()),
                    Some(id) => candidates.extend(flat.nodes[id].children.iter().copied()),
                },
                Axis::Descendant => match ctx {
                    None => candidates.extend(flat.all_indices()),
                    Some(id) => flat.descendants_strict(id, &mut candidates),
                },
                Axis::DescendantOrSelf => match ctx {
                    None => candidates.extend(flat.all_indices()),
                    Some(id) => flat.descendants_inclusive(id, &mut candidates),
                },
                Axis::SelfNode => {
                    if let Some(id) = ctx {
                        candidates.push(id);
                    }
                }
                Axis::Parent => {
                    if let Some(id) = ctx {
                        if let Some(p) = flat.nodes[id].parent {
                            candidates.push(p);
                        }
                    }
                }
                Axis::Ancestor => {
                    if let Some(mut cur) = ctx {
                        while let Some(p) = flat.nodes[cur].parent {
                            candidates.push(p);
                            cur = p;
                        }
                    }
                }
                Axis::FollowingSibling | Axis::PrecedingSibling => {
                    if let Some(id) = ctx {
                        let siblings: &[usize] = match flat.nodes[id].parent {
                            Some(p) => &flat.nodes[p].children,
                            None => &flat.roots,
                        };
                        if let Some(pos) = siblings.iter().position(|&s| s == id) {
                            if matches!(step.axis, Axis::FollowingSibling) {
                                candidates.extend_from_slice(&siblings[pos + 1..]);
                            } else {
                                candidates.extend_from_slice(&siblings[..pos]);
                            }
                        }
                    }
                }
            }

            // Filter by node_test (also stripping Appium root wrapper `<AppiumAUT>` if matched at root).
            let mut filtered: Vec<usize> = candidates
                .into_iter()
                .filter(|&id| matches_node_test(flat.nodes[id].info, &step.node_test))
                .collect();

            // Apply predicates sequentially with 1-based position and last().
            for pred in &step.predicates {
                let total = filtered.len();
                let mut kept = Vec::new();
                for (i, &id) in filtered.iter().enumerate() {
                    let pos1 = i + 1;
                    let val = eval_expr(flat, id, pos1, total, pred);
                    if val.as_bool(pos1) {
                        kept.push(id);
                    }
                }
                filtered = kept;
            }

            for id in filtered {
                if seen.insert(id) {
                    next.push(Some(id));
                }
            }
        }
        current = next;
        if current.is_empty() {
            break;
        }
    }

    current.into_iter().flatten().collect()
}

fn matches_node_test(el: &ElementInfo, test: &str) -> bool {
    if test == "*" || test == "node()" {
        return true;
    }
    let normalized = map_xcui_or_android_type(test);
    el.type_name == normalized
        || el.type_name.eq_ignore_ascii_case(normalized)
        || el.role.as_deref().is_some_and(|r| r.eq_ignore_ascii_case(normalized))
}

fn eval_expr(flat: &FlatTree<'_>, idx: usize, pos1: usize, last: usize, expr: &Expr) -> XVal {
    match expr {
        Expr::StringLit(s) => XVal::Str(s.clone()),
        Expr::Number(n) => XVal::Num(*n),
        Expr::Bool(b) => XVal::Bool(*b),
        Expr::Attr(name) => match flat.attr_value(idx, name) {
            Some(v) => XVal::Str(v),
            None => XVal::Present(false),
        },
        Expr::Not(inner) => XVal::Bool(!eval_expr(flat, idx, pos1, last, inner).as_bool(pos1)),
        Expr::And(a, b) => {
            let av = eval_expr(flat, idx, pos1, last, a).as_bool(pos1);
            XVal::Bool(av && eval_expr(flat, idx, pos1, last, b).as_bool(pos1))
        }
        Expr::Or(a, b) => {
            let av = eval_expr(flat, idx, pos1, last, a).as_bool(pos1);
            XVal::Bool(av || eval_expr(flat, idx, pos1, last, b).as_bool(pos1))
        }
        Expr::Compare { op, lhs, rhs } => {
            let lv = eval_expr(flat, idx, pos1, last, lhs);
            let rv = eval_expr(flat, idx, pos1, last, rhs);
            let res = if matches!(lv, XVal::Present(false)) || matches!(rv, XVal::Present(false)) {
                matches!(op, CmpOp::Ne)
            } else if let (Some(ln), Some(rn)) = (lv.as_num(), rv.as_num()) {
                match op {
                    CmpOp::Eq => (ln - rn).abs() < 1e-9,
                    CmpOp::Ne => (ln - rn).abs() >= 1e-9,
                    CmpOp::Lt => ln < rn,
                    CmpOp::Le => ln <= rn,
                    CmpOp::Gt => ln > rn,
                    CmpOp::Ge => ln >= rn,
                }
            } else {
                let ls = lv.as_str();
                let rs = rv.as_str();
                match op {
                    CmpOp::Eq => ls == rs,
                    CmpOp::Ne => ls != rs,
                    CmpOp::Lt => ls < rs,
                    CmpOp::Le => ls <= rs,
                    CmpOp::Gt => ls > rs,
                    CmpOp::Ge => ls >= rs,
                }
            };
            XVal::Bool(res)
        }
        Expr::Path(steps) => {
            let hits = eval_steps(flat, steps, Some(idx));
            if let Some(&first) = hits.first() {
                XVal::Str(flat.text_value(first))
            } else {
                XVal::Present(false)
            }
        }
        Expr::Func { name, args } => match name.as_str() {
            "text" => XVal::Str(flat.text_value(idx)),
            "position" => XVal::Num(pos1 as f64),
            "last" => XVal::Num(last as f64),
            "true" => XVal::Bool(true),
            "false" => XVal::Bool(false),
            "not" => {
                let v = args
                    .first()
                    .is_some_and(|a| eval_expr(flat, idx, pos1, last, a).as_bool(pos1));
                XVal::Bool(!v)
            }
            "contains" => {
                let hay = args
                    .first()
                    .map(|a| eval_expr(flat, idx, pos1, last, a).as_str())
                    .unwrap_or_default();
                let needle = args
                    .get(1)
                    .map(|a| eval_expr(flat, idx, pos1, last, a).as_str())
                    .unwrap_or_default();
                XVal::Bool(hay.contains(&needle))
            }
            "starts-with" => {
                let hay = args
                    .first()
                    .map(|a| eval_expr(flat, idx, pos1, last, a).as_str())
                    .unwrap_or_default();
                let needle = args
                    .get(1)
                    .map(|a| eval_expr(flat, idx, pos1, last, a).as_str())
                    .unwrap_or_default();
                XVal::Bool(hay.starts_with(&needle))
            }
            "ends-with" => {
                let hay = args
                    .first()
                    .map(|a| eval_expr(flat, idx, pos1, last, a).as_str())
                    .unwrap_or_default();
                let needle = args
                    .get(1)
                    .map(|a| eval_expr(flat, idx, pos1, last, a).as_str())
                    .unwrap_or_default();
                XVal::Bool(hay.ends_with(&needle))
            }
            "normalize-space" => {
                let s = args
                    .first()
                    .map(|a| eval_expr(flat, idx, pos1, last, a).as_str())
                    .unwrap_or_else(|| flat.text_value(idx));
                let collapsed = s.split_whitespace().collect::<Vec<_>>().join(" ");
                XVal::Str(collapsed)
            }
            "string-length" => {
                let s = args
                    .first()
                    .map(|a| eval_expr(flat, idx, pos1, last, a).as_str())
                    .unwrap_or_else(|| flat.text_value(idx));
                XVal::Num(s.chars().count() as f64)
            }
            "lower-case" => {
                let s = args
                    .first()
                    .map(|a| eval_expr(flat, idx, pos1, last, a).as_str())
                    .unwrap_or_default();
                XVal::Str(s.to_lowercase())
            }
            _ => XVal::Bool(false),
        },
    }
}

const MAX_QUERY_LEN: usize = 16 * 1024;
const MAX_QUERY_DEPTH: usize = 64;

fn parse_xpath_path(input: &str) -> Result<Vec<Step>> {
    if input.len() > MAX_QUERY_LEN {
        return Err(AutomationError::invalid_input(format!(
            "XPath expression exceeds {MAX_QUERY_LEN} byte limit"
        )));
    }
    parse_xpath_path_depth(input, 0)
}

fn parse_xpath_path_depth(input: &str, depth: usize) -> Result<Vec<Step>> {
    if depth > MAX_QUERY_DEPTH {
        return Err(AutomationError::invalid_input(format!(
            "XPath nesting exceeds maximum depth of {MAX_QUERY_DEPTH}"
        )));
    }
    let mut i = 0;
    let mut steps = Vec::new();

    // Strip optional virtual `<AppiumAUT>` root wrapper prefix `/AppiumAUT` if present.
    let mut s = input.trim();
    if let Some(rest) = s.strip_prefix("/AppiumAUT") {
        if rest.is_empty() || rest.starts_with('/') {
            s = rest;
        }
    }
    if s.is_empty() {
        return Ok(vec![Step {
            axis: Axis::Child,
            node_test: "*".to_owned(),
            predicates: Vec::new(),
        }]);
    }

    let chars: Vec<char> = s.chars().collect();
    while i < chars.len() {
        let mut axis = Axis::Child;
        if chars[i] == '/' {
            if i + 1 < chars.len() && chars[i + 1] == '/' {
                axis = Axis::Descendant;
                i += 2;
            } else {
                axis = Axis::Child;
                i += 1;
            }
        }
        if i >= chars.len() {
            break;
        }

        // Read step segment up to next top-level '/'.
        let seg_start = i;
        let mut bracket_depth = 0usize;
        let mut quote: Option<char> = None;
        while i < chars.len() {
            let c = chars[i];
            if let Some(q) = quote {
                if c == q {
                    quote = None;
                }
            } else {
                match c {
                    '\'' | '"' => quote = Some(c),
                    '[' => bracket_depth += 1,
                    ']' => bracket_depth = bracket_depth.saturating_sub(1),
                    '/' if bracket_depth == 0 => break,
                    _ => {}
                }
            }
            i += 1;
        }
        let seg: String = chars[seg_start..i].iter().collect();
        let seg = seg.trim();
        if seg.is_empty() {
            continue;
        }
        if seg == "." {
            steps.push(Step {
                axis: Axis::SelfNode,
                node_test: "*".to_owned(),
                predicates: Vec::new(),
            });
            continue;
        }
        if seg == ".." {
            steps.push(Step {
                axis: Axis::Parent,
                node_test: "*".to_owned(),
                predicates: Vec::new(),
            });
            continue;
        }

        // Handle explicit XPath axis syntax `axis::NodeTest[...]`.
        let rest = if let Some((ax_name, after)) = seg.split_once("::") {
            axis = match ax_name.trim() {
                "child" => Axis::Child,
                "descendant" => Axis::Descendant,
                "descendant-or-self" => Axis::DescendantOrSelf,
                "self" => Axis::SelfNode,
                "parent" => Axis::Parent,
                "ancestor" | "ancestor-or-self" => Axis::Ancestor,
                "following-sibling" => Axis::FollowingSibling,
                "preceding-sibling" => Axis::PrecedingSibling,
                other => {
                    return Err(AutomationError::invalid_input(format!(
                        "unsupported XPath axis '{other}'"
                    )));
                }
            };
            after
        } else {
            seg
        };

        let (node_test, pred_strs) = split_node_and_predicates(rest)?;
        let mut predicates = Vec::with_capacity(pred_strs.len());
        for p in pred_strs {
            predicates.push(parse_expr_depth(&p, depth + 1)?);
        }
        steps.push(Step {
            axis,
            node_test,
            predicates,
        });
    }

    if steps.is_empty() {
        return Err(AutomationError::invalid_input(format!(
            "invalid XPath expression '{input}'"
        )));
    }
    Ok(steps)
}

fn split_node_and_predicates(seg: &str) -> Result<(String, Vec<String>)> {
    let chars: Vec<char> = seg.chars().collect();
    let mut i = 0;
    while i < chars.len() && chars[i] != '[' {
        i += 1;
    }
    let node_test: String = chars[..i].iter().collect();
    let node_test = node_test.trim().to_owned();
    let mut preds = Vec::new();
    while i < chars.len() {
        if chars[i] != '[' {
            return Err(AutomationError::invalid_input(format!(
                "unexpected character '{}' in XPath step '{seg}'",
                chars[i]
            )));
        }
        i += 1;
        let start = i;
        let mut depth = 1usize;
        let mut quote: Option<char> = None;
        while i < chars.len() && depth > 0 {
            let c = chars[i];
            if let Some(q) = quote {
                if c == q {
                    quote = None;
                }
            } else {
                match c {
                    '\'' | '"' => quote = Some(c),
                    '[' => depth += 1,
                    ']' => depth -= 1,
                    _ => {}
                }
            }
            if depth > 0 {
                i += 1;
            }
        }
        if depth != 0 {
            return Err(AutomationError::invalid_input(format!(
                "unclosed '[' in XPath step '{seg}'"
            )));
        }
        let p: String = chars[start..i].iter().collect();
        preds.push(p.trim().to_owned());
        i += 1;
    }
    Ok((
        if node_test.is_empty() {
            "*".to_owned()
        } else {
            node_test
        },
        preds,
    ))
}

fn parse_expr_depth(input: &str, depth: usize) -> Result<Expr> {
    if depth > MAX_QUERY_DEPTH {
        return Err(AutomationError::invalid_input(format!(
            "XPath expression nesting exceeds maximum depth of {MAX_QUERY_DEPTH}"
        )));
    }
    let s = strip_outer_parens(input.trim());
    if s.is_empty() {
        return Err(AutomationError::invalid_input("empty XPath predicate"));
    }

    // Lowest precedence: `or`
    if let Some((l, r)) = split_keyword_op(s, "or") {
        return Ok(Expr::Or(
            Box::new(parse_expr_depth(l, depth + 1)?),
            Box::new(parse_expr_depth(r, depth + 1)?),
        ));
    }
    // Next: `and`
    if let Some((l, r)) = split_keyword_op(s, "and") {
        return Ok(Expr::And(
            Box::new(parse_expr_depth(l, depth + 1)?),
            Box::new(parse_expr_depth(r, depth + 1)?),
        ));
    }
    // Comparisons: `!=`, `<=`, `>=`, `=`, `<`, `>`
    for (tok, op) in [
        ("!=", CmpOp::Ne),
        ("<=", CmpOp::Le),
        (">=", CmpOp::Ge),
        ("=", CmpOp::Eq),
        ("<", CmpOp::Lt),
        (">", CmpOp::Gt),
    ] {
        if let Some((l, r)) = split_binary_token(s, tok) {
            return Ok(Expr::Compare {
                op,
                lhs: Box::new(parse_expr_depth(l, depth + 1)?),
                rhs: Box::new(parse_expr_depth(r, depth + 1)?),
            });
        }
    }

    // String literal
    if (s.starts_with('\'') && s.ends_with('\'') && s.len() >= 2)
        || (s.starts_with('"') && s.ends_with('"') && s.len() >= 2)
    {
        return Ok(Expr::StringLit(s[1..s.len() - 1].to_owned()));
    }
    // Number literal
    if let Ok(n) = s.parse::<f64>() {
        return Ok(Expr::Number(n));
    }
    if s == "true" {
        return Ok(Expr::Bool(true));
    }
    if s == "false" {
        return Ok(Expr::Bool(false));
    }
    // Attribute `@foo`
    if let Some(attr) = s.strip_prefix('@') {
        return Ok(Expr::Attr(attr.trim().to_owned()));
    }
    // Function call `name(arg1, arg2)`
    if let Some(open) = s.find('(') {
        if s.ends_with(')') {
            let fname = s[..open].trim();
            if !fname.is_empty() && fname.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
                let inner = s[open + 1..s.len() - 1].trim();
                let mut args = Vec::new();
                if !inner.is_empty() {
                    for part in split_top_level(inner, ',') {
                        args.push(parse_expr_depth(part.trim(), depth + 1)?);
                    }
                }
                if fname == "not" && args.len() == 1 {
                    return Ok(Expr::Not(Box::new(args.pop().unwrap())));
                }
                return Ok(Expr::Func {
                    name: fname.to_owned(),
                    args,
                });
            }
        }
    }

    // Relative path expression inside predicate (e.g. `[TextBlock]` or `[.//Button]`).
    let steps = parse_xpath_path_depth(s, depth + 1)?;
    Ok(Expr::Path(steps))
}

fn strip_outer_parens(mut s: &str) -> &str {
    loop {
        if !(s.starts_with('(') && s.ends_with(')')) {
            return s;
        }
        let mut depth = 0usize;
        let mut quote: Option<char> = None;
        let mut wraps_all = true;
        for (idx, c) in s.char_indices() {
            if let Some(q) = quote {
                if c == q {
                    quote = None;
                }
                continue;
            }
            match c {
                '\'' | '"' => quote = Some(c),
                '(' => depth += 1,
                ')' => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 && idx + 1 < s.len() {
                        wraps_all = false;
                        break;
                    }
                }
                _ => {}
            }
        }
        if wraps_all {
            s = s[1..s.len() - 1].trim();
        } else {
            return s;
        }
    }
}

fn split_top_level(s: &str, delim: char) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut start = 0;
    let mut paren = 0usize;
    let mut bracket = 0usize;
    let mut quote: Option<char> = None;
    for (idx, c) in s.char_indices() {
        if let Some(q) = quote {
            if c == q {
                quote = None;
            }
            continue;
        }
        match c {
            '\'' | '"' => quote = Some(c),
            '(' => paren += 1,
            ')' => paren = paren.saturating_sub(1),
            '[' => bracket += 1,
            ']' => bracket = bracket.saturating_sub(1),
            x if x == delim && paren == 0 && bracket == 0 => {
                parts.push(&s[start..idx]);
                start = idx + c.len_utf8();
            }
            _ => {}
        }
    }
    parts.push(&s[start..]);
    parts
}

fn split_keyword_op<'a>(s: &'a str, kw: &str) -> Option<(&'a str, &'a str)> {
    let mut paren = 0usize;
    let mut bracket = 0usize;
    let mut quote: Option<char> = None;
    let bytes = s.as_bytes();
    let kw_bytes = kw.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let c = bytes[i] as char;
        if let Some(q) = quote {
            if c == q {
                quote = None;
            }
            i += 1;
            continue;
        }
        match c {
            '\'' | '"' => quote = Some(c),
            '(' => paren += 1,
            ')' => paren = paren.saturating_sub(1),
            '[' => bracket += 1,
            ']' => bracket = bracket.saturating_sub(1),
            _ if paren == 0
                && bracket == 0
                && bytes[i..].len() >= kw_bytes.len()
                && bytes[i..i + kw_bytes.len()].eq_ignore_ascii_case(kw_bytes) =>
            {
                let prev_ok = i == 0 || bytes[i - 1].is_ascii_whitespace() || bytes[i - 1] == b')' || bytes[i - 1] == b']';
                let next_idx = i + kw_bytes.len();
                let next_ok = next_idx >= bytes.len() || bytes[next_idx].is_ascii_whitespace() || bytes[next_idx] == b'(' || bytes[next_idx] == b'[';
                if prev_ok && next_ok && i > 0 && next_idx < bytes.len() {
                    return Some((s[..i].trim(), s[next_idx..].trim()));
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

fn split_binary_token<'a>(s: &'a str, tok: &str) -> Option<(&'a str, &'a str)> {
    let mut paren = 0usize;
    let mut bracket = 0usize;
    let mut quote: Option<char> = None;
    let bytes = s.as_bytes();
    let tb = tok.as_bytes();
    let mut i = 0;
    while i + tb.len() <= bytes.len() {
        let c = bytes[i] as char;
        if let Some(q) = quote {
            if c == q {
                quote = None;
            }
            i += 1;
            continue;
        }
        match c {
            '\'' | '"' => quote = Some(c),
            '(' => paren += 1,
            ')' => paren = paren.saturating_sub(1),
            '[' => bracket += 1,
            ']' => bracket = bracket.saturating_sub(1),
            _ if paren == 0 && bracket == 0 && &bytes[i..i + tb.len()] == tb => {
                // Avoid splitting `=` inside `!=`, `<=`, `>=`.
                if tok == "="
                    && i > 0
                    && matches!(bytes[i - 1], b'!' | b'<' | b'>' | b'=')
                {
                    i += 1;
                    continue;
                }
                if tok == "=" && i + 1 < bytes.len() && bytes[i + 1] == b'=' {
                    // Treat `==` cleanly too (used by iOS predicate / relaxed expressions).
                    return Some((s[..i].trim(), s[i + 2..].trim()));
                }
                return Some((s[..i].trim(), s[i + tb.len()..].trim()));
            }
            _ => {}
        }
        i += 1;
    }
    None
}

// =============================================================================
// 2. Appium `-android uiautomator` Evaluator
// =============================================================================

/// Evaluates an Android `UiSelector` expression (e.g.
/// `new UiSelector().resourceId("DemoButton").textContains("Standard")`).
pub fn eval_android_uiautomator(roots: &[TreeNode], expr: &str) -> Result<Vec<ElementInfo>> {
    if expr.len() > MAX_QUERY_LEN {
        return Err(AutomationError::invalid_input(format!(
            "UiSelector expression exceeds {MAX_QUERY_LEN} byte limit"
        )));
    }
    let flat = FlatTree::from_roots(roots);
    let mut clauses: Vec<(String, String)> = Vec::new();
    let mut idx = 0usize;
    let chars: Vec<char> = expr.chars().collect();
    while idx < chars.len() {
        if chars[idx] == '.' {
            idx += 1;
            let name_start = idx;
            while idx < chars.len() && (chars[idx].is_ascii_alphanumeric() || chars[idx] == '_') {
                idx += 1;
            }
            let method: String = chars[name_start..idx].iter().collect();
            while idx < chars.len() && chars[idx].is_whitespace() {
                idx += 1;
            }
            if idx < chars.len() && chars[idx] == '(' {
                idx += 1;
                let arg_start = idx;
                let mut depth = 1usize;
                let mut quote: Option<char> = None;
                while idx < chars.len() && depth > 0 {
                    let c = chars[idx];
                    if let Some(q) = quote {
                        if c == q {
                            quote = None;
                        }
                    } else if c == '"' || c == '\'' {
                        quote = Some(c);
                    } else if c == '(' {
                        depth += 1;
                    } else if c == ')' {
                        depth -= 1;
                    }
                    if depth > 0 {
                        idx += 1;
                    }
                }
                let raw_arg: String = chars[arg_start..idx].iter().collect();
                let arg = unquote(raw_arg.trim());
                if !method.is_empty() {
                    clauses.push((method, arg));
                }
                if idx < chars.len() && chars[idx] == ')' {
                    idx += 1;
                }
            }
            continue;
        }
        idx += 1;
    }
    if clauses.is_empty() {
        return Err(AutomationError::invalid_input(format!(
            "could not parse UiSelector expression: '{expr}'"
        )));
    }

    let mut instance_filter: Option<usize> = None;
    let mut out = Vec::new();
    for node_idx in flat.all_indices() {
        let el = flat.nodes[node_idx].info;
        let mut ok = true;
        for (method, arg) in &clauses {
            match method.as_str() {
                "resourceId" => {
                    let bare = arg.rsplit('/').next().unwrap_or(arg);
                    ok &= el.automation_id.as_deref() == Some(bare)
                        || el.name.as_deref() == Some(bare)
                        || el.automation_id.as_deref() == Some(arg.as_str());
                }
                "resourceIdMatches" => {
                    ok &= el.automation_id.as_deref().is_some_and(|v| v.contains(arg))
                        || el.name.as_deref().is_some_and(|v| v.contains(arg));
                }
                "text" => {
                    ok &= el.text.as_deref() == Some(arg.as_str())
                        || el.automation_name.as_deref() == Some(arg.as_str());
                }
                "textContains" => {
                    ok &= el.text.as_deref().is_some_and(|t| t.contains(arg))
                        || el.automation_name.as_deref().is_some_and(|t| t.contains(arg));
                }
                "textStartsWith" => {
                    ok &= el.text.as_deref().is_some_and(|t| t.starts_with(arg))
                        || el.automation_name.as_deref().is_some_and(|t| t.starts_with(arg));
                }
                "description" => {
                    ok &= el.automation_name.as_deref() == Some(arg.as_str())
                        || el.name.as_deref() == Some(arg.as_str());
                }
                "descriptionContains" => {
                    ok &= el.automation_name.as_deref().is_some_and(|d| d.contains(arg))
                        || el.name.as_deref().is_some_and(|d| d.contains(arg));
                }
                "className" => {
                    let norm = map_xcui_or_android_type(arg);
                    ok &= el.type_name.eq_ignore_ascii_case(norm);
                }
                "checked" => {
                    let want = arg.eq_ignore_ascii_case("true");
                    ok &= el.checked == Some(want);
                }
                "selected" => {
                    let want = arg.eq_ignore_ascii_case("true");
                    ok &= el.selected.or(el.checked) == Some(want);
                }
                "enabled" => {
                    let want = arg.eq_ignore_ascii_case("true");
                    ok &= el.enabled == want;
                }
                "clickable" => {
                    let want = arg.eq_ignore_ascii_case("true");
                    ok &= el.hittable == want;
                }
                "focusable" | "focused" => {
                    let want = arg.eq_ignore_ascii_case("true");
                    ok &= el.focused == want;
                }
                "instance" | "index" => {
                    instance_filter = arg.parse::<usize>().ok();
                }
                _ => {}
            }
            if !ok {
                break;
            }
        }
        if ok {
            out.push(el.clone());
        }
    }

    if let Some(n) = instance_filter {
        Ok(out.into_iter().nth(n).into_iter().collect())
    } else {
        Ok(out)
    }
}

// =============================================================================
// 3. Appium `-ios predicate string` & `-ios class chain` Evaluators
// =============================================================================

/// Evaluates an iOS `NSPredicate` expression (e.g. `type == 'XCUIElementTypeButton' AND label CONTAINS 'Standard'`).
pub fn eval_ios_predicate(roots: &[TreeNode], predicate: &str) -> Result<Vec<ElementInfo>> {
    if predicate.len() > MAX_QUERY_LEN {
        return Err(AutomationError::invalid_input(format!(
            "iOS predicate exceeds {MAX_QUERY_LEN} byte limit"
        )));
    }
    let flat = FlatTree::from_roots(roots);
    let mut out = Vec::new();
    for idx in flat.all_indices() {
        if eval_predicate_node_depth(&flat, idx, predicate.trim(), 0)? {
            out.push(flat.nodes[idx].info.clone());
        }
    }
    Ok(out)
}

fn eval_predicate_node_depth(
    flat: &FlatTree<'_>,
    idx: usize,
    expr: &str,
    depth: usize,
) -> Result<bool> {
    if depth > MAX_QUERY_DEPTH {
        return Err(AutomationError::invalid_input(format!(
            "iOS predicate nesting exceeds maximum depth of {MAX_QUERY_DEPTH}"
        )));
    }
    let s = strip_outer_parens(expr.trim());
    if let Some((l, r)) = split_keyword_op(s, "OR") {
        return Ok(eval_predicate_node_depth(flat, idx, l, depth + 1)?
            || eval_predicate_node_depth(flat, idx, r, depth + 1)?);
    }
    if let Some((l, r)) = split_keyword_op(s, "AND") {
        return Ok(eval_predicate_node_depth(flat, idx, l, depth + 1)?
            && eval_predicate_node_depth(flat, idx, r, depth + 1)?);
    }
    if let Some(rest) = s
        .strip_prefix("NOT ")
        .or_else(|| s.strip_prefix("not "))
    {
        return Ok(!eval_predicate_node_depth(flat, idx, rest, depth + 1)?);
    }

    for kw in [
        "CONTAINS[cd]",
        "CONTAINS[c]",
        "CONTAINS",
        "BEGINSWITH[cd]",
        "BEGINSWITH[c]",
        "BEGINSWITH",
        "ENDSWITH[cd]",
        "ENDSWITH[c]",
        "ENDSWITH",
        "LIKE[cd]",
        "LIKE[c]",
        "LIKE",
        "==",
        "!=",
        "=",
    ] {
        let split = if kw.chars().all(|c| !c.is_ascii_alphabetic()) {
            split_binary_token(s, kw)
        } else {
            split_keyword_op(s, kw)
        };
        if let Some((lhs, rhs)) = split {
            let attr = lhs.trim().trim_start_matches('@');
            let want = unquote(rhs.trim());
            let mut got = flat.attr_value(idx, attr).unwrap_or_default();
            if attr.eq_ignore_ascii_case("type") {
                got = got.clone();
            }
            let want_norm = if attr.eq_ignore_ascii_case("type") {
                map_xcui_or_android_type(&want).to_owned()
            } else {
                want.clone()
            };
            let ci = kw.contains("[c") || kw.contains("[C");
            let g_cmp = if ci { got.to_lowercase() } else { got.clone() };
            let w_cmp = if ci {
                want_norm.to_lowercase()
            } else {
                want_norm.clone()
            };
            let matched = if kw.starts_with("CONTAINS") {
                g_cmp.contains(&w_cmp)
            } else if kw.starts_with("BEGINSWITH") {
                g_cmp.starts_with(&w_cmp)
            } else if kw.starts_with("ENDSWITH") {
                g_cmp.ends_with(&w_cmp)
            } else if kw.starts_with("LIKE") {
                let pat = w_cmp.trim_matches('*');
                g_cmp.contains(pat)
            } else if kw == "!=" {
                !bool_or_str_eq(&g_cmp, &w_cmp)
            } else {
                bool_or_str_eq(&g_cmp, &w_cmp)
            };
            return Ok(matched);
        }
    }

    Err(AutomationError::invalid_input(format!(
        "unsupported iOS predicate clause '{s}'"
    )))
}

fn bool_or_str_eq(got: &str, want: &str) -> bool {
    got == want
        || matches!(
            (got, want),
            ("true", "1" | "YES" | "yes") | ("false", "0" | "NO" | "no")
        )
}

fn split_class_chain_segments(raw: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0usize;
    let mut quote: Option<char> = None;
    let mut in_backtick = false;
    let mut bracket_depth = 0usize;
    for (idx, c) in raw.char_indices() {
        if let Some(q) = quote {
            if c == q {
                quote = None;
            }
        } else if in_backtick {
            if c == '`' {
                in_backtick = false;
            }
        } else {
            match c {
                '\'' | '"' => quote = Some(c),
                '`' => in_backtick = true,
                '[' => bracket_depth += 1,
                ']' => bracket_depth = bracket_depth.saturating_sub(1),
                '/' if bracket_depth == 0 => {
                    out.push(&raw[start..idx]);
                    start = idx + 1;
                }
                _ => {}
            }
        }
    }
    out.push(&raw[start..]);
    out
}

/// Evaluates an iOS Class Chain expression (e.g. ``**/XCUIElementTypeButton[`label == "Standard button"`][1]``).
pub fn eval_ios_class_chain(roots: &[TreeNode], chain: &str) -> Result<Vec<ElementInfo>> {
    if chain.len() > MAX_QUERY_LEN {
        return Err(AutomationError::invalid_input(format!(
            "iOS class chain exceeds {MAX_QUERY_LEN} byte limit"
        )));
    }
    let flat = FlatTree::from_roots(roots);
    let mut current: Vec<Option<usize>> = vec![None];
    let raw = chain.trim();
    if raw.is_empty() {
        return Err(AutomationError::invalid_input("empty iOS class chain"));
    }

    for segment in split_class_chain_segments(raw) {
        let seg = segment.trim();
        if seg.is_empty() {
            continue;
        }
        if seg == "**" {
            let mut desc = Vec::new();
            let mut seen = HashSet::new();
            for &ctx in &current {
                let mut tmp = Vec::new();
                match ctx {
                    None => tmp.extend(flat.all_indices()),
                    Some(id) => flat.descendants_inclusive(id, &mut tmp),
                }
                for id in tmp {
                    if seen.insert(id) {
                        desc.push(Some(id));
                    }
                }
            }
            // Mark descendant expansion by keeping a virtual marker via direct filtering on next step:
            current = desc;
            continue;
        }

        let (type_part, preds) = split_node_and_predicates(seg)?;
        let mut next = Vec::new();
        let mut seen = HashSet::new();
        let mut candidates = Vec::new();
        for &ctx in &current {
            match ctx {
                None => candidates.extend(flat.roots.iter().copied()),
                Some(id) => {
                    // Check both self (after `**`) and children.
                    candidates.push(id);
                    candidates.extend(flat.nodes[id].children.iter().copied());
                }
            }
        }
        let mut matched: Vec<usize> = candidates
            .into_iter()
            .filter(|id| seen.insert(*id) && matches_node_test(flat.nodes[*id].info, &type_part))
            .collect();

        for p in preds {
            let pt = p.trim();
            if pt.starts_with('`') && pt.ends_with('`') && pt.len() >= 2 {
                let inner = &pt[1..pt.len() - 1];
                let mut kept = Vec::new();
                for id in matched {
                    if eval_predicate_node_depth(&flat, id, inner, 0)? {
                        kept.push(id);
                    }
                }
                matched = kept;
            } else if let Ok(index) = pt.parse::<isize>() {
                let len = matched.len() as isize;
                let pos = if index > 0 { index - 1 } else { len + index };
                matched = if pos >= 0 && pos < len {
                    vec![matched[pos as usize]]
                } else {
                    Vec::new()
                };
            }
        }

        for id in matched {
            next.push(Some(id));
        }
        current = next;
    }

    Ok(current
        .into_iter()
        .flatten()
        .map(|i| flat.nodes[i].info.clone())
        .collect())
}

fn unquote(s: &str) -> String {
    if (s.starts_with('"') && s.ends_with('"') && s.len() >= 2)
        || (s.starts_with('\'') && s.ends_with('\'') && s.len() >= 2)
    {
        s[1..s.len() - 1].to_owned()
    } else {
        s.to_owned()
    }
}

fn map_xcui_or_android_type(raw: &str) -> &str {
    match raw {
        "XCUIElementTypeButton" | "android.widget.Button" => "Button",
        "XCUIElementTypeCheckBox" | "android.widget.CheckBox" => "CheckBox",
        "XCUIElementTypeSwitch" | "android.widget.Switch" => "ToggleSwitch",
        "XCUIElementTypeTextField" | "XCUIElementTypeTextView" | "android.widget.EditText" => {
            "TextBox"
        }
        "XCUIElementTypeStaticText" | "android.widget.TextView" => "TextBlock",
        "XCUIElementTypeSlider" | "android.widget.SeekBar" => "Slider",
        "XCUIElementTypeComboBox" | "android.widget.Spinner" => "ComboBox",
        "XCUIElementTypeTab" => "TabItem",
        "XCUIElementTypeWindow" => "MainWindow",
        other => other.rsplit('.').next().unwrap_or(other),
    }
}
