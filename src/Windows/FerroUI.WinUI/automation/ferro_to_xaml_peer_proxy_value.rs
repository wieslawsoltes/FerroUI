#[cfg(windows)]
mod imp {
    use super::super::ferro_to_xaml_peer_proxy::FerroToXamlPeerProxy;
    use crate::interop::win_rt::{borrowed_string, new_string, to_abi};
    use crate::interop::IValueProviderImpl;
    use ferroui_microcom::HResult;

    impl IValueProviderImpl for FerroToXamlPeerProxy {
        fn is_read_only(&self) -> Result<u8, HResult> {
            Ok(to_abi(self.node.as_value().is_none_or(|p| p.is_read_only())))
        }

        fn value(&self) -> Result<isize, HResult> {
            new_string(&self.node.as_value().and_then(|p| p.value()).unwrap_or_default())
        }

        fn set_value(&self, value: isize) -> Result<(), HResult> {
            let text = borrowed_string(value);
            if let Some(provider) = self.node.as_value() {
                provider.set_value(text.as_deref()).map_err(|error| {
                    if let Some(error) = error.downcast_ref::<ferroui_accessibility_contracts::AutomationError>() {
                        super::super::enabled::<(), _>(Err(error.clone())).unwrap_err()
                    } else if let Some(error) = error.downcast_ref::<ferroui_accessibility_contracts::ElementNotEnabledError>() {
                        super::super::enabled::<(), _>(Err(error.clone())).unwrap_err()
                    } else {
                        HResult(ferroui_microcom::COR_E_INVALIDOPERATION)
                    }
                })?;
            }
            Ok(())
        }
    }
}
