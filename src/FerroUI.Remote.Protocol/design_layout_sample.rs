use crate::{bson_class, design_template_catalog::DesignTemplateSource, ferro_remote_message_guid};

pub const DESIGN_LAYOUT_SAMPLE_QUERY: &str = "ferroui-design-layout-sample";
pub const DESIGN_LAYOUT_SAMPLE_VERSION: &str = "1";
pub const DESIGN_RUST_LAYOUT_SAMPLE_QUERY: &str = "ferroui-design-rust-layout-sample";
pub const DESIGN_RUST_LAYOUT_SAMPLE_VERSION: &str = "1";
pub const MAX_DESIGN_LAYOUT_SAMPLE_BYTES: usize = 64 * 1024;

/// Read native boxes and effective layout values for one authored declaration.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DesignLayoutSampleRequest {
    pub revision: i64,
    pub sequence: i64,
    pub request: i64,
    pub source: DesignTemplateSource,
    pub type_name: String,
    /// Rust requests use a local file URI and scalar columns in both locations.
    pub rust: Option<DesignLayoutRustSource>,
}

ferro_remote_message_guid!(
    DesignLayoutSampleRequest,
    "A92F9F3A-083F-44D8-8AF9-A3A5FAFD887E"
);
bson_class!(DesignLayoutSampleRequest as "DesignLayoutSampleRequest" {
    "Revision" => revision: i64,
    "Sequence" => sequence: i64,
    "Request" => request: i64,
    "Source" => source: DesignTemplateSource,
    "TypeName" => type_name: String,
    "Rust" => rust: Option<DesignLayoutRustSource>,
});

#[derive(Clone, Debug, Default, PartialEq)]
pub struct DesignLayoutRustSource {
    /// The one-based line and scalar column of the full macro path.
    pub invocation_line: i32,
    pub invocation_column: i32,
}

bson_class!(DesignLayoutRustSource as "DesignLayoutRustSource" {
    "InvocationLine" => invocation_line: i32,
    "InvocationColumn" => invocation_column: i32,
});

#[derive(Clone, Debug, Default, PartialEq)]
pub struct DesignLayoutSampleResult {
    pub revision: i64,
    pub sequence: i64,
    pub request: i64,
    /// Bounded JSON using the same LayoutSample schema as native Inspect.
    pub sample: Option<String>,
    pub error: Option<String>,
}

ferro_remote_message_guid!(
    DesignLayoutSampleResult,
    "979D394A-BB35-461E-81C8-8BF069465120"
);
bson_class!(DesignLayoutSampleResult as "DesignLayoutSampleResult" {
    "Revision" => revision: i64,
    "Sequence" => sequence: i64,
    "Request" => request: i64,
    "Sample" => sample: Option<String>,
    "Error" => error: Option<String>,
});
