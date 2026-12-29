use crate::input::{
    FocusHelpers, FocusManager, InputElement, KeyboardNavigation, KeyboardNavigationMode,
};
use crate::Ref;

type Element = Ref<InputElement>;

/// The children of an element a walk went into, and the one of them it is at (their number for none of them).
struct Level {
    parent: Element,
    children: Vec<Element>,
    at: usize,
}

/// A walk through the elements of a group, forwards or backwards. It keeps the children of the elements on the way
/// down to where it is, so that a step to the next sibling does not read all children of the parent once more to
/// find its place among them: a walk over a panel would cost the square of the number of its children.
#[derive(Default)]
pub(crate) struct TreeWalk {
    levels: Vec<Level>,
}

impl TreeWalk {
    /// The children `e` is one of. They are read when the walk did not come down through them: at its start, and
    /// after a focus scope went straight to the element that has its focus.
    fn level_of(&mut self, e: &Element) -> Option<&mut Level> {
        let parent = TabNavigation::get_parent(e)?;
        match self.levels.iter().rposition(|level| level.parent == parent) {
            Some(found) => self.levels.truncate(found + 1),
            None => {
                let children = FocusHelpers::get_input_element_children(&parent);
                self.levels.push(Level { parent, children, at: 0 });
            }
        }
        let level = self.levels.last_mut()?;
        if level.children.get(level.at) != Some(e) {
            level.at = level.children.iter().position(|child| child == e).unwrap_or(level.children.len());
        }
        Some(level)
    }

    /// Goes to the child of `e` that `find` gives the place of, or to the element that has the focus of the scope `e`.
    fn child(&mut self, e: &Element, find: fn(&[Element]) -> Option<usize>) -> Option<Element> {
        if let Some(focused_element) = TabNavigation::focused_element(e) {
            return Some(focused_element);
        }
        if !TabNavigation::is_visible_and_enabled(e) {
            return None;
        }
        let children = FocusHelpers::get_input_element_children(e);
        let at = find(&children)?;
        let child = children[at].clone();
        self.levels.push(Level { parent: e.clone(), children, at });
        Some(child)
    }

    /// The first visible child of `e`.
    fn first_child(&mut self, e: &Element) -> Option<Element> {
        self.child(e, |children| children.iter().position(|child| TabNavigation::is_visible_and_enabled(child)))
    }

    /// The last visible child of `e`.
    fn last_child(&mut self, e: &Element) -> Option<Element> {
        self.child(e, |children| children.iter().rposition(|child| TabNavigation::is_visible_and_enabled(child)))
    }

    /// The last element inside `container`, or the first group on the way down to it.
    fn last_in_tree(&mut self, container: &Element) -> Element {
        let mut result = container.clone();
        while let Some(last) = self.last_child(&result) {
            result = last;
            if TabNavigation::is_group(&result) {
                break;
            }
        }
        result
    }

    /// The element after `e` in the tree below `container`. What is inside a group is not visited.
    pub(crate) fn next(&mut self, e: &Element, container: &Element) -> Option<Element> {
        if e == container || !TabNavigation::is_group(e) {
            let first = self.first_child(e);
            if first.is_some() || e == container {
                return first;
            }
        }

        let mut current = e.clone();
        loop {
            if let Some(level) = self.level_of(&current) {
                if let Some(sibling) = level.children.get(level.at + 1) {
                    level.at += 1;
                    return Some(sibling.clone());
                }
            }
            current = TabNavigation::get_parent(&current).filter(|parent| parent != container)?;
        }
    }

    /// The element before `e` in the tree below `container`, or the parent of `e` when nothing is before it.
    pub(crate) fn previous(&mut self, e: &Element, container: &Element) -> Option<Element> {
        if e == container {
            return None;
        }

        let level = self.level_of(e)?;
        match level.children[..level.at].iter().rposition(|child| TabNavigation::is_visible_and_enabled(child)) {
            Some(before) => {
                level.at = before;
                let sibling = level.children[before].clone();
                Some(if TabNavigation::is_group(&sibling) { sibling } else { self.last_in_tree(&sibling) })
            }
            None => Some(level.parent.clone()),
        }
    }
}

