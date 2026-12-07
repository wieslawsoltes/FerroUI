//! The choice of the managed system dialogs, for services that have a managed version besides
//! the platform's. Not from upstream.

/// Bound in the service locator when the application chose the managed system dialogs
/// (`use_managed_system_dialogs` of `ferroui-dialogs`, upstream's `UseManagedSystemDialogs`).
///
/// The file pickers follow that choice through the storage provider factory; services of other
/// crates that have a managed version (the print provider of `ferroui-printing`) look for this
/// marker and use their managed version too. Nothing binds it unless the application asks, and
/// nothing in this crate reads it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ManagedSystemDialogsPreference;
