use super::IStorageProvider;
use crate::platform::ITopLevelImpl;
use std::rc::Rc;

/// Factory allows registering a custom storage provider instead of the native
/// implementation.
///
/// Decoupled from `ferroui-controls::TopLevel`: accepts `&dyn ITopLevelImpl`
/// directly so standalone windowing backends can use or inject fallback
/// storage providers without UI dependencies.
pub trait IStorageProviderFactory {
    /// Creates the storage provider of a platform top-level.
    fn create_provider(&self, top_level: &dyn ITopLevelImpl) -> Rc<dyn IStorageProvider>;
}

/// A factory is the same factory by identity: what a value of a resource compares by.
impl PartialEq for dyn IStorageProviderFactory {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::addr_eq(self, other)
    }
}
