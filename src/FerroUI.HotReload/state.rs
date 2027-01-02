//! Conservative state transfer for named, unambiguous controls in one reload boundary.
use ferroui_base::{BoxedValue, FerroObject, Ref, StyledElement, TypeInfo, Vector, Visual};
use ferroui_controls::{
    primitives::{HeaderedContentControl, RangeBase, SelectingItemsControl, ToggleButton},
    ComboBox, ContentControl, Expander, NumericUpDown, ScrollViewer, SelectionMode, Slider,
    SplitView, TextBox, TreeView, TreeViewItem,
};
use ferroui_markup_xaml::FromXamlObject;
use std::collections::{BTreeMap, HashSet, VecDeque};
#[derive(Default)]
pub(crate) struct ViewState(BTreeMap<Vec<String>, Option<Entry>>, Option<String>);
struct Entry {
    source: std::rc::Rc<str>,
    original: ferroui_base::WeakRef<StyledElement>,
    name: String,
    kind: &'static TypeInfo,
    focused: bool,
    text: Option<TextState>,
    scroll: Option<Vector>,
    template_scroll: Option<Vector>,
    selection: Option<SelectionState>,
    tree_selection: Option<TreeSelectionState>,
    tree_expanded: Option<bool>,
    is_checked: Option<Option<bool>>,
    slider_value: Option<f64>,
    numeric_value: Option<Option<ferroui_base::utilities::Decimal>>,
    expander_expanded: Option<bool>,
    split_pane_open: Option<bool>,
    combo_drop_down_open: Option<bool>,
    custom: Vec<Box<dyn crate::CapturedControlState>>,
}
struct TextState {
    value: Option<String>,
    start: i32,
    end: i32,
    caret: i32,
}
enum SelectionItemKey {
    Value(Option<BoxedValue>),
    Control {
        type_info: &'static TypeInfo,
        label: Option<String>,
        index: usize,
        total: usize,
        all_types: Vec<Option<&'static TypeInfo>>,
    },
}
struct SelectionState {
    items: Vec<SelectionItemKey>,
    anchor: Option<SelectionItemKey>,
    mode: SelectionMode,
}
struct TreeSelectionState {
    mode: SelectionMode,
    selected_item: Option<SelectionItemKey>,
    selected_items: Vec<SelectionItemKey>,
}
fn has_runtime_property_write(
    object: &FerroObject,
    property: &'static ferroui_base::FerroProperty,
) -> bool {
    object.value_priority(property) == ferroui_base::data::BindingPriority::LocalValue
        || object.value_is_overridden(property)
}
fn unique_index(items: &[Option<BoxedValue>], value: &Option<BoxedValue>) -> Option<i32> {
    let mut matches = items.iter().enumerate().filter(|(_, item)| *item == value);
    let index = matches.next()?.0;
    if matches.next().is_some() {
        None
    } else {
        i32::try_from(index).ok()
    }
}
fn control_item_label(element: &Ref<StyledElement>) -> Option<String> {
    if let Some(name) = crate::identity::control_name(element) {
        if !name.is_empty() {
            return Some(name);
        }
    }
    if let Some(headered) = element.cast::<HeaderedContentControl>() {
        if let Some(s) = headered
            .header()
            .and_then(|v| v.downcast_ref::<String>().cloned())
        {
            return Some(s);
        }
    }
    if let Some(tvi) = element.cast::<TreeViewItem>() {
        if let Some(s) = tvi
            .header()
            .and_then(|v| v.downcast_ref::<String>().cloned())
        {
            return Some(s);
        }
    }
    if let Some(content) = element.cast::<ContentControl>() {
        if let Some(s) = content
            .content()
            .and_then(|v| v.downcast_ref::<String>().cloned())
        {
            return Some(s);
        }
    }
    None
}
fn item_element_type(item: &Option<BoxedValue>) -> Option<&'static TypeInfo> {
    item.as_ref()
        .and_then(Ref::<StyledElement>::from_xaml_object)
        .map(|el| el.get_type())
}
impl SelectionItemKey {
    fn capture(items: &[Option<BoxedValue>], target: &Option<BoxedValue>) -> Option<Self> {
        if let Some(boxed) = target {
            if let Some(el) = Ref::<StyledElement>::from_xaml_object(boxed) {
                let index = items.iter().position(|it| it == target)?;
                let type_info = el.get_type();
                let label = control_item_label(&el);
                if let Some(ref lbl) = label {
                    let count = items
                        .iter()
                        .filter(|it| {
                            it.as_ref()
                                .and_then(Ref::<StyledElement>::from_xaml_object)
                                .is_some_and(|other| {
                                    std::ptr::eq(other.get_type(), type_info)
                                        && control_item_label(&other).as_deref()
                                            == Some(lbl.as_str())
                                })
                        })
                        .count();
                    if count == 1 {
                        return Some(Self::Control {
                            type_info,
                            label,
                            index,
                            total: items.len(),
                            all_types: items.iter().map(item_element_type).collect(),
                        });
                    }
                }
                return Some(Self::Control {
                    type_info,
                    label: None,
                    index,
                    total: items.len(),
                    all_types: items.iter().map(item_element_type).collect(),
                });
            }
        }
        unique_index(items, target)?;
        Some(Self::Value(target.clone()))
    }