/// The implementation for default tab navigation.
pub(crate) struct TabNavigation;

impl TabNavigation {
    /// Gets the next control in the specified tab direction, starting the
    /// search in the group that contains `e`.
    pub fn get_next_tab(e: &Element, go_down_only: bool) -> Option<Element> {
        Self::get_next_tab_in(Some(e), &Self::get_group_parent(e), go_down_only)
    }

    pub fn get_next_tab_in(e: Option<&Element>, container: &Element, go_down_only: bool) -> Option<Element> {
        let tabbing_type = Self::get_key_navigation_mode(container);

        match e {
            None => {
                if Self::is_tab_stop(container) {
                    return Some(container.clone());
                }

                // Using ActiveElement if set
                if let Some(active_element) = Self::get_active_element(container) {
                    return Self::get_next_tab_in(None, &active_element, true);
                }
            }
            Some(e) => {
                if (tabbing_type == KeyboardNavigationMode::Once || tabbing_type == KeyboardNavigationMode::None)
                    && container != e
                {
                    if go_down_only {
                        return None;
                    }
                    let parent_container = Self::get_group_parent(container);
                    return Self::get_next_tab_in(Some(container), &parent_container, go_down_only);
                }
            }
        }

        // All groups
        let mut loop_start_element: Option<Element> = None;
        let mut next_tab_element = e.cloned();
        let mut current_tabbing_type = tabbing_type;

        // Search down inside the container
        let mut walk = TreeWalk::default();
        loop {
            next_tab_element =
                Self::get_next_tab_in_group(&mut walk, next_tab_element.as_ref(), container, current_tabbing_type);
            let Some(next) = &next_tab_element else { break };

            // Avoid the endless loop here for Cycle groups
            if loop_start_element.as_ref() == Some(next) {
                break;
            }
            if loop_start_element.is_none() {
                loop_start_element = Some(next.clone());
            }

            if let Some(first_tab_element_inside) = Self::get_next_tab_in(None, next, true) {
                return Some(first_tab_element_inside);
            }

            // If we want to continue searching inside the Once groups, we
            // should change the navigation mode
            if current_tabbing_type == KeyboardNavigationMode::Once {
                current_tabbing_type = KeyboardNavigationMode::Contained;
            }
        }

        // If there is no next element in the group (next_tab_element is
        // none), search up in the tree if allowed.
        if !go_down_only
            && current_tabbing_type != KeyboardNavigationMode::Contained
            && Self::get_parent(container).is_some()
        {
            return Self::get_next_tab_in(Some(container), &Self::get_group_parent(container), false);
        }

        None
    }

    pub fn get_next_tab_outside(e: &Element) -> Option<Element> {
        let last = TreeWalk::default().last_in_tree(e);
        Self::get_next_tab(&last, false)
    }

