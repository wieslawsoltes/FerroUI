#[cfg(windows)]
mod imp {
    use super::super::ferro_to_xaml_peer_proxy::FerroToXamlPeerProxy;
    use crate::interop::IInvokeProviderImpl;
    use ferroui_microcom::HResult;

    impl IInvokeProviderImpl for FerroToXamlPeerProxy {
        fn invoke(&self) -> Result<(), HResult> {
            if let Some(provider) = self.node.as_invoke() {
                super::super::enabled(provider.invoke())?;
            }
            Ok(())
        }
    }
}
