//! Children: panels, contents and decorators.

use super::support::*;
use crate::*;

#[test]
fn a_panel_holds_children_and_a_content_one() {
    ui(|| {
        let panel = create("StackPanel");
        let text = create("TextBlock");
        let button = create("Button");
        let label = create("TextBlock");
        assert_eq!(ferro_add_child(panel, text), FERRO_OK, "{}", last_error());
        assert_eq!(ferro_add_child(panel, button), FERRO_OK);
        assert_eq!(ferro_add_child(button, label), FERRO_OK, "{}", last_error());
        assert_eq!(get_handle(button, "Content"), Ok(label));
        assert_eq!(ferro_release(label), FERRO_OK);
        // A content holds one child.
        let other = create("TextBlock");
        assert_eq!(ferro_add_child(button, other), FERRO_INVALID_STATE);
        assert_eq!(ferro_remove_child(button, label), FERRO_OK);
        assert_eq!(ferro_add_child(button, other), FERRO_OK);
        assert_eq!(ferro_remove_child(button, label), FERRO_NOT_FOUND);
        assert_eq!(ferro_remove_child(panel, text), FERRO_OK);
        assert_eq!(ferro_remove_child(panel, text), FERRO_NOT_FOUND);
        // The parent keeps its children alive: the handles can go.
        for handle in [other, label, button, text, panel] {
            assert_eq!(ferro_release(handle), FERRO_OK);
        }
    });
}

#[test]
fn a_decorator_holds_one_child() {
    ui(|| {
        let border = create("Border");
        let first = create("TextBlock");
        let second = create("TextBlock");
        assert_eq!(ferro_add_child(border, first), FERRO_OK, "{}", last_error());
        assert_eq!(ferro_add_child(border, second), FERRO_INVALID_STATE);
        assert_eq!(get_handle(border, "Child"), Ok(first));
        assert_eq!(ferro_release(first), FERRO_OK);
        for handle in [second, first, border] {
            assert_eq!(ferro_release(handle), FERRO_OK);
        }
    });
}

#[test]
fn only_controls_are_children_and_only_containers_hold_them() {
    ui(|| {
        let text = create("TextBlock");
        let other = create("TextBlock");
        let brush = create("SolidColorBrush");
        let panel = create("StackPanel");
        assert_eq!(ferro_add_child(panel, brush), FERRO_TYPE_MISMATCH);
        assert_eq!(ferro_add_child(text, other), FERRO_NOT_SUPPORTED);
        assert_eq!(ferro_add_child(panel, 0), FERRO_BAD_HANDLE);
        for handle in [panel, brush, other, text] {
            assert_eq!(ferro_release(handle), FERRO_OK);
        }
    });
}

#[test]
fn a_control_is_not_added_to_itself_or_below_itself() {
    ui(|| {
        let border = create("Border");
        assert_eq!(ferro_add_child(border, border), FERRO_INVALID_VALUE);
        let panel = create("StackPanel");
        let inner = create("Border");
        assert_eq!(ferro_add_child(panel, inner), FERRO_OK, "{}", last_error());
        assert_eq!(ferro_add_child(inner, panel), FERRO_INVALID_VALUE, "an ancestor below its descendant");
        assert_eq!(ferro_add_child(border, panel), FERRO_OK, "{}", last_error());
        for handle in [inner, panel, border] {
            assert_eq!(ferro_release(handle), FERRO_OK);
        }
    });
}

#[cfg(feature = "native-menus")]
#[test]
fn a_native_menu_holds_menu_items_once_its_entry_is_called() {
    ui(|| {
        // In the by-use mode the entries of the menu classes link the items of a menu into the two
        // calls (`tree.rs`); with the tables of types they are there from the start.
        let menu_type = crate::api_types::ferro_type_native_menu();
        let item_type = crate::api_types::ferro_type_native_menu_item();
        let separator_type = crate::api_types::ferro_type_native_menu_item_separator();
        let [bar, file_menu, file, save, separator] = [
            ferro_create(menu_type),
            ferro_create(menu_type),
            ferro_create(item_type),
            ferro_create(item_type),
            ferro_create(separator_type),
        ];
        for handle in [bar, file_menu, file, save, separator] {
            assert_ne!(handle, 0, "{}", last_error());
        }
        let panel = create("StackPanel");
        let text = create("TextBlock");
        assert_eq!(ferro_add_child(bar, file), FERRO_OK, "{}", last_error());
        assert_eq!(ferro_add_child(file_menu, save), FERRO_OK, "{}", last_error());
        assert_eq!(ferro_add_child(file_menu, separator), FERRO_OK, "{}", last_error());
        // An item belongs to one menu; a menu holds menu items only, and a panel no menu item.
        assert_eq!(ferro_add_child(bar, file), FERRO_INVALID_STATE);
        assert_eq!(ferro_add_child(bar, text), FERRO_TYPE_MISMATCH);
        assert_eq!(ferro_add_child(bar, file_menu), FERRO_TYPE_MISMATCH);
        assert_eq!(ferro_add_child(panel, save), FERRO_TYPE_MISMATCH);
        assert_eq!(ferro_add_child(bar, 0), FERRO_BAD_HANDLE);
        // The controls keep their refusals.
        assert_eq!(ferro_add_child(text, panel), FERRO_NOT_SUPPORTED);
        assert_eq!(ferro_remove_child(panel, text), FERRO_NOT_FOUND);
        // Removing: once, then the item is not there.
        assert_eq!(ferro_remove_child(file_menu, separator), FERRO_OK, "{}", last_error());
        assert_eq!(ferro_remove_child(file_menu, separator), FERRO_NOT_FOUND);
        assert_eq!(ferro_remove_child(bar, text), FERRO_TYPE_MISMATCH);
        for handle in [text, panel, separator, save, file, file_menu, bar] {
            assert_eq!(ferro_release(handle), FERRO_OK);
        }
    });
}