    pub fn get_prev_tab(e: Option<&Element>, container: Option<&Element>, go_down_only: bool) -> Option<Element> {
        let container = match container {
            Some(container) => container.clone(),
            None => Self::get_group_parent(e.expect("Either 'e' or 'container' must be non-null.")),
        };
        let container = &container;

        let tabbing_type = Self::get_key_navigation_mode(container);

        match e {
            None => {
                // Using ActiveElement if set
                if let Some(active_element) = Self::get_active_element(container) {
                    return Self::get_prev_tab(None, Some(&active_element), true);
                }

                // If we Shift+Tab on a container with
                // KeyboardNavigationMode=Once, and ActiveElement is null then
                // we want to go to the first item (not last) within the
                // container
                if tabbing_type == KeyboardNavigationMode::Once {
                    return match Self::get_first_tab_in_group(container) {
                        None => {
                            if Self::is_tab_stop(container) {
                                return Some(container.clone());
                            }
                            if go_down_only {
                                return None;
                            }
                            Self::get_prev_tab(Some(container), None, false)
                        }
                        Some(first_tab_element) => Self::get_prev_tab(None, Some(&first_tab_element), true),
                    };
                }
            }
            Some(e) => {
                if tabbing_type == KeyboardNavigationMode::Once || tabbing_type == KeyboardNavigationMode::None {
                    if go_down_only || container == e {
                        return None;
                    }

                    // FocusedElement should not be e otherwise we will
                    // delegate focus to the same element
                    if Self::is_tab_stop(container) {
                        return Some(container.clone());
                    }

                    return Self::get_prev_tab(Some(container), None, false);
                }
            }
        }

        // All groups (except Once) - continue
        let mut loop_start_element: Option<Element> = None;
        let mut next_tab_element = e.cloned();

        // Look for element with the same TabIndex before the current element
        let mut walk = TreeWalk::default();
        loop {
            next_tab_element =
                Self::get_prev_tab_in_group(&mut walk, next_tab_element.as_ref(), container, tabbing_type);
            let Some(next) = &next_tab_element else { break };

            if next == container && tabbing_type == KeyboardNavigationMode::Local {
                break;
            }

            // At this point next is TabStop or TabGroup. In case it is a
            // TabStop only return the element
            if Self::is_tab_stop(next) && !Self::is_group(next) {
                return Some(next.clone());
            }

            // Avoid the endless loop here
            if loop_start_element.as_ref() == Some(next) {
                break;
            }
            if loop_start_element.is_none() {
                loop_start_element = Some(next.clone());
            }

            // At this point next is TabGroup
            if let Some(last_tab_element_inside) = Self::get_prev_tab(None, Some(next), true) {
                return Some(last_tab_element_inside);
            }
        }

        if tabbing_type == KeyboardNavigationMode::Contained {
            return None;
        }

        if e != Some(container) && Self::is_tab_stop(container) {
            return Some(container.clone());
        }

        // If end of the subtree is reached or there no other elements above
        if !go_down_only && Self::get_parent(container).is_some() {
            return Self::get_prev_tab(Some(container), None, false);
        }

        None
    }

    pub fn get_prev_tab_outside(e: &Element) -> Option<Element> {
        let first = TreeWalk::default().first_child(e)?;
        Self::get_prev_tab(Some(&first), None, false)
    }

    fn focused_element(e: &Element) -> Option<Element> {
        // Focus delegation is enabled only if keyboard focus is outside the
        // container
        if !e.is_keyboard_focus_within() && e.is_focus_scope() && Self::is_visible_and_enabled(e) {
            let focus_manager = FocusManager::get_focus_manager(e);
            let focused_element = focus_manager.and_then(|m| m.get_focused_element_in_scope(e));

            if let Some(focused_element) = focused_element {
                // Verify if focused_element is a visible, enabled visual descendant of e and not itself a nested focus scope
                // FerroLean: tabNavigation_focused_element_dead_branch
                if !Self::is_focus_scope(&focused_element)
                    && focused_element != *e
                    && focused_element.is_effectively_visible()
                    && focused_element.is_effectively_enabled()
                    && e.is_visual_ancestor_of(&focused_element)
                {
                    return Some(focused_element);
                }
            }
        }

        None
    }

    pub(crate) fn get_first_tab_in_group(container: &Element) -> Option<Element> {
        let mut first_tab_element: Option<Element> = None;
        let mut min_index_first_tab = i32::MIN;

        let mut walk = TreeWalk::default();
        let mut curr_element = container.clone();
        while let Some(next) = walk.next(&curr_element, container) {
            curr_element = next;
            if Self::is_tab_stop_or_group(&curr_element) {
                let curr_priority = KeyboardNavigation::get_tab_index(&curr_element);

                if curr_priority < min_index_first_tab || first_tab_element.is_none() {
                    min_index_first_tab = curr_priority;
                    first_tab_element = Some(curr_element.clone());
                }
            }
        }

        first_tab_element
    }