    fn resolve_index(&self, items: &[Option<BoxedValue>]) -> Option<i32> {
        match self {
            Self::Value(value) => unique_index(items, value),
            Self::Control {
                type_info,
                label,
                index,
                total,
                all_types,
            } => {
                if let Some(lbl) = label {
                    let mut matches = items.iter().enumerate().filter(|(_, it)| {
                        it.as_ref()
                            .and_then(Ref::<StyledElement>::from_xaml_object)
                            .is_some_and(|el| {
                                std::ptr::eq(el.get_type(), *type_info)
                                    && control_item_label(&el).as_deref() == Some(lbl.as_str())
                            })
                    });
                    let found = matches.next()?.0;
                    if matches.next().is_some() {
                        return None;
                    }
                    return i32::try_from(found).ok();
                }
                if items.len() == *total
                    && items.iter().zip(all_types).all(|(item, expected)| {
                        match (item_element_type(item), expected) {
                            (Some(a), Some(b)) => std::ptr::eq(a, *b),
                            (None, None) => true,
                            _ => false,
                        }
                    })
                    && *index < items.len()
                {
                    return i32::try_from(*index).ok();
                }
                None
            }
        }
    }
}
fn collect_tree_items(tree: &TreeView) -> Vec<Option<BoxedValue>> {
    let mut out = Vec::new();
    let mut visited = HashSet::new();
    let mut stack: Vec<Option<BoxedValue>> = tree.items_view().iter().collect();
    stack.reverse();
    while let Some(item) = stack.pop() {
        if let Some(ref boxed) = item {
            if let Some(tvi) = Ref::<TreeViewItem>::from_xaml_object(boxed) {
                let ptr = &*tvi as *const TreeViewItem as usize;
                if !visited.insert(ptr) {
                    continue;
                }
                let children: Vec<Option<BoxedValue>> = tvi.items_view().iter().collect();
                for child in children.into_iter().rev() {
                    stack.push(child);
                }
            }
        }
        out.push(item);
    }
    out
}
fn anonymous_scroll_viewer_offset_unchanged_unbound(before: &str, after: &str) -> bool {
    const X: &str = "http://schemas.microsoft.com/winfx/2006/xaml";
    let extract = |src: &str| -> Option<Option<String>> {
        let doc = roxmltree::Document::parse(src).ok()?;
        let mut found: Vec<Option<String>> = Vec::new();
        for node in doc.descendants().filter(|n| n.is_element()) {
            if node.tag_name().name() != "ScrollViewer" {
                continue;
            }
            let named = node.attribute("Name").is_some()
                || node.attribute((X, "Name")).is_some()
                || node.attribute((crate::KEY_NAMESPACE, "Key")).is_some();
            if !named {
                found.push(node.attribute("Offset").map(str::to_owned));
            }
        }
        if found.len() <= 1 {
            Some(found.into_iter().next().flatten())
        } else {
            None
        }
    };
    let (Some(old), Some(new)) = (extract(before), extract(after)) else {
        return false;
    };
    old == new && !new.as_deref().is_some_and(|value| value.starts_with('{'))
}
/// Finds the primary internal template `ScrollViewer` owned by `element` (for
/// controls such as `ListBox`, `TreeView`, `TextBox`, and `ComboBox` that host
/// a `ScrollViewer` inside their library `ControlTemplate`).
fn find_template_scroll_viewer(element: &Ref<StyledElement>) -> Option<Ref<ScrollViewer>> {
    if element.cast::<ScrollViewer>().is_some() {
        return None;
    }
    let visual = element.cast::<Visual>()?;
    let owner: Ref<FerroObject> = element.clone().upcast();
    let mut queue = VecDeque::new();
    for child in visual.visual_children().to_vec() {
        queue.push_back(child);
    }
    while let Some(node) = queue.pop_front() {
        if let Some(styled) = node.cast::<StyledElement>() {
            let belongs_to_owner = styled
                .templated_parent()
                .is_some_and(|parent| parent.ptr_eq(&owner));
            if !belongs_to_owner {
                continue;
            }
            if let Some(scroll) = styled.cast::<ScrollViewer>() {
                return Some(scroll);
            }
        }
        for child in node.visual_children().to_vec() {
            queue.push_back(child);
        }
    }
    None
}
impl SelectionState {
    fn capture(control: &SelectingItemsControl) -> Option<Self> {
        let model = control.selection();
        // A caller-owned model is durable application state, not UI state to copy.
        model.as_internal_selection_model()?;
        let items: Vec<_> = control.items_view().iter().collect();
        let selected: Vec<SelectionItemKey> = model
            .selected_items()
            .iter()
            .filter_map(|item| SelectionItemKey::capture(&items, &item))
            .collect();
        if selected.is_empty() {
            return None;
        }
        let anchor = usize::try_from(model.anchor_index())
            .ok()
            .and_then(|index| items.get(index))
            .and_then(|item| SelectionItemKey::capture(&items, item));
        Some(Self {
            items: selected,
            anchor,
            mode: control.selection_mode(),
        })
    }
    fn restore(
        &self,
        control: &SelectingItemsControl,
        before: &str,
        after: &str,
        old_name: &str,
        name: &str,
    ) {
        let model = control.selection();
        if model.as_internal_selection_model().is_none() || self.mode != control.selection_mode() {
            return;
        }
        let default_always_selected = self.mode.contains(SelectionMode::ALWAYS_SELECTED)
            && model.count() == 1
            && model.selected_index() == 0;
        if model.count() != 0 && !default_always_selected {
            return;
        }
        let properties = [
            SelectingItemsControl::selected_index_property().as_property(),
            SelectingItemsControl::selected_item_property().as_property(),
            SelectingItemsControl::selected_items_property().as_property(),
            SelectingItemsControl::selection_property().as_property(),
            SelectingItemsControl::selected_value_property().as_property(),
            SelectingItemsControl::selected_value_binding_property().as_property(),
        ];
        for property in properties {
            let allow_auto_set = default_always_selected
                && (std::ptr::eq(
                    property,
                    SelectingItemsControl::selected_index_property().as_property(),
                ) || std::ptr::eq(
                    property,
                    SelectingItemsControl::selected_item_property().as_property(),
                ) || std::ptr::eq(
                    property,
                    SelectingItemsControl::selected_value_property().as_property(),
                ));
            if control.has_local_value_binding(property)
                || (!allow_auto_set && control.is_set(property))
                || authored(after, name, property.name()).is_some()
                || !unchanged_unbound(before, after, old_name, name, property.name())
            {
                return;
            }
        }
        if let Some(combo) = control.to_ref().cast::<ComboBox>() {
            let text_prop = ComboBox::text_property();
            if combo.has_local_value_binding(text_prop)
                || authored(after, name, "Text").is_some()
                || !unchanged_unbound(before, after, old_name, name, "Text")
            {
                return;
            }
        }
        let items: Vec<_> = control.items_view().iter().collect();
        let indexes: Vec<_> = self
            .items
            .iter()
            .filter_map(|item| item.resolve_index(&items))
            .collect();
        if indexes.is_empty() {
            return;
        }
        struct EndBatch(std::rc::Rc<dyn ferroui_controls::selection::ISelectionModel>);
        impl Drop for EndBatch {
            fn drop(&mut self) {
                self.0.end_batch_update();
            }
        }
        model.begin_batch_update();
        let _batch = EndBatch(model.clone());
        if default_always_selected {
            model.clear();
        }
        for index in indexes {
            model.select(index);
        }
        if let Some(index) = self
            .anchor
            .as_ref()
            .and_then(|anchor| anchor.resolve_index(&items))
        {
            model.set_anchor_index(index);
        }
    }
}
impl TreeSelectionState {
    fn capture(tree: &TreeView) -> Option<Self> {
        let selected_item = tree.selected_item();
        let selected_items: Vec<Option<BoxedValue>> = tree.selected_items().to_vec();
        if selected_item.is_none() && selected_items.is_empty() {
            return None;
        }
        let items = collect_tree_items(tree);
        let captured_items: Vec<SelectionItemKey> = selected_items
            .iter()
            .filter_map(|item| SelectionItemKey::capture(&items, item))
            .collect();
        let captured_single = selected_item
            .and_then(|item| SelectionItemKey::capture(&items, &Some(item)));
        if captured_single.is_none() && captured_items.is_empty() {
            return None;
        }
        Some(Self {
            mode: tree.selection_mode(),
            selected_item: captured_single,
            selected_items: captured_items,
        })
    }
    fn restore(
        &self,
        tree: &TreeView,
        before: &str,
        after: &str,
        old_name: &str,
        name: &str,
    ) {
        let properties = [
            TreeView::selected_item_property().as_property(),
            TreeView::selected_items_property().as_property(),
        ];
        for property in properties {
            if tree.has_local_value_binding(property)
                || authored(after, name, property.name()).is_some()
                || !unchanged_unbound(before, after, old_name, name, property.name())
            {
                return;
            }
        }
        if tree.selection_mode() != self.mode
            || tree.selected_item().is_some()
            || !tree.selected_items().is_empty()
        {
            return;
        }
        let items = collect_tree_items(tree);
        if self.mode.contains(SelectionMode::MULTIPLE) || self.selected_items.len() > 1 {
            let list = tree.selected_items();
            for key in &self.selected_items {
                if let Some(idx) = key
                    .resolve_index(&items)
                    .and_then(|i| usize::try_from(i).ok())
                {
                    if let Some(item) = items.get(idx) {
                        list.add(item.clone());
                    }
                }
            }
            return;
        }
        if let Some(key) = self.selected_item.as_ref().or_else(|| self.selected_items.first()) {
            if let Some(idx) = key
                .resolve_index(&items)
                .and_then(|i| usize::try_from(i).ok())
            {
                if let Some(Some(item)) = items.get(idx) {
                    tree.set_selected_item(Some(item.clone()));
                }
            }
        }
    }
}
use crate::identity::authored;
pub(crate) fn unchanged_unbound(before: &str, after: &str, old_name: &str, name: &str, property: &str) -> bool {
    let old = authored(before, old_name, property);
    let new = authored(after, name, property);
    old == new && !new.as_deref().is_some_and(|value| value.starts_with('{'))
}
impl ViewState {
    #[cfg(test)]
    pub(crate) fn capture(root: Option<&BoxedValue>, source: &str) -> Self {
        Self::capture_with(root, source, &[])
    }
    #[cfg(test)]
    pub(crate) fn capture_with(
        root: Option<&BoxedValue>,
        source: &str,
        adapters: &[std::rc::Rc<dyn crate::ControlStateAdapter>],
    ) -> Self {
        Self::capture_document(root, None, source, adapters)
    }
    pub(crate) fn capture_document(
        root: Option<&BoxedValue>, uri: Option<&str>, source: &str,
        adapters: &[std::rc::Rc<dyn crate::ControlStateAdapter>],
    ) -> Self {
        let mut state = Self(BTreeMap::new(), uri.map(str::to_owned));
        for crate::state_scope::Control { identity, name, element, source } in root.map(|root| crate::state_scope::controls(root, uri, source)).unwrap_or_default() {
            let is_named = !name.is_empty();
            let entry = Entry {
                source,
                original: element.downgrade(),
                name,
                kind: element.get_type(),
                focused: is_named
                    && element
                        .cast::<ferroui_base::input::InputElement>()
                        .is_some_and(|input| input.is_focused()),
                text: is_named
                    .then(|| {
                        element.cast::<TextBox>().map(|text| TextState {
                            value: text.text(),
                            start: text.selection_start(),
                            end: text.selection_end(),
                            caret: text.caret_index(),
                        })
                    })
                    .flatten(),
                scroll: element.cast::<ScrollViewer>().and_then(|scroll| {
                    let offset = scroll.offset();
                    (offset != Vector::ZERO
                        || has_runtime_property_write(
                            scroll.upcast_ref(),
                            ScrollViewer::offset_property(),
                        ))
                    .then_some(offset)
                }),
                template_scroll: is_named
                    .then(|| {
                        find_template_scroll_viewer(&element).and_then(|sv| {
                            let offset = sv.offset();
                            (offset != Vector::ZERO
                                || has_runtime_property_write(
                                    sv.upcast_ref(),
                                    ScrollViewer::offset_property(),
                                ))
                            .then_some(offset)
                        })
                    })
                    .flatten(),
                selection: is_named
                    .then(|| {
                        element
                            .cast::<SelectingItemsControl>()
                            .and_then(|control| SelectionState::capture(&control))
                    })
                    .flatten(),
                tree_selection: is_named
                    .then(|| {
                        element
                            .cast::<TreeView>()
                            .and_then(|tree| TreeSelectionState::capture(&tree))
                    })
                    .flatten(),
                tree_expanded: is_named
                    .then(|| {
                        element.cast::<TreeViewItem>().and_then(|item| {
                            has_runtime_property_write(
                                item.upcast_ref(),
                                TreeViewItem::is_expanded_property(),
                            )
                            .then(|| item.is_expanded())
                        })
                    })
                    .flatten(),
                is_checked: is_named
                    .then(|| {
                        element.cast::<ToggleButton>().and_then(|btn| {
                            has_runtime_property_write(
                                btn.upcast_ref(),
                                ToggleButton::is_checked_property(),
                            )
                            .then(|| btn.is_checked())
                        })
                    })
                    .flatten(),
                slider_value: is_named
                    .then(|| {
                        element.cast::<Slider>().and_then(|slider| {
                            has_runtime_property_write(
                                slider.upcast_ref(),
                                RangeBase::value_property(),
                            )
                            .then(|| slider.value())
                        })
                    })
                    .flatten(),
                numeric_value: is_named
                    .then(|| {
                        element.cast::<NumericUpDown>().and_then(|nud| {
                            has_runtime_property_write(
                                nud.upcast_ref(),
                                NumericUpDown::value_property(),
                            )
                            .then(|| nud.value())
                        })
                    })
                    .flatten(),
                expander_expanded: is_named
                    .then(|| {
                        element.cast::<Expander>().and_then(|exp| {
                            has_runtime_property_write(
                                exp.upcast_ref(),
                                Expander::is_expanded_property(),
                            )
                            .then(|| exp.is_expanded())
                        })
                    })
                    .flatten(),
                split_pane_open: is_named
                    .then(|| {
                        element.cast::<SplitView>().and_then(|sv| {
                            has_runtime_property_write(
                                sv.upcast_ref(),
                                SplitView::is_pane_open_property(),
                            )
                            .then(|| sv.is_pane_open())
                        })
                    })
                    .flatten(),
                combo_drop_down_open: is_named
                    .then(|| {
                        element.cast::<ComboBox>().and_then(|cb| {
                            has_runtime_property_write(
                                cb.upcast_ref(),
                                ComboBox::is_drop_down_open_property(),
                            )
                            .then(|| cb.is_drop_down_open())
                        })
                    })
                    .flatten(),
                custom: if is_named {
                    adapters
                        .iter()
                        .filter_map(|adapter| adapter.capture(&element))
                        .collect()
                } else {
                    Vec::new()
                },
            };
            state
                .0
                .entry(identity)
                .and_modify(|entry| *entry = None)
                .or_insert(Some(entry));
        }
        state
    }
    pub(crate) fn restore(&self, root: &BoxedValue, _before: &str, after: &str) {
        let elements = crate::state_scope::controls(root, self.1.as_deref(), after);
        let has_new_focus = crate::state_scope::has_focus(root);
        let mut counts = BTreeMap::new();
        for record in &elements {
            *counts.entry(record.identity.clone()).or_insert(0) += 1;
        }
        let mut matched: Vec<(crate::state_scope::Control, &Entry)> = Vec::new();
        for control in elements {
            if counts.get(&control.identity) != Some(&1) {
                continue;
            }
            let Some(Some(entry)) = self.0.get(&control.identity) else {
                continue;
            };
            if entry
                .original
                .upgrade()
                .is_some_and(|original| original.ptr_eq(&control.element))
            {
                continue;
            }
            if !std::ptr::eq(entry.kind, control.element.get_type()) {
                continue;
            }
            matched.push((control, entry));
        }

        let mut needs_layout_refresh = false;

        // Pass 1: scalar state, direct ScrollViewer offsets, and TreeViewItem expansion
        // so expanded containers and template parts exist before selection & template scroll.
        for (control, entry) in &matched {
            let name = &control.name;
            let element = &control.element;
            let before = &*entry.source;
            let after = &*control.source;

            if let (Some(text), Some(saved)) = (element.cast::<TextBox>(), &entry.text) {
                if unchanged_unbound(before, after, &entry.name, name, "Text")
                    && !text.is_set(TextBox::text_property())
                    && !text.has_local_value_binding(TextBox::text_property())
                {
                    text.set_text(saved.value.as_deref());
                }
                // Caret and selection setters update each other. Admit the entire group
                // before writing any member, so neither authored changes (including
                // removal) nor a two-way binding on another member can be overwritten.
                let cursor_properties = [
                    TextBox::caret_index_property(),
                    TextBox::selection_start_property(),
                    TextBox::selection_end_property(),
                ];
                if text.text() == saved.value
                    && cursor_properties.iter().all(|property| {
                        !text.is_set(*property)
                            && !text.has_local_value_binding(property)
                            && unchanged_unbound(before, after, &entry.name, name, property.name())
                    })
                {
                    // Setting the caret collapses selection. Set it first, then restore
                    // the endpoints in their original order, including backwards ranges.
                    text.set_caret_index(saved.caret);
                    text.set_selection_start(saved.start);
                    text.set_selection_end(saved.end);
                }
            }
            if let (Some(scroll), Some(offset)) = (element.cast::<ScrollViewer>(), entry.scroll) {
                let authored_ok = if name.is_empty() {
                    anonymous_scroll_viewer_offset_unchanged_unbound(before, after)
                } else {
                    unchanged_unbound(before, after, &entry.name, name, "Offset")
                };
                let prop = ScrollViewer::offset_property();
                if scroll.get_local_value(prop).is_none()
                    && !scroll.has_local_value_binding(prop)
                    && authored_ok
                {
                    scroll.set_offset(offset);
                }
            }
            if let (Some(toggle), Some(checked)) = (element.cast::<ToggleButton>(), entry.is_checked)
            {
                let prop = ToggleButton::is_checked_property();
                if toggle.get_local_value(prop).is_none()
                    && !toggle.has_local_value_binding(prop)
                    && unchanged_unbound(before, after, &entry.name, name, "IsChecked")
                {
                    toggle.set_is_checked(checked);
                }
            }
            if let (Some(slider), Some(value)) = (element.cast::<Slider>(), entry.slider_value) {
                let prop = RangeBase::value_property();
                if slider.get_local_value(prop).is_none()
                    && !slider.has_local_value_binding(prop)
                    && unchanged_unbound(before, after, &entry.name, name, "Value")
                {
                    slider.set_value(prop, value);
                }
            }
            if let (Some(nud), Some(value)) = (element.cast::<NumericUpDown>(), entry.numeric_value)
            {
                let val_prop = NumericUpDown::value_property();
                let text_prop = NumericUpDown::text_property();
                if nud.get_local_value(val_prop).is_none()
                    && !nud.has_local_value_binding(val_prop)
                    && nud.get_local_value(text_prop).is_none()
                    && !nud.has_local_value_binding(text_prop)
                    && unchanged_unbound(before, after, &entry.name, name, "Value")
                    && unchanged_unbound(before, after, &entry.name, name, "Text")
                {
                    nud.set_value(val_prop, value);
                }
            }
            if let (Some(exp), Some(expanded)) =
                (element.cast::<Expander>(), entry.expander_expanded)
            {
                let prop = Expander::is_expanded_property();
                if exp.get_local_value(prop).is_none()
                    && !exp.has_local_value_binding(prop)
                    && unchanged_unbound(before, after, &entry.name, name, "IsExpanded")
                {
                    exp.set_is_expanded(expanded);
                    needs_layout_refresh = true;
                }
            }
            if let (Some(sv), Some(open)) = (element.cast::<SplitView>(), entry.split_pane_open) {
                let prop = SplitView::is_pane_open_property();
                if sv.get_local_value(prop).is_none()
                    && !sv.has_local_value_binding(prop)
                    && unchanged_unbound(before, after, &entry.name, name, "IsPaneOpen")
                {
                    sv.set_is_pane_open(open);
                }
            }
            if let (Some(item), Some(expanded)) =
                (element.cast::<TreeViewItem>(), entry.tree_expanded)
            {
                let prop = TreeViewItem::is_expanded_property();
                if item.get_local_value(prop).is_none()
                    && !item.has_local_value_binding(prop)
                    && unchanged_unbound(before, after, &entry.name, name, "IsExpanded")
                {
                    item.set_is_expanded(expanded);
                    needs_layout_refresh = true;
                }
            }
        }

        if needs_layout_refresh {
            if let Some(layout) = Ref::<ferroui_base::layout::Layoutable>::from_xaml_object(root) {
                layout.update_layout();
            }
        }

        // Pass 2: selection, template scroll, focus, dropdowns, and custom adapters.
        for (control, entry) in &matched {
            let name = &control.name;
            let element = &control.element;
            let before = &*entry.source;
            let after = &*control.source;

            if let (Some(selecting), Some(selection)) =
                (element.cast::<SelectingItemsControl>(), &entry.selection)
            {
                selection.restore(&selecting, before, after, &entry.name, name);
            }
            if let (Some(tree), Some(selection)) =
                (element.cast::<TreeView>(), &entry.tree_selection)
            {
                selection.restore(&tree, before, after, &entry.name, name);
            }
            if let Some(offset) = entry.template_scroll {
                if offset != Vector::ZERO {
                    if let Some(scroll) = find_template_scroll_viewer(element) {
                        let prop = ScrollViewer::offset_property();
                        if scroll.get_local_value(prop).is_none()
                            && !scroll.has_local_value_binding(prop)
                        {
                            scroll.set_offset(offset);
                        }
                    }
                }
            }
            if entry.focused && !has_new_focus {
                if let Some(input) = element.cast::<ferroui_base::input::InputElement>() {
                    input.focus();
                }
            }
            if let (Some(cb), Some(open)) = (element.cast::<ComboBox>(), entry.combo_drop_down_open)
            {
                let prop = ComboBox::is_drop_down_open_property();
                let text_prop = ComboBox::text_property();
                if cb.get_local_value(prop).is_none()
                    && !cb.has_local_value_binding(prop)
                    && !cb.has_local_value_binding(text_prop)
                    && unchanged_unbound(before, after, &entry.name, name, "IsDropDownOpen")
                    && unchanged_unbound(before, after, &entry.name, name, "Text")
                {
                    cb.set_is_drop_down_open(open);
                }
            }
            if !name.is_empty() {
                let context = crate::ControlStateRestoreContext {
                    control: element,
                    identity: &control.identity,
                    before,
                    after,
                    before_name: &entry.name,
                    name,
                };
                for custom in &entry.custom {
                    custom.restore(element, &context);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferroui_base::threading::Dispatcher;
    use ferroui_markup_xaml::RuntimeXamlLoaderDocument;
    const LIST_SOURCE: &str = r#"<ListBox xmlns="https://github.com/ferroui" Name="choices"/>"#;
    fn list(items: &[&str], multiple: bool) -> (BoxedValue, Ref<ferroui_controls::ListBox>) {
        ferroui_controls::register_types();
        let control = ferroui_controls::ListBox::new();
        control.set_name(Some("choices".into()));
        if multiple {
            control.set_selection_mode(SelectionMode::MULTIPLE);
        }
        for item in items {
            control
                .items()
                .add(Some(std::rc::Rc::new(item.to_string())));
        }
        (std::rc::Rc::new(control.clone()), control)
    }
    #[test]
    fn selection_follows_unique_items_across_reordering() {
        let _scope = Dispatcher::unit_test_scope();
        let (before, old) = list(&["a", "b", "c"], true);
        old.selection().select(0);
        old.selection().select(2);
        old.selection().set_anchor_index(2);
        let state = ViewState::capture(Some(&before), LIST_SOURCE);
        let (after, new) = list(&["c", "b", "a"], true);
        state.restore(&after, LIST_SOURCE, LIST_SOURCE);
        assert_eq!(new.selection().selected_indexes().to_vec(), vec![0, 2]);
        assert_eq!(new.selection().anchor_index(), 0);
    }
    #[test]
    fn ambiguous_or_removed_selected_items_are_not_restored_by_index() {
        let _scope = Dispatcher::unit_test_scope();
        let (before, old) = list(&["a", "b"], false);
        old.set_selected_index(1);
        let state = ViewState::capture(Some(&before), LIST_SOURCE);
        for items in [&["b", "b"][..], &["a", "c"][..]] {
            let (after, new) = list(items, false);
            state.restore(&after, LIST_SOURCE, LIST_SOURCE);
            assert_eq!(new.selected_index(), -1);
        }
    }
    #[test]
    fn authored_selection_and_removal_override_restored_selection() {
        let _scope = Dispatcher::unit_test_scope();
        let authored = LIST_SOURCE.replace("/>", " SelectedIndex=\"-1\"/>");
        for (before_source, after_source) in [
            (LIST_SOURCE, authored.as_str()),
            (authored.as_str(), LIST_SOURCE),
        ] {
            let (before, old) = list(&["a", "b"], false);
            old.set_selected_index(1);
            let state = ViewState::capture(Some(&before), before_source);
            let (after, new) = list(&["a", "b"], false);
            state.restore(&after, before_source, after_source);
            assert_eq!(new.selected_index(), -1);
        }
    }
    #[test]
    fn direct_two_way_selection_binding_is_never_written_by_restoration() {
        use ferroui_base::data::{BindingMode, IndexerBinding};
        let _scope = Dispatcher::unit_test_scope();
        let (before, old) = list(&["a", "b"], false);
        old.set_selected_index(1);
        let state = ViewState::capture(Some(&before), LIST_SOURCE);
        let (after, new) = list(&["a", "b"], false);
        let (_, model) = list(&["a", "b"], false);
        let property = SelectingItemsControl::selected_index_property().as_property();
        let binding = IndexerBinding::new(model.clone().upcast(), property, BindingMode::TwoWay);
        let expression = new.bind_binding(property, &binding);
        assert!(new.has_local_value_binding(property));
        state.restore(&after, LIST_SOURCE, LIST_SOURCE);
        assert_eq!(new.selected_index(), -1);
        assert_eq!(model.selected_index(), -1);
        new.set_selected_index(1);
        assert_eq!(model.selected_index(), 1);
        expression.dispose();
        assert!(!new.has_local_value_binding(property));
    }
    fn source(attributes: &str) -> String {
        format!(
            r#"<TextBox xmlns="https://github.com/ferroui"
          xmlns:hr="https://github.com/ferroui/hot-reload"
          xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006"
          mc:Ignorable="hr" hr:Key="draft" {attributes}/ >"#
        )
        .replace("/ >", "/>")
    }
    fn load(source: &str) -> (BoxedValue, Ref<TextBox>) {
        ferroui_controls::register_types();
        ferroui_markup_xaml::register_types();
        let root = ferroui_markup_xaml_loader::FerroRuntimeXamlLoader::load_document(
            RuntimeXamlLoaderDocument::with_base_uri(None, source),
            None,
        )
        .unwrap();
        let control = Ref::<TextBox>::from_xaml_object(&root).unwrap();
        (root, control)
    }
    #[test]
    fn initial_development_keys_require_literals() {
        let _scope = Dispatcher::unit_test_scope();
        ferroui_controls::register_types(); ferroui_markup_xaml::register_types();
        for key in ["", "{Binding Text}"] {
            let source = source("").replace("hr:Key=\"draft\"", &format!("hr:Key=\"{key}\""));
            let result = ferroui_markup_xaml_loader::FerroRuntimeXamlLoader::load_document(
                RuntimeXamlLoaderDocument::new(&source), None);
            assert!(result.is_err(), "key {key:?} must fail before population");
        }
    }
    #[test]
    fn duplicate_unnamed_keys_are_ambiguous_without_duplicate_public_names() {
        let _scope = Dispatcher::unit_test_scope();
        ferroui_controls::register_types(); ferroui_markup_xaml::register_types();
        let source = r#"<StackPanel xmlns="https://github.com/ferroui" xmlns:hr="https://github.com/ferroui/hot-reload"><TextBox hr:Key="same"/><TextBox hr:Key="same"/></StackPanel>"#;
        let load = || {
            let value = ferroui_markup_xaml_loader::FerroRuntimeXamlLoader::load_document(RuntimeXamlLoaderDocument::new(source), None).unwrap();
            let panel = Ref::<ferroui_controls::StackPanel>::from_xaml_object(&value).unwrap();
            (value, panel.children().to_vec().iter().map(|control| control.cast::<TextBox>().unwrap()).collect::<Vec<_>>())
        };
        let (old, controls) = load();
        controls[0].set_text(Some("left")); controls[1].set_text(Some("right"));
        let state = ViewState::capture(Some(&old), source);
        let (new, controls) = load(); state.restore(&new, source, source);
        assert!(controls.iter().all(|control| control.name().is_none() && control.text().is_none()));
    }
    #[test]
    fn development_key_precedes_an_application_assigned_name() {
        let _scope = Dispatcher::unit_test_scope();
        let source = source("").replace("hr:Key=\"draft\"", "hr:Key=\"{}draft\"");
        let (before, old) = load(&source);
        old.set_name(Some("application-old".into())); old.set_text(Some("draft"));
        let state = ViewState::capture(Some(&before), &source);
        let (after, new) = load(&source);
        new.set_name(Some("application-new".into()));
        state.restore(&after, &source, &source);
        assert_eq!(new.text().as_deref(), Some("draft"));
        assert_eq!(new.name().as_deref(), Some("application-new"));
    }
    #[test]
    fn unnamed_development_key_restores_text_and_selection() {
        let _scope = Dispatcher::unit_test_scope();
        let source = source("");
        let (before, old) = load(&source);
        assert!(old.name().is_none(), "development keys must not become public names");
        old.set_text(Some("draft text"));
        old.set_selection_start(2);
        old.set_selection_end(5);
        let state = ViewState::capture(Some(&before), &source);
        let (after, new) = load(&source);
        state.restore(&after, &source, &source);
        assert_eq!(new.text().as_deref(), Some("draft text"));
        assert_eq!((new.selection_start(), new.selection_end()), (2, 5));
    }
    #[test]
    fn selection_restores_its_active_caret_end() {
        let _scope = Dispatcher::unit_test_scope();
        let source = source("");
        for (start, end, caret) in [(2, 5, 5), (5, 2, 2), (2, 5, 2), (4, 4, 4)] {
            let (before, old) = load(&source);
            old.set_text(Some("draft text"));
            old.set_caret_index(caret);
            old.set_selection_start(start);
            old.set_selection_end(end);
            let state = ViewState::capture(Some(&before), &source);
            let (after, new) = load(&source);
            state.restore(&after, &source, &source);
            assert_eq!(
                (new.selection_start(), new.selection_end(), new.caret_index()),
                (start, end, caret),
            );
        }
    }
    #[test]
    fn removed_authored_caret_does_not_restore_old_selection() {
        let _scope = Dispatcher::unit_test_scope();
        let before_source = source(r#"CaretIndex="4""#);
        let after_source = source("");
        let (before, old) = load(&before_source);
        old.set_text(Some("draft text"));
        old.set_caret_index(5);
        old.set_selection_start(2);
        old.set_selection_end(5);
        let state = ViewState::capture(Some(&before), &before_source);
        let (after, new) = load(&after_source);
        state.restore(&after, &before_source, &after_source);
        assert_eq!(new.text().as_deref(), Some("draft text"));
        assert_eq!(
            (new.selection_start(), new.selection_end(), new.caret_index()),
            (0, 0, 0),
        );
    }
    #[test]
    fn cursor_restoration_never_writes_through_any_two_way_cursor_binding() {
        use ferroui_base::data::{BindingMode, IndexerBinding};
        let _scope = Dispatcher::unit_test_scope();
        let source = source("");
        let (before, old) = load(&source);
        old.set_text(Some("draft text"));
        old.set_caret_index(5);
        old.set_selection_start(2);
        old.set_selection_end(5);
        let state = ViewState::capture(Some(&before), &source);
        for property in [
            TextBox::caret_index_property(),
            TextBox::selection_start_property(),
            TextBox::selection_end_property(),
        ] {
            let (after, new) = load(&source);
            new.set_text(Some("draft text"));
            let model = TextBox::new();
            model.set_text(Some("draft text"));
            model.set_caret_index(1);
            let binding = IndexerBinding::new(
                model.clone().upcast(),
                TextBox::caret_index_property().as_property(),
                BindingMode::TwoWay,
            );
            let expression = new.bind_binding(property.as_property(), &binding);
            let expected = (new.caret_index(), new.selection_start(), new.selection_end());
            state.restore(&after, &source, &source);
            assert_eq!(
                (new.caret_index(), new.selection_start(), new.selection_end()),
                expected,
                "restoration must leave the whole bound cursor group intact",
            );
            assert_eq!(model.caret_index(), 1, "restoration wrote into the model");
            new.set_value(property, 3);
            assert_eq!(model.caret_index(), 3, "the original binding must remain active");
            expression.dispose();
        }
    }
    #[test]
    fn authored_changes_and_removals_take_precedence() {
        let _scope = Dispatcher::unit_test_scope();
        let old_source = source(r#"Text="initial""#);
        let (before, old) = load(&old_source);
        old.set_text(Some("user edit"));
        let state = ViewState::capture(Some(&before), &old_source);
        for attributes in [r#"Text="new markup""#, ""] {
            let new_source = source(attributes);
            let (after, new) = load(&new_source);
            let authored = new.text();
            state.restore(&after, &old_source, &new_source);
            assert_eq!(new.text(), authored);
        }
    }
    #[test]
    fn authored_values_follow_development_keys_when_names_are_exchanged() {
        use ferroui_controls::StackPanel;
        let _scope = Dispatcher::unit_test_scope();
        ferroui_controls::register_types();
        ferroui_markup_xaml::register_types();
        let before_source = r#"<StackPanel xmlns="https://github.com/ferroui"
            xmlns:hr="https://github.com/ferroui/hot-reload"
            xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" mc:Ignorable="hr">
            <TextBox Name="a" hr:Key="left" Text="initial"/>
            <TextBox Name="b" hr:Key="right"/>
        </StackPanel>"#;
        let after_source = before_source
            .replace(r#"Name="a" hr:Key="left" Text="initial""#, r#"Name="b" hr:Key="left""#)
            .replace(r#"Name="b" hr:Key="right""#, r#"Name="a" hr:Key="right""#);
        assert_eq!(
            crate::DocumentContract::parse(before_source).unwrap(),
            crate::DocumentContract::parse(&after_source).unwrap(),
        );
        let load_pair = |source: &str| {
            let prepared = crate::identity::runtime_source(source).unwrap();
            let value = ferroui_markup_xaml_loader::FerroRuntimeXamlLoader::load_document(
                RuntimeXamlLoaderDocument::new(&prepared), None,
            ).unwrap();
            let panel = Ref::<StackPanel>::from_xaml_object(&value).unwrap();
            let first = panel.children().to_vec()[0].cast::<TextBox>().unwrap();
            (value, first)
        };
        let (before, old) = load_pair(before_source);
        old.set_text(Some("stale input"));
        let state = ViewState::capture(Some(&before), before_source);
        let (after, new) = load_pair(&after_source);
        state.restore(&after, before_source, &after_source);
        assert_eq!(new.text(), None, "removed authored Text belongs to the stable key, not the old name");
    }
    #[test]
    fn restoration_does_not_write_through_two_way_binding() {
        let _scope = Dispatcher::unit_test_scope();
        let old_source = source("");
        let (before, old) = load(&old_source);
        old.set_text(Some("stale UI"));
        let state = ViewState::capture(Some(&before), &old_source);
        let new_source = source(r#"Text="{Binding Text, Mode=TwoWay}""#);
        let (after, new) = load(&new_source);
        let model = TextBox::new();
        model.set_text(Some("model"));
        new.set_data_context(Some(std::rc::Rc::new(model.clone())));
        state.restore(&after, &old_source, &new_source);
        assert_eq!(model.text().as_deref(), Some("model"));
        assert_eq!(new.text().as_deref(), Some("model"));
        new.set_text(Some("fresh edit"));
        assert_eq!(model.text().as_deref(), Some("fresh edit"));
    }
    #[test]
    fn identical_names_in_distinct_named_scopes_do_not_cross() {
        use ferroui_base::controls::{NameScope, NameScopeRef};
        use ferroui_controls::StackPanel;
        let _scope = Dispatcher::unit_test_scope();
        fn tree(reverse: bool) -> (BoxedValue, Ref<TextBox>, Ref<TextBox>) {
            let root = StackPanel::new();
            let mut texts = Vec::new();
            let mut panels = Vec::new();
            for name in ["left", "right"] {
                let panel = StackPanel::new();
                panel.set_name(Some(name.into()));
                NameScope::set_name_scope(
                    &panel,
                    Some(NameScopeRef(std::rc::Rc::new(NameScope::new()))),
                );
                let text = TextBox::new();
                text.set_name(Some("edit".into()));
                panel
                    .children()
                    .add(text.clone().upcast::<ferroui_controls::Control>());
                texts.push(text);
                panels.push(panel);
            }
            if reverse {
                panels.reverse();
            }
            for panel in panels {
                root.children()
                    .add(panel.upcast::<ferroui_controls::Control>());
            }
            (std::rc::Rc::new(root), texts[0].clone(), texts[1].clone())
        }
        let source = r#"<StackPanel><StackPanel Name="left"><TextBox Name="edit"/></StackPanel><StackPanel Name="right"><TextBox Name="edit"/></StackPanel></StackPanel>"#;
        let (before, left, right) = tree(false);
        left.set_text(Some("left draft"));
        right.set_text(Some("right draft"));
        let state = ViewState::capture(Some(&before), source);
        let (after, left, right) = tree(true);
        state.restore(&after, source, source);
        assert_eq!(left.text().as_deref(), Some("left draft"));
        assert_eq!(right.text().as_deref(), Some("right draft"));
    }
}
