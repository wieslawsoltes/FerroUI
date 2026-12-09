/// The name of the indexer of a type, as used in property change
/// notifications.
pub const INDEXER_NAME: &str = "Item";

/// Whether a property change notification names the indexer: `Item`, `Item[]` (what an observable
/// collection raises) or `Item[key]` (what a dictionary raises). The bytes are matched as a slice
/// pattern, one comparison of the prefix [`INDEXER_NAME`] for each form.
#[inline(never)]
pub(crate) fn is_indexer_change(property_name: &str) -> bool {
    matches!(property_name.as_bytes(), [b'I', b't', b'e', b'm'] | [b'I', b't', b'e', b'm', b'[', .., b']'])
}

/// Whether a notification named `property_name` from `source` updates a reader of the indexer:
/// `Item`, or `Item[]` and `Item[key]` from a source that is not a collection (a collection
/// reports the same change through its collection event, which updates its readers). `None`
/// for a source that is gone.
pub(crate) fn is_indexer_update(source: Option<&dyn crate::AnyValue>, property_name: &str) -> bool {
    use crate::data::model::ModelTypes;
    // An indexer name as long as `Item` is `Item` itself.
    is_indexer_change(property_name)
        && (property_name.len() == INDEXER_NAME.len()
            || !source.is_some_and(|source| ModelTypes::find_notify_collection_changed(source).is_some()))
}

#[cfg(test)]
mod tests {
    use super::is_indexer_change;

    #[test]
    fn indexer_name_is_the_matched_prefix() {
        assert_eq!(super::INDEXER_NAME, "Item");
    }

    #[test]
    fn indexer_change_names() {
        for name in ["Item", "Item[]", "Item[key]", "Item[0]"] {
            assert!(is_indexer_change(name), "{name}");
        }
        for name in ["", "Items", "Item[", "Item]", "item[]", "Item[]x"] {
            assert!(!is_indexer_change(name), "{name}");
        }
    }
}