    fn get_last_tab_in_group(container: &Element) -> Option<Element> {
        let mut last_tab_element: Option<Element> = None;
        let mut max_index_first_tab = i32::MAX;
        let mut walk = TreeWalk::default();
        let mut curr_element = Some(walk.last_in_tree(container));

        while let Some(curr) = curr_element {
            if curr == *container {
                break;
            }

            if Self::is_tab_stop_or_group(&curr) {
                let curr_priority = KeyboardNavigation::get_tab_index(&curr);

                if curr_priority > max_index_first_tab || last_tab_element.is_none() {
                    max_index_first_tab = curr_priority;
                    last_tab_element = Some(curr.clone());
                }
            }

            curr_element = walk.previous(&curr, container);
        }

        last_tab_element
    }

    fn get_next_tab_in_group(
        walk: &mut TreeWalk,
        e: Option<&Element>,
        container: &Element,
        tabbing_type: KeyboardNavigationMode,
    ) -> Option<Element> {
        // None groups: Tab navigation is not supported
        if tabbing_type == KeyboardNavigationMode::None {
            return None;
        }

        // e == null or e == container -> return the first TabStopOrGroup
        let e = match e {
            Some(e) if e != container => e,
            _ => return Self::get_first_tab_in_group(container),
        };

        if tabbing_type == KeyboardNavigationMode::Once {
            return None;
        }

        Self::get_next_tab_with_same_index(walk, e, container)
            .or_else(|| Self::get_next_tab_with_next_index(e, container, tabbing_type))
    }

    fn get_next_tab_with_same_index(walk: &mut TreeWalk, e: &Element, container: &Element) -> Option<Element> {
        let element_tab_priority = KeyboardNavigation::get_tab_index(e);
        let mut curr_element = e.clone();

        while let Some(next) = walk.next(&curr_element, container) {
            curr_element = next;
            if Self::is_tab_stop_or_group(&curr_element)
                && KeyboardNavigation::get_tab_index(&curr_element) == element_tab_priority
            {
                return Some(curr_element);
            }
        }

        None
    }

    fn get_next_tab_with_next_index(
        e: &Element,
        container: &Element,
        tabbing_type: KeyboardNavigationMode,
    ) -> Option<Element> {
        // Find the next min index in the tree: min (index > currentTabIndex)
        let mut next_tab_element: Option<Element> = None;
        let mut first_tab_element: Option<Element> = None;
        let mut min_index_first_tab = i32::MIN;
        let mut min_index = i32::MIN;
        let element_tab_priority = KeyboardNavigation::get_tab_index(e);

        let mut walk = TreeWalk::default();
        let mut curr_element = container.clone();
        while let Some(next) = walk.next(&curr_element, container) {
            curr_element = next;
            if Self::is_tab_stop_or_group(&curr_element) {
                let curr_priority = KeyboardNavigation::get_tab_index(&curr_element);

                if curr_priority > element_tab_priority && (curr_priority < min_index || next_tab_element.is_none()) {
                    min_index = curr_priority;
                    next_tab_element = Some(curr_element.clone());
                }

                if curr_priority < min_index_first_tab || first_tab_element.is_none() {
                    min_index_first_tab = curr_priority;
                    first_tab_element = Some(curr_element.clone());
                }
            }
        }

        // Cycle groups: if not found - return first element
        if tabbing_type == KeyboardNavigationMode::Cycle && next_tab_element.is_none() {
            next_tab_element = first_tab_element;
        }

        next_tab_element
    }

    fn get_prev_tab_in_group(
        walk: &mut TreeWalk,
        e: Option<&Element>,
        container: &Element,
        tabbing_type: KeyboardNavigationMode,
    ) -> Option<Element> {
        // None groups: Tab navigation is not supported
        if tabbing_type == KeyboardNavigationMode::None {
            return None;
        }

        // Search the last index inside the group
        let Some(e) = e else { return Self::get_last_tab_in_group(container) };

        if tabbing_type == KeyboardNavigationMode::Once {
            return None;
        }

        if e == container {
            return None;
        }

        Self::get_prev_tab_with_same_index(walk, e, container)
            .or_else(|| Self::get_prev_tab_with_prev_index(e, container, tabbing_type))
    }

