//! `ServiceToolProvider` exposing `ferroui_doctor`, `ferroui_setup_plan`, `ferroui_config_get`,
//! and `ferroui_init` through `ferroui-mcp` (`setup-tools` feature).

use crate::{RequestContext, ServiceToolProvider};
use ferroui_setup_core::config::GlobalConfig;
use ferroui_setup_core::env::SystemProbeEnv;
use ferroui_setup_core::mcp::{execute_mcp_tool, mcp_tool_definitions, validate_mcp_tool_args};
use serde_json::Value;

/// Headless `ServiceToolProvider` for FerroUI CLI diagnostics and deterministic scaffolding.
///
/// Read-only tools (`ferroui_doctor`, `ferroui_setup_plan`, `ferroui_config_get`) declare
/// `annotations.readOnlyHint = true` and run under default permissions. `ferroui_init`
/// requires `Permissions { allow_property_writes: true, .. }`, enforced by both
/// `ServiceCatalog` and this provider.
#[derive(Debug, Default, Clone)]
pub struct SetupToolsServiceProvider;

impl ServiceToolProvider for SetupToolsServiceProvider {
    fn tools(&self) -> Vec<Value> {
        mcp_tool_definitions()
    }

    fn validate(&self, name: &str, arguments: &Value) -> Result<(), String> {
        validate_mcp_tool_args(name, arguments)
    }

    fn call(
        &self,
        name: &str,
        arguments: &Value,
        context: &RequestContext,
    ) -> Result<Value, String> {
        context.check_cancelled()?;
        let env = SystemProbeEnv::from_current_dir();
        let cfg = GlobalConfig::load_default().unwrap_or_default();
        execute_mcp_tool(
            name,
            arguments,
            &env,
            &cfg,
            context.permissions.allow_property_writes,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::ServiceCatalog;
    use crate::{Client, Permissions};
    use serde_json::json;
    use std::sync::{atomic::AtomicBool, Arc};
    use std::time::Duration;

    #[test]
    fn setup_tools_provider_enforces_read_only_and_strict_schema() {
        let catalog = ServiceCatalog::new(Arc::new(SetupToolsServiceProvider)).unwrap();
        let client_ro = Client {
            dispatcher: None,
            extension: None,
            inspector_instance: None,
            service: Some(catalog.clone()),
            permissions: Permissions {
                allow_property_writes: false,
                allow_input: false,
            },
            timeout: Duration::from_secs(10),
            stop: Arc::new(AtomicBool::new(false)),
        };
        let cancel = Arc::new(AtomicBool::new(false));

        // Read-only ferroui_doctor works without write permission
        let doctor = client_ro.call("ferroui_doctor", json!({}), &cancel).unwrap();
        assert_eq!(doctor["schema_version"], 1);

        // Unknown extra fields rejected by strict schema
        assert!(client_ro
            .call("ferroui_doctor", json!({"unknown_flag": true}), &cancel)
            .is_err());

        // Mutating ferroui_init rejected in read-only mode
        assert!(client_ro
            .call(
                "ferroui_init",
                json!({"name": "demo-app", "destination": "/tmp/ferroui-ro-blocked"}),
                &cancel
            )
            .is_err());
    }
}