    fn get_prev_tab_with_same_index(walk: &mut TreeWalk, e: &Element, container: &Element) -> Option<Element> {
        let element_tab_priority = KeyboardNavigation::get_tab_index(e);
        let mut curr_element = walk.previous(e, container);

        while let Some(curr) = curr_element {
            if Self::is_tab_stop_or_group(&curr)
                && KeyboardNavigation::get_tab_index(&curr) == element_tab_priority
                && curr != *container
            {
                return Some(curr);
            }

            curr_element = walk.previous(&curr, container);
        }

        None
    }

    fn get_prev_tab_with_prev_index(
        e: &Element,
        container: &Element,
        tabbing_type: KeyboardNavigationMode,
    ) -> Option<Element> {
        // Find the next max index in the tree: max (index < currentTabIndex)
        let mut last_tab_element: Option<Element> = None;
        let mut next_tab_element: Option<Element> = None;
        let element_tab_priority = KeyboardNavigation::get_tab_index(e);
        let mut max_index_first_tab = i32::MAX;
        let mut max_index = i32::MAX;
        let mut walk = TreeWalk::default();
        let mut curr_element = Some(walk.last_in_tree(container));

        while let Some(curr) = curr_element {
            if Self::is_tab_stop_or_group(&curr) && curr != *container {
                let curr_priority = KeyboardNavigation::get_tab_index(&curr);

                if curr_priority < element_tab_priority && (curr_priority > max_index || next_tab_element.is_none()) {
                    max_index = curr_priority;
                    next_tab_element = Some(curr.clone());
                }

                if curr_priority > max_index_first_tab || last_tab_element.is_none() {
                    max_index_first_tab = curr_priority;
                    last_tab_element = Some(curr.clone());
                }
            }

            curr_element = walk.previous(&curr, container);
        }

        // Cycle groups: if not found - return first element
        if tabbing_type == KeyboardNavigationMode::Cycle && next_tab_element.is_none() {
            next_tab_element = last_tab_element;
        }

        next_tab_element
    }

    fn get_active_element(e: &Element) -> Option<Element> {
        e.get_value(KeyboardNavigation::tab_once_active_element_property())
    }

    fn get_group_parent(element: &Element) -> Element {
        // Keep the last non null element. We don't include the current
        // element: start at its parent. If the element is the root, then
        // just return it as the group parent.
        let mut result = element.clone();
        let mut e = Self::get_parent(element);

        while let Some(current) = e {
            if Self::is_group(&current) {
                return current;
            }

            e = Self::get_parent(&current);
            result = current;
        }

        result
    }

    fn get_parent(e: &Element) -> Option<Element> {
        // Go up the visual parent chain until we find an input element.
        e.find_ancestor_of_type::<InputElement>(false)
    }

    fn get_key_navigation_mode(e: &Element) -> KeyboardNavigationMode {
        e.get_value(KeyboardNavigation::tab_navigation_property())
    }

    fn is_focus_scope(e: &Element) -> bool {
        FocusManager::get_is_focus_scope(e) || Self::get_parent(e).is_none()
    }

    fn is_group(e: &Element) -> bool {
        Self::get_key_navigation_mode(e) != KeyboardNavigationMode::Continue
    }

    pub(crate) fn is_tab_stop(e: &InputElement) -> bool {
        e.focusable() && KeyboardNavigation::get_is_tab_stop(e) && e.is_visible() && e.is_effectively_enabled()
    }

    fn is_tab_stop_or_group(e: &Element) -> bool {
        Self::is_tab_stop(e) || Self::is_group(e)
    }

    fn is_visible_and_enabled(e: &InputElement) -> bool {
        e.is_visible() && e.is_effectively_enabled()
    }
}
