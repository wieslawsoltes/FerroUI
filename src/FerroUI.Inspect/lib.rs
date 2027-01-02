//! Transport-independent inspection of live FerroUI objects, shared by the MCP server
//! (`ferroui-mcp`, the JSON tools of [`execute`]) and the Chrome DevTools Protocol endpoint
//! (`ferroui-devtools`, the per-window [`target::Target`]). Both use one [`Inspector`] per UI
//! thread ([`Inspector::shared`]): one ID space, one set of roots and the same primitives for
//! properties, styles, selectors, layout boxes, screenshots and highlights. All methods run on the
//! UI thread. IDs are weak, stable for an object's lifetime, never reused, and start at 2 (0 and 1
//! are left to protocols, such as CDP's document node).
mod bridge;
mod frames;
mod framebuffer;
mod headless_input;
mod input;
mod keyboard;
mod layout_overflow;
mod layout_sample;
mod layout_values;
mod logs;
mod property_trace;
mod schema;
mod source;
mod style_origins;
pub mod target;
mod template_sources;
mod text_contrast;
mod ui_profile;
mod visual_checks;
use base64::Engine;
pub use bridge::{
    has_document_bridge, register_document_bridge, with_document_bridge, DocumentBridge,
    DocumentBridgeGuard, RuntimeEvent, RuntimeEventGuard, RuntimeEvents,
};
#[doc(hidden)]
pub use framebuffer::PreparedFramebufferCapture;
use ferroui_base::controls::{IResourceHost, ResourceKey};
use ferroui_base::data::core::{ValueType, ValueTypes};
use ferroui_base::data::{BindingOperations, BindingPriority};
use ferroui_base::diagnostics::FerroObjectDiagnosticExtensions;
use ferroui_base::layout::Layoutable;
use ferroui_base::media::imaging::{
    BitmapEncoderOptions, CompressionLevel, JpegBitmapEncoderOptions, PngBitmapEncoderOptions,
    RenderTargetBitmap,
};
use ferroui_base::media::{Colors, SolidColorBrush};
use ferroui_base::reactive::{Disposable, IDisposable};
use ferroui_base::rendering::ImmediateRenderer;
use ferroui_base::styling::{ControlTheme, Selector, Style};
use ferroui_base::threading::Dispatcher;
use ferroui_base::{
    BoxedValue, FerroObject, FerroProperty, FerroPropertyRegistry, Matrix, PixelSize, Point, Rect,
    Ref, StyledElement, Thickness, TypeInfo, Vector, Visual, WeakRef,
};
use ferroui_controls::automation::peers::{AutomationPeer, ControlAutomationPeer};
use ferroui_controls::primitives::{AdornerLayer, TemplatedControl};
use ferroui_controls::{Application, Border, Control, TopLevel};
use ferroui_markup::markup::parsers::{SelectorGrammar, SelectorParser, SelectorSyntax};
pub use keyboard::{KeyboardFocus, KeyboardInput, keyboard_focus, keyboard_input, tab_target};
pub use layout_overflow::MeasuredOverflow;
pub use layout_sample::{LayoutBounds, LayoutProperty, LayoutPropertyOrigin, LayoutSample, LayoutViewport};
pub use layout_values::{LayoutValueFinding, check_layout_values};
pub use logs::{LogCapture, LogEntry, LogGuard};
pub use property_trace::{InspectedPropertyTrace, PropertyContributor, display_property_value};
pub use schema::{tools, validate};
pub use visual_checks::{VisualChecks, VisualFinding, check_visual, check_visual_with_layout};
use serde_json::{json, Value};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

/// Mutating operations are disabled unless explicitly enabled by the application.
#[derive(Clone, Copy, Debug, Default)]
pub struct Permissions {
    pub allow_property_writes: bool,
    pub allow_input: bool,
}

pub type InspectResult = Result<Value, String>;
pub type NodeId = u64;

/// The tree that children are read from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TreeKind {
    #[default]
    Visual,
    Logical,
    /// Unified visual + logical tree exposing both parent/child relationships, templated parents,
    /// classes, and source locations in one snapshot.
    Combined,
    Automation,
}
impl TreeKind {
    pub fn parse(name: &str) -> Self {
        match name {
            "logical" => Self::Logical,
            "combined" => Self::Combined,
            "automation" => Self::Automation,
            _ => Self::Visual,
        }
    }
}

/// A registered or attached property of an object, its effective value and where it comes from.
#[derive(Clone)]
pub struct PropertyInfo {
    pub property: &'static FerroProperty,
    /// `Owner.Name` for an attached property.
    pub name: String,
    pub value: BoxedValue,
    /// `None` for a direct property, which has no priority.
    pub priority: Option<BindingPriority>,
    pub read_only: bool,
    pub has_binding: bool,
    pub overridden_current_value: bool,
}
impl PropertyInfo {
    pub fn priority_name(&self) -> String {
        self.priority
            .map_or_else(|| "Direct".into(), |priority| format!("{priority:?}"))
    }
    pub fn is_local(&self) -> bool {
        self.priority == Some(BindingPriority::LocalValue)
    }
}

/// A frame of the value store that applies to an object: a style, a control theme, a template or
/// the local values.
#[derive(Clone)]
pub struct StyleFrame {
    pub kind: String,
    /// Canonical origin classification (`"local"`, `"style"`, `"theme"`, `"template"`,
    /// `"animation"`, `"user-agent"`, or `"regular"`).
    pub origin: String,
    /// The selector of a style, or `Theme <type>` of a control theme.
    pub selector: Option<String>,
    pub active: bool,
    pub priority: String,
    /// Authored XAML or RSX location of the originating `Style`/`ControlTheme`, when recorded.
    pub source: Option<Value>,
    pub setters: Vec<(String, Option<BoxedValue>)>,
}

/// The layout boxes of a visual, in the coordinates of another one.
#[derive(Clone, Debug)]
pub struct BoxModel {
    pub content: Rect,
    pub padding: Rect,
    pub border: Rect,
    pub margin: Rect,
}

pub struct Png {
    pub data: Vec<u8>,
    pub width: f64,
    pub height: f64,
}

/// A highlight adorner of [`Inspector::highlight`]; dropping it removes the adorner.
pub struct Highlight(Rc<dyn IDisposable>);
impl Drop for Highlight {
    fn drop(&mut self) {
        self.0.dispose();
    }
}

/// Type-erased UI-thread custom application action callback shared across CDP, MCP, and Automation.
pub type ActionHandler = Rc<dyn Fn(&Value) -> Result<Value, String>>;

ferroui_base::ferro_thread_local! {
    static SHARED: RefCell<Option<Rc<RefCell<Inspector>>>> = const { RefCell::new(None) };
    static ACTIONS: RefCell<HashMap<String, ActionHandler>> = RefCell::new(HashMap::new());
}

/// Registers an application-defined action callable from CDP (`FerroUI.invokeAction`), MCP,
/// and automation hosts. Must be called on the UI thread.
pub fn register_action(
    name: impl Into<String>,
    handler: impl Fn(&Value) -> Result<Value, String> + 'static,
) {
    Dispatcher::ui_thread().verify_access();
    ACTIONS.with(|map| {
        map.borrow_mut().insert(name.into(), Rc::new(handler));
    });
}

/// Removes a previously registered custom application action. Must be called on the UI thread.
pub fn unregister_action(name: &str) {
    Dispatcher::ui_thread().verify_access();
    ACTIONS.with(|map| {
        map.borrow_mut().remove(name);
    });
}

/// Lists all registered custom application action names in deterministic sorted order.
/// Must be called on the UI thread.
pub fn list_actions() -> Vec<String> {
    Dispatcher::ui_thread().verify_access();
    ACTIONS.with(|map| {
        let mut names: Vec<String> = map.borrow().keys().cloned().collect();
        names.sort();
        names
    })
}

/// Invokes a registered custom application action by name on the UI thread.
pub fn invoke_action(name: &str, args: &Value) -> Result<Value, String> {
    Dispatcher::ui_thread().verify_access();
    let handler = ACTIONS.with(|map| map.borrow().get(name).cloned());
    let Some(handler) = handler else {
        return Err(format!("Unknown action: {name}"));
    };
    handler(args)
}

pub struct Inspector {
    next_id: NodeId,
    nodes: HashMap<NodeId, WeakRef<FerroObject>>,
    addresses: HashMap<usize, NodeId>,
    type_cache: HashMap<&'static str, &'static TypeInfo>,
    prune_counter: u32,
    roots: Vec<WeakRef<TopLevel>>,
    frames: HashMap<NodeId, frames::FrameStats>,
    overlays: Vec<WeakRef<Visual>>,
    profile: Option<ui_profile::Recording>,
}

impl Default for Inspector {
    fn default() -> Self {
        Self::new()
    }
}

impl Inspector {
    pub fn new() -> Self {
        Dispatcher::ui_thread().verify_access();
        Self {
            next_id: 2,
            nodes: HashMap::new(),
            addresses: HashMap::new(),
            type_cache: HashMap::new(),
            prune_counter: 0,
            roots: Vec::new(),
            frames: HashMap::new(),
            overlays: Vec::new(),
            profile: None,
        }
    }

    /// The inspector of this UI thread, shared by every server that runs on it.
    pub fn shared() -> Rc<RefCell<Inspector>> {
        SHARED.with(|shared| {
            shared
                .borrow_mut()
                .get_or_insert_with(|| Rc::new(RefCell::new(Inspector::new())))
                .clone()
        })
    }

    /// Add a top level for a custom lifetime or tests. Desktop windows are discovered automatically.
    pub fn register_root(&mut self, root: &TopLevel) {
        if !self.roots.iter().any(|weak| weak.points_to(&root.to_ref())) {
            self.roots.push(root.to_ref().downgrade());
        }
    }

    pub fn node_id(&mut self, object: &FerroObject) -> NodeId {
        let address = object as *const FerroObject as usize;
        if let Some(id) = self.addresses.get(&address) {
            if self
                .nodes
                .get(id)
                .and_then(WeakRef::upgrade)
                .is_some_and(|old| old == object.to_ref())
            {
                return *id;
            }
        }
        let id = self.next_id;
        self.next_id += 1;
        self.nodes.insert(id, object.to_ref().downgrade());
        self.addresses.insert(address, id);
        let mut type_ = Some(object.get_type());
        while let Some(t) = type_ {
            if self.type_cache.insert(t.name(), t).is_some() {
                break;
            }
            type_ = t.base_type();
        }
        id
    }

    pub fn resolve(&self, id: NodeId) -> Result<Ref<FerroObject>, String> {
        self.nodes
            .get(&id)
            .and_then(WeakRef::upgrade)
            .ok_or_else(|| format!("Unknown or expired node_id: {id}"))
    }

    fn prune(&mut self) {
        self.nodes.retain(|_, weak| weak.upgrade().is_some());
        self.addresses.retain(|_, id| self.nodes.contains_key(id));
        self.overlays.retain(|weak| weak.upgrade().is_some());
        self.frames.retain(|id, _| self.nodes.contains_key(id));
    }

    pub(crate) fn prune_if_needed(&mut self) {
        self.prune_counter = self.prune_counter.wrapping_add(1);
        if self.prune_counter.is_multiple_of(128) && self.nodes.len() > 256 {
            self.prune();
        }
    }

    pub(crate) fn frame_stats_snapshot(&mut self, root: &Ref<TopLevel>) -> Value {
        let id = self.node_id(root);
        self.frames
            .entry(id)
            .or_insert_with(|| frames::FrameStats::new(root))
            .snapshot()
    }

    /// The open top levels from the application lifetime and explicitly registered roots.
    pub fn windows(&mut self) -> Vec<Ref<TopLevel>> {
        self.prune();
        self.roots.retain(|weak| weak.upgrade().is_some());
        let mut roots: Vec<_> = self
            .roots
            .iter()
            .filter_map(WeakRef::upgrade)
            .filter(|r| r.platform_impl().is_some())
            .collect();
        if let Some(lifetime) = Application::current().and_then(|a| a.application_lifetime()) {
            if let Some(root) = lifetime
                .as_single_top_level_application_lifetime()
                .and_then(|lifetime| lifetime.top_level())
                .filter(|root| root.platform_impl().is_some() && !roots.contains(root))
            {
                roots.push(root);
            }
            if let Some(desktop) = lifetime.as_classic_desktop_style_application_lifetime() {
                for window in desktop.windows() {
                    let root = window.upcast::<TopLevel>();
                    if !roots.contains(&root) {
                        roots.push(root);
                    }
                }
            }
        }
        for root in &roots {
            let id = self.node_id(root);
            self.frames
                .entry(id)
                .or_insert_with(|| frames::FrameStats::new(root));
        }
        let live: HashSet<_> = roots.iter().map(|r| self.node_id(r)).collect();
        self.frames.retain(|id, _| live.contains(id));
        roots
    }

    fn roots(&mut self, args: &Value) -> Result<Vec<Ref<FerroObject>>, String> {
        if let Some(id) = args["node_id"].as_u64() {
            Ok(vec![self.resolve(id)?])
        } else {
            Ok(self.windows().into_iter().map(Ref::upcast).collect())
        }
    }

    fn object(&self, args: &Value) -> Result<Ref<FerroObject>, String> {
        self.resolve(args["node_id"].as_u64().ok_or("node_id required")?)
    }

    /// The control that owns an automation peer, or the object itself.
    pub fn visual_object(object: &Ref<FerroObject>) -> Ref<FerroObject> {
        object
            .cast::<ControlAutomationPeer>()
            .and_then(|p| p.try_owner())
            .map(Ref::upcast)
            .unwrap_or_else(|| object.clone())
    }

    /// Whether the object is a highlight adorner of this inspector, which trees leave out.
    pub fn is_overlay(&self, object: &FerroObject) -> bool {
        self.overlays
            .iter()
            .filter_map(WeakRef::upgrade)
            .any(|overlay| overlay.upcast::<FerroObject>() == object.to_ref())
    }

    /// The children of the object in the tree, without highlight adorners.
    pub fn children(&self, object: &Ref<FerroObject>, tree: TreeKind) -> Vec<Ref<FerroObject>> {
        let children: Vec<Ref<FerroObject>> = match tree {
            TreeKind::Automation => Self::peer(object)
                .map(|p| p.get_children().iter().cloned().map(Ref::upcast).collect())
                .unwrap_or_default(),
            TreeKind::Logical => object
                .cast::<StyledElement>()
                .map(|o| {
                    o.logical_children()
                        .to_vec()
                        .into_iter()
                        .map(Ref::upcast)
                        .collect()
                })
                .unwrap_or_default(),
            TreeKind::Visual => object
                .cast::<Visual>()
                .map(|o| {
                    o.visual_children()
                        .to_vec()
                        .into_iter()
                        .map(Ref::upcast)
                        .collect()
                })
                .unwrap_or_default(),
            TreeKind::Combined => {
                let mut combined: Vec<Ref<FerroObject>> = object
                    .cast::<Visual>()
                    .map(|o| {
                        o.visual_children()
                            .to_vec()
                            .into_iter()
                            .map(Ref::upcast)
                            .collect()
                    })
                    .unwrap_or_default();
                if let Some(styled) = object.cast::<StyledElement>() {
                    for logical_child in styled.logical_children().to_vec() {
                        let logical_obj: Ref<FerroObject> = logical_child.upcast();
                        if !combined.contains(&logical_obj) {
                            combined.push(logical_obj);
                        }
                    }
                }
                combined
            }
        };
        if self.overlays.is_empty() {
            return children;
        }
        children
            .into_iter()
            .filter(|child| !self.is_overlay(child))
            .collect()
    }

    pub fn peer(object: &Ref<FerroObject>) -> Result<Ref<AutomationPeer>, String> {
        object
            .cast::<AutomationPeer>()
            .or_else(|| {
                object
                    .cast::<Control>()
                    .map(|c| ControlAutomationPeer::create_peer_for_element(&c))
            })
            .ok_or("Node has no automation peer".into())
    }

    fn registered(object: &FerroObject) -> Vec<&'static FerroProperty> {
        let registry = FerroPropertyRegistry::instance();
        let mut result = registry.get_registered_for(object).to_vec();
        result.extend(
            registry
                .get_registered_attached(object.get_type())
                .iter()
                .copied(),
        );
        result.sort_by_key(|p| property_name(p));
        result.dedup_by_key(|p| *p as *const FerroProperty);
        result
    }

    /// A registered or attached (`Owner.Name`) property of the object.
    pub fn property(object: &FerroObject, name: &str) -> Result<&'static FerroProperty, String> {
        let property = if name.contains('.') {
            Self::registered(object)
                .into_iter()
                .find(|property| property_name(property) == name)
        } else {
            FerroPropertyRegistry::instance().find_registered_for(object, name)
        };
        property.ok_or_else(|| format!("Unknown property: {name}"))
    }

    /// The registered and attached properties of the object, sorted by name.
    pub fn properties(object: &FerroObject) -> Vec<PropertyInfo> {
        Self::registered(object)
            .into_iter()
            .map(|p| {
                let diagnostic = object.get_diagnostic(p);
                PropertyInfo {
                    property: p,
                    name: property_name(p),
                    value: diagnostic.value().clone(),
                    priority: (!p.is_direct()).then(|| diagnostic.priority()),
                    read_only: p.is_read_only(),
                    has_binding: BindingOperations::get_binding_expression_base(object, p)
                        .is_some(),
                    overridden_current_value: diagnostic.is_overridden_current_value(),
                }
            })
            .collect()
    }

    /// Sets a local value: `None` sets null, text is converted with the framework's converters.
    /// Read-only properties, values that do not convert and values that fail validation are
    /// refused before the object is changed.
    pub fn set_property(
        object: &FerroObject,
        name: &str,
        value: Option<BoxedValue>,
    ) -> Result<&'static FerroProperty, String> {
        let property = Self::property(object, name)?;
        if property.is_read_only() {
            return Err(format!("{name} is read-only"));
        }
        let converted = ValueTypes::try_convert(
            value.as_ref(),
            ValueType::new(property.property_type(), property.property_type_name()),
        )
        .flatten()
        .ok_or_else(|| format!("Cannot convert the value to the type of {name}"))?;
        if !property.is_valid_value(converted.as_any()) {
            return Err(format!("Validation of {name} rejected the value"));
        }
        object.set_value_untyped(property, converted.as_any(), BindingPriority::LocalValue);
        Ok(property)
    }

    pub fn clear_property(
        object: &FerroObject,
        name: &str,
    ) -> Result<&'static FerroProperty, String> {
        let property = Self::property(object, name)?;
        if property.is_read_only() {
            return Err(format!("{name} is read-only"));
        }
        object.clear_value_untyped(property);
        Ok(property)
    }

    /// The frames of the value store that apply to the object, active or not.
    pub fn styles(object: &FerroObject) -> Vec<StyleFrame> {
        object
            .get_value_store_diagnostic()
            .applied_frames()
            .iter()
            .map(|frame| {
                let source_obj = frame.source().and_then(|s| ValueTypes::as_object(&*s));
                let is_style = source_obj
                    .as_ref()
                    .and_then(|s| s.cast::<Style>())
                    .is_some();
                let is_theme = source_obj
                    .as_ref()
                    .and_then(|s| s.cast::<ControlTheme>())
                    .is_some();
                let selector = source_obj
                    .as_ref()
                    .and_then(|s| s.cast::<Style>())
                    .and_then(|s| s.selector())
                    .map(|s| s.to_string_with_owner(None))
                    .or_else(|| {
                        source_obj
                            .as_ref()
                            .and_then(|s| s.cast::<ControlTheme>())
                            .map(|t| {
                                format!(
                                    "Theme {}",
                                    t.target_type().map(TypeInfo::name).unwrap_or_default()
                                )
                            })
                    });
                let source_loc = source_obj.as_ref().and_then(|s| source::location(s));
                let kind = format!("{:?}", frame.type_());
                let priority = format!("{:?}", frame.priority());
                let origin = style_origins::classify_frame_origin(
                    &kind,
                    &priority,
                    is_style || source_loc.is_some(),
                    is_theme,
                )
                .to_owned();
                StyleFrame {
                    kind,
                    origin,
                    selector,
                    active: frame.is_active(),
                    priority,
                    source: source_loc,
                    setters: frame
                        .values()
                        .into_iter()
                        .map(|v| (property_name(v.property), v.value))
                        .collect(),
                }
            })
            .collect()
    }

    /// Parses a selector of the framework's syntax. Type names resolve among the known types and
    /// the types of the live nodes. Forms that the selector constructors or the matcher do not
    /// accept outside a style (nesting, a dangling combinator) are refused here.
    pub fn parse_selector(&self, text: &str) -> Result<Option<Selector>, String> {
        self.parse_selector_with_meta(text).map(|(sel, _)| sel)
    }

    pub(crate) fn parse_selector_with_meta(
        &self,
        text: &str,
    ) -> Result<(Option<Selector>, bool), String> {
        if text.trim().is_empty() || text.len() > 4096 {
            return Err("Selector must contain 1..4096 bytes".into());
        }
        let mut nesting = 0usize;
        for character in text.chars() {
            if character == '(' {
                nesting += 1;
            }
            if nesting > 32 {
                return Err("Selector nesting is too deep".into());
            }
            if character == ')' {
                nesting = nesting.saturating_sub(1);
            }
        }
        let syntax = SelectorGrammar::parse(text).map_err(|e| e.to_string())?;
        validate_selector(&syntax)?;
        let reads_sensitive_password_prop =
            selector_references_sensitive_password_property(&syntax);
        let type_cache = self.type_cache.clone();
        let selector = SelectorParser::new(move |namespace, name| {
            if namespace.is_empty() {
                TypeInfo::find_by_name(name).or_else(|| type_cache.get(name).copied())
            } else {
                TypeInfo::find(namespace, name)
            }
        })
        .parse(text)
        .map_err(|e| e.to_string())?;
        Ok((selector, reads_sensitive_password_prop))
    }

    /// The content, padding, border and margin boxes of the visual, in the coordinates of
    /// `relative_to`.
    pub fn box_model(visual: &Ref<Visual>, relative_to: &Ref<Visual>) -> Result<BoxModel, String> {
        let transform = visual
            .transform_to_visual(relative_to)
            .ok_or("Node has no transform to the root")?;
        let border = Rect::from_size(visual.bounds().size());
        let margin = visual.get_value(Layoutable::margin_property());
        let padding = visual.get_value(TemplatedControl::padding_property());
        let border_thickness = visual
            .cast::<Border>()
            .map(|b| b.border_thickness())
            .or_else(|| {
                visual
                    .cast::<TemplatedControl>()
                    .map(|c| c.border_thickness())
            })
            .unwrap_or_default();
        let padding_rect = border.deflate_thickness(border_thickness);
        Ok(BoxModel {
            content: padding_rect
                .deflate_thickness(padding)
                .transform_to_aabb(transform),
            padding: padding_rect.transform_to_aabb(transform),
            border: border.transform_to_aabb(transform),
            margin: border
                .inflate_thickness(margin)
                .transform_to_aabb(transform),
        })
    }

    /// A PNG of the visual at the scale (0.1 to 4), at most 16 megapixels.
    pub fn screenshot(visual: &Ref<Visual>, scale: f64) -> Result<Png, String> {
        Self::screenshot_clipped(visual, None, scale)
    }

    /// A PNG of the visual, optionally cropped to `clip` (in logical DIPs relative to `visual`),
    /// at the given scale (0.1 to 4), bounded to 16 megapixels.
    pub fn screenshot_clipped(
        visual: &Ref<Visual>,
        clip: Option<Rect>,
        scale: f64,
    ) -> Result<Png, String> {
        Self::screenshot_with_options(
            visual,
            &[],
            clip,
            scale,
            BitmapEncoderOptions::from(PngBitmapEncoderOptions::DEFAULT),
        )
    }

    /// Renders `visual` (plus any positioned popup overlays `(popup_visual, offset_x, offset_y)` in
    /// `visual`-relative logical DIPs), optionally clipped to `clip`, and encodes with `options`.
    pub(crate) fn screenshot_with_options(
        visual: &Ref<Visual>,
        popups: &[(Ref<Visual>, f64, f64)],
        clip: Option<Rect>,
        scale: f64,
        options: BitmapEncoderOptions,
    ) -> Result<Png, String> {
        if !scale.is_finite() || !(0.1..=4.0).contains(&scale) {
            return Err("Screenshot scale must be between 0.1 and 4.0".into());
        }
        let (origin_x, origin_y, logical_w, logical_h) = match clip {
            Some(r) => {
                if !r.x.is_finite()
                    || !r.y.is_finite()
                    || !r.width.is_finite()
                    || !r.height.is_finite()
                    || r.width <= 0.0
                    || r.height <= 0.0
                {
                    return Err("Screenshot clip must have finite positive dimensions".into());
                }
                (r.x, r.y, r.width, r.height)
            }
            None => {
                let size = visual.bounds().size();
                (0.0, 0.0, size.width, size.height)
            }
        };
        let width = (logical_w * scale).ceil();
        let height = (logical_h * scale).ceil();
        if !width.is_finite()
            || !height.is_finite()
            || width < 1.0
            || height < 1.0
            || width * height > 16_000_000.0
        {
            return Err("Screenshot size is empty or exceeds 16 megapixels".into());
        }
        struct BitmapGuard(RenderTargetBitmap);
        impl Drop for BitmapGuard {
            fn drop(&mut self) {
                self.0.dispose();
            }
        }
        let bitmap = BitmapGuard(RenderTargetBitmap::with_dpi(
            PixelSize::new(width as i32, height as i32),
            Vector::new(96.0 * scale, 96.0 * scale),
        ));
        if clip.is_some() || !popups.is_empty() {
            struct ContextGuard<'a>(Option<ferroui_base::media::DrawingContext<'a>>);
            impl Drop for ContextGuard<'_> {
                fn drop(&mut self) {
                    if let Some(ctx) = self.0.take() {
                        ctx.dispose();
                    }
                }
            }
            let mut context = ContextGuard(Some(bitmap.0.create_drawing_context()));
            let ctx = context.0.as_mut().expect("drawing context initialized");
            if clip.is_some() {
                let tx = ctx.push_transform(Matrix::create_translation(-origin_x, -origin_y));
                ImmediateRenderer::render(ctx, visual);
                for (popup_vis, ox, oy) in popups {
                    let ptx = ctx.push_transform(Matrix::create_translation(*ox, *oy));
                    ImmediateRenderer::render(ctx, popup_vis);
                    ctx.pop(ptx);
                }
                ctx.pop(tx);
            } else {
                ImmediateRenderer::render(ctx, visual);
                for (popup_vis, ox, oy) in popups {
                    let ptx = ctx.push_transform(Matrix::create_translation(*ox, *oy));
                    ImmediateRenderer::render(ctx, popup_vis);
                    ctx.pop(ptx);
                }
            }
        } else {
            bitmap.0.render(visual);
        }
        let mut data = Vec::new();
        bitmap.0.save(&mut data, &options).map_err(|e| e.to_string())?;
        Ok(Png {
            data,
            width,
            height,
        })
    }

    pub(crate) fn png_options(optimize_for_speed: bool) -> BitmapEncoderOptions {
        BitmapEncoderOptions::from(PngBitmapEncoderOptions {
            compression_level: if optimize_for_speed {
                CompressionLevel::Fastest
            } else {
                CompressionLevel::Optimal
            },
        })
    }

    pub(crate) fn jpeg_options(quality: i32) -> BitmapEncoderOptions {
        BitmapEncoderOptions::from(JpegBitmapEncoderOptions {
            quality: quality.clamp(0, 100),
        })
    }

    /// Outlines the visual on its adorner layer until the returned guard is dropped. The adorner
    /// is left out of the trees of every client of this inspector.
    pub fn highlight(&mut self, visual: &Ref<Visual>) -> Result<Highlight, String> {
        let layer = AdornerLayer::get_adorner_layer(visual).ok_or("Node has no adorner layer")?;
        let border = Border::new();
        border.set_is_hit_test_visible(false);
        border.set_border_thickness(Thickness::uniform(2.0));
        border.set_border_brush(Some(
            SolidColorBrush::with_color(Colors::DODGER_BLUE).into(),
        ));
        AdornerLayer::set_adorned_element(&border, visual.clone());
        self.overlays
            .push(border.clone().upcast::<Visual>().downgrade());
        layer.children().add(border.clone());
        Ok(Highlight(Disposable::create(move || {
            layer.children().remove(&border);
        })))
    }

    fn describe(&mut self, object: &Ref<FerroObject>, properties: Option<&Value>) -> Value {
        let id = self.node_id(object);
        let visual_object = Self::visual_object(object);
        let mut result = json!({"node_id":id,"type":visual_object.get_type().name()});
        if let Some(styled) = visual_object.cast::<StyledElement>() {
            result["name"] = json!(styled.name());
        }
        if let Some(visual) = visual_object.cast::<Visual>() {
            result["bounds"] = rect(visual.bounds());
            result["visible"] = json!(visual.is_visible());
            if let Some(root) = visual.visual_root() {
                if let Some(transform) = visual.transform_to_visual(&root) {
                    result["bounds_in_root"] =
                        rect(Rect::from_size(visual.bounds().size()).transform_to_aabb(transform));
                    result["transform_to_root"] = json!(format!("{transform:?}"));
                }
            }
        }
        if let Some(layout) = visual_object.cast::<Layoutable>() {
            result["desired_size"] =
                json!({"width":layout.desired_size().width,"height":layout.desired_size().height});
        }
        if let Ok(peer) = Self::peer(object) {
            result["automation_id"] = json!(peer.get_automation_id());
            result["text"] = json!(peer.get_name());
            result["role"] = json!(format!("{:?}", peer.get_automation_control_type()));
            result["enabled"] = json!(peer.is_enabled());
        }
        if let Some(properties) = properties {
            result["properties"] = properties_json(&visual_object, Some(properties));
        }
        result
    }

    fn tree(
        &mut self,
        object: Ref<FerroObject>,
        tree: TreeKind,
        depth: u64,
        properties: Option<&Value>,
        include_source: bool,
        include_bounds: bool,
        visited: &mut HashSet<NodeId>,
    ) -> Value {
        let object = if tree == TreeKind::Automation {
            Self::peer(&object).map(Ref::upcast).unwrap_or(object)
        } else {
            object
        };
        let id = self.node_id(&object);
        if visited.len() >= 10000 || !visited.insert(id) {
            return json!({"node_id":id,"truncated":true});
        }
        let mut result = self.describe(&object, properties);
        let visual_object = Self::visual_object(&object);
        if tree == TreeKind::Combined {
            let visual_parent_id = visual_object
                .cast::<Visual>()
                .and_then(|v| v.visual_parent())
                .map(|p| self.node_id(&p.upcast::<FerroObject>()));
            let logical_parent_id = visual_object
                .cast::<StyledElement>()
                .and_then(|s| s.parent())
                .map(|p| self.node_id(&p.upcast::<FerroObject>()));
            let templated_parent_id = visual_object
                .cast::<StyledElement>()
                .and_then(|s| s.templated_parent())
                .map(|p| self.node_id(&p));
            let visual_children: Vec<NodeId> = self
                .children(&object, TreeKind::Visual)
                .iter()
                .map(|c| self.node_id(c))
                .collect();
            let logical_children: Vec<NodeId> = self
                .children(&object, TreeKind::Logical)
                .iter()
                .map(|c| self.node_id(c))
                .collect();
            let mut classes = Vec::new();
            let mut pseudo_classes = Vec::new();
            if let Some(styled) = visual_object.cast::<StyledElement>() {
                for cls in styled.classes().snapshot().iter() {
                    if cls.starts_with(':') {
                        pseudo_classes.push(cls.clone());
                    } else {
                        classes.push(cls.clone());
                    }
                }
            }
            let in_visual_tree = visual_object
                .cast::<Visual>()
                .is_some_and(|v| v.visual_root().is_some() || v.cast::<TopLevel>().is_some());
            let in_logical_tree = visual_object
                .cast::<StyledElement>()
                .is_some_and(|s| s.parent().is_some() || s.cast::<TopLevel>().is_some());
            result["visual_parent_id"] = json!(visual_parent_id);
            result["logical_parent_id"] = json!(logical_parent_id);
            result["templated_parent_id"] = json!(templated_parent_id);
            result["visual_children"] = json!(visual_children);
            result["logical_children"] = json!(logical_children);
            result["in_visual_tree"] = json!(in_visual_tree);
            result["in_logical_tree"] = json!(in_logical_tree);
            result["classes"] = json!(classes);
            result["pseudo_classes"] = json!(pseudo_classes);
            result["source"] = source::location(&visual_object).unwrap_or(Value::Null);
        } else if include_source {
            result["source"] = source::location(&visual_object).unwrap_or(Value::Null);
        }
        if include_bounds {
            if let Ok(bounds) = self.computed_bounds(&visual_object, None) {
                result["computed_bounds"] = bounds;
            }
        }
        let children = self.children(&object, tree);
        result["child_count"] = json!(children.len());
        if depth > 0 {
            let mut snapshots = Vec::new();
            for child in children {
                if visited.len() >= 10000 {
                    result["truncated"] = json!(true);
                    break;
                }
                snapshots.push(self.tree(
                    child,
                    tree,
                    depth - 1,
                    properties,
                    include_source,
                    include_bounds,
                    visited,
                ));
            }
            result["children"] = Value::Array(snapshots);
        } else if !children.is_empty() {
            result["truncated"] = json!(true);
        }
        result
    }

    /// The matches of the filters of `find_elements`, and whether the search stopped at the node
    /// limit before it covered the tree.
    fn find(&mut self, args: &Value) -> Result<(Vec<Ref<FerroObject>>, bool), String> {
        let parsed_selector = args["selector"]
            .as_str()
            .map(|s| self.parse_selector_with_meta(s))
            .transpose()?;
        let (selector, reads_sensitive_password_prop) = match parsed_selector {
            Some((sel, sensitive)) => (sel, sensitive),
            None => (None, false),
        };
        let mut stack = self.roots(args)?;
        stack.reverse();
        let mut visited = HashSet::new();
        let mut found = Vec::new();
        let limit = args["limit"].as_u64().unwrap_or(1000) as usize;
        while let Some(object) = stack.pop() {
            if !visited.insert(self.node_id(&object)) {
                continue;
            }
            if visited.len() > 10000 {
                return Ok((found, true));
            }
            let mut children = self.children(&object, TreeKind::Visual);
            children.extend(self.children(&object, TreeKind::Logical));
            stack.extend(children.into_iter().rev());
            let target = Self::visual_object(&object);
            if args["type"]
                .as_str()
                .is_some_and(|s| target.get_type().name() != s)
            {
                continue;
            }
            if args["name"].as_str().is_some_and(|s| {
                target
                    .cast::<StyledElement>()
                    .and_then(|o| o.name())
                    .as_deref()
                    != Some(s)
            }) {
                continue;
            }
            if let Some(selector) = &selector {
                if !target.cast::<StyledElement>().is_some_and(|o| {
                    if reads_sensitive_password_prop
                        && target::should_redact_password(&o, o.get_type().name())
                    {
                        return false;
                    }
                    selector.match_(&o, None, false).is_match()
                }) {
                    continue;
                }
            }
            if let Some(s) = args["automation_id"].as_str() {
                if Self::peer(&target)
                    .ok()
                    .and_then(|p| p.get_automation_id())
                    .as_deref()
                    != Some(s)
                {
                    continue;
                }
            }
            if let Some(s) = args["text"].as_str() {
                if !Self::peer(&target).is_ok_and(|p| p.get_name().contains(s)) {
                    continue;
                }
            }
            found.push(target);
            if found.len() >= limit {
                break;
            }
        }
        Ok((found, false))
    }

    /// Execute a single UI-thread operation of the MCP tools. `wait_for` is a nonblocking
    /// condition probe; the transport polls it until `matched` or its deadline, leaving the UI
    /// free to render. Input tools are run by [`execute`] instead, which does not hold the shared
    /// inspector while the application handles the input.
    pub fn execute(&mut self, name: &str, args: &Value, permissions: Permissions) -> InspectResult {
        Dispatcher::ui_thread().verify_access();
        validate(name, args)?;
        catch(|| {
            if is_input(name) {
                let object = self.prepare_input(name, args, permissions)?;
                return input_result(name, &object, args, permissions);
            }
            self.execute_inner(name, args, permissions)
        })
    }

    fn prepare_input(
        &mut self,
        name: &str,
        args: &Value,
        permissions: Permissions,
    ) -> Result<Ref<FerroObject>, String> {
        if !permissions.allow_input {
            return Err("Input is disabled".into());
        }
        self.prune();
        if name == "simulate_input" && args["node_id"].is_null() {
            return self
                .windows()
                .into_iter()
                .next()
                .map(Ref::upcast)
                .ok_or_else(|| "No window available".into());
        }
        self.object(args)
    }

    fn execute_inner(
        &mut self,
        name: &str,
        args: &Value,
        permissions: Permissions,
    ) -> InspectResult {
        self.prune();
        match name {
            "list_windows" => {
                let roots = self.windows();
                Ok(Value::Array(
                    roots
                        .iter()
                        .map(|r| self.describe(&r.clone().upcast(), None))
                        .collect(),
                ))
            }
            "get_tree" => {
                let roots = self.roots(args)?;
                let mut visited = HashSet::new();
                let tree = TreeKind::parse(args["tree"].as_str().unwrap_or("visual"));
                let include_source = args["include_source"].as_bool().unwrap_or(false);
                let include_bounds = args["include_bounds"].as_bool().unwrap_or(false);
                Ok(Value::Array(
                    roots
                        .into_iter()
                        .map(|root| {
                            self.tree(
                                root,
                                tree,
                                args["depth"].as_u64().unwrap_or(8),
                                args.get("properties"),
                                include_source,
                                include_bounds,
                                &mut visited,
                            )
                        })
                        .collect(),
                ))
            }
            "find_elements" => {
                // Past the node limit the matches found so far are the result; none is an error.
                let (found, truncated) = self.find(args)?;
                if truncated && found.is_empty() {
                    return Err("Search exceeded 10000 nodes; scope it with node_id".into());
                }
                Ok(Value::Array(
                    found.iter().map(|o| self.describe(o, None)).collect(),
                ))
            }
            "get_properties" => Ok(properties_json(
                &Self::visual_object(&self.object(args)?),
                args.get("properties"),
            )),
            "get_property_trace" => {
                let object = Self::visual_object(&self.object(args)?);
                let name = args["property"].as_str().ok_or("property required")?;
                let trace = Self::property_trace(&object, name)?;
                Ok(trace.json(|_, entry| entry.source_location()))
            }
            "get_layout_sample" => self.read_layout_sample(
                args["node_id"].as_u64().unwrap(),
                args["window_id"].as_u64().unwrap(),
            ),
            "get_computed_bounds" => {
                let object = self.object(args)?;
                let explicit_window = match args["window_id"].as_u64() {
                    Some(wid) => Some(
                        self.resolve(wid)?
                            .cast::<TopLevel>()
                            .ok_or("window_id does not refer to a TopLevel window")?,
                    ),
                    None => None,
                };
                self.computed_bounds(&object, explicit_window.as_ref())
            }
            "get_style_origins" => {
                let object = self.object(args)?;
                let filter: Option<Vec<String>> = args
                    .get("properties")
                    .and_then(Value::as_array)
                    .map(|arr| {
                        arr.iter()
                            .filter_map(Value::as_str)
                            .map(str::to_owned)
                            .collect()
                    });
                let include_inactive = args["include_inactive"].as_bool().unwrap_or(true);
                let include_inherited = args["include_inherited"].as_bool().unwrap_or(true);
                self.style_origins(&object, filter.as_deref(), include_inactive, include_inherited)
            }
            "get_template_sources" => template_sources::list(&Self::visual_object(&self.object(args)?)),
            "get_element_at" => {
                let root = Self::visual_object(&self.object(args)?)
                    .cast::<Visual>().ok_or("The selected object has no visual surface")?;
                let point = Point::new(args["x"].as_f64().unwrap(), args["y"].as_f64().unwrap());
                let mut seen = HashSet::new();
                let mut hits = Vec::new();
                let root_id = self.node_id(&root);
                for hit in root.get_visuals_at(point) {
                    let mut candidate = Some(hit);
                    while let Some(visual) = candidate {
                        let id = self.node_id(&visual);
                        if id == root_id || hits.len() == 32 { break; }
                        candidate = visual.visual_parent();
                        if seen.insert(id) { hits.push(self.describe(&visual.upcast(), None)); }
                    }
                }
                Ok(Value::Array(hits))
            }
            "get_source" => Ok(source::location(&Self::visual_object(&self.object(args)?)).unwrap_or(Value::Null)),
            "set_property" => {
                if !permissions.allow_property_writes {
                    return Err("Property writes are disabled".into());
                }
                let object = Self::visual_object(&self.object(args)?);
                let target_id = self.node_id(&object);
                let name = args["property"].as_str().unwrap();
                let cleared = args["clear"].as_bool().unwrap_or(false);
                let property = if cleared {
                    Self::clear_property(&object, name)?
                } else {
                    let value = args
                        .get("value")
                        .ok_or("value required unless clear is true")?;
                    let source: Option<BoxedValue> = match value {
                        Value::Null => None,
                        Value::Bool(v) => Some(Rc::new(*v)),
                        Value::Number(v) => Some(Rc::new(v.as_f64().ok_or("Invalid number")?)),
                        Value::String(v) => Some(Rc::new(v.clone())),
                        _ => {
                            return Err(
                                "Use a boolean, number, string (framework syntax), or null".into()
                            )
                        }
                    };
                    Self::set_property(&object, name, source)?
                };
                let prop_name = property_name(property);
                RuntimeEvents::emit(
                    "property_changed",
                    "ferroui://tree/combined",
                    json!({
                        "nodeId": target_id,
                        "property": prop_name,
                        "cleared": cleared,
                    }),
                );
                Ok(properties_json(
                    &object,
                    Some(&json!([prop_name])),
                ))
            }
            "get_styles" => {
                let object = Self::visual_object(&self.object(args)?);
                Ok(Value::Array(
                    Self::styles(&object)
                        .into_iter()
                        .map(|frame| {
                            json!({
                                "kind": frame.kind,
                                "origin": frame.origin,
                                "selector": frame.selector,
                                "active": frame.active,
                                "priority": frame.priority,
                                "source": frame.source,
                                "setters": frame
                                    .setters
                                    .into_iter()
                                    .map(|(property, value)| json!({"property":property,"value":boxed(value)}))
                                    .collect::<Vec<_>>()
                            })
                        })
                        .collect(),
                ))
            }
            "get_resources" => {
                let object = Self::visual_object(&self.object(args)?)
                    .cast::<StyledElement>()
                    .ok_or("Node is not a styled element")?;
                let host: &dyn IResourceHost = &*object;
                let keys: Vec<ResourceKey> = if let Some(keys) = args["keys"].as_array() {
                    keys.iter()
                        .map(|k| ResourceKey::from(k.as_str().unwrap()))
                        .collect()
                } else {
                    // Listing the local keys leaves an element without resources as it is.
                    object
                        .resources_if_created()
                        .map(|resources| resources.keys())
                        .unwrap_or_default()
                };
                Ok(Value::Array(keys.into_iter().map(|key| { let value = host.try_find_resource(&key,object.actual_theme_variant().as_ref()); json!({"key":key.as_str().map(str::to_owned).unwrap_or_else(||format!("{key:?}")),"found":value.is_some(),"value":boxed(value.flatten())}) }).collect()))
            }
            "screenshot" => {
                let object = self
                    .roots(args)?
                    .into_iter()
                    .next()
                    .ok_or("No window available")?;
                let visual = Self::visual_object(&object)
                    .cast::<Visual>()
                    .ok_or("Node is not visual")?;
                let png = Self::screenshot(&visual, args["scale"].as_f64().unwrap_or(1.0))?;
                Ok(
                    json!({"mimeType":"image/png","data":base64::engine::general_purpose::STANDARD.encode(png.data),"width":png.width,"height":png.height}),
                )
            }
            "capture_framebuffer" => framebuffer::capture_framebuffer(self, args),
            "wait_for" => {
                let (found, truncated) = self.find(args)?;
                if truncated && found.is_empty() {
                    return Err("Search exceeded 10000 nodes; scope it with node_id".into());
                }
                let condition = args["condition"].as_str().unwrap_or("exists");
                if condition == "property_equals"
                    && (args["property"].as_str().is_none() || args.get("value").is_none())
                {
                    return Err("property and value required for property_equals".into());
                }
                let matched = match condition {
                    "absent" => found.is_empty(),
                    "visible" => found.iter().any(|o| {
                        o.cast::<Visual>().is_some_and(|v| v.is_visible())
                            && Self::peer(o).is_ok_and(|p| !p.is_offscreen())
                    }),
                    "enabled" => found
                        .iter()
                        .any(|o| Self::peer(o).is_ok_and(|p| p.is_enabled())),
                    "property_equals" => found.iter().any(|o| {
                        Self::property(o, args["property"].as_str().unwrap())
                            .is_ok_and(|p| boxed(Some(o.get_value_untyped(p))) == args["value"])
                    }),
                    _ => !found.is_empty(),
                };
                Ok(
                    json!({"matched":matched,"node_ids":found.iter().map(|o|self.node_id(o)).collect::<Vec<_>>()}),
                )
            }
            "get_logs" => Ok(LogCapture::snapshot(args["after"].as_u64().unwrap_or(0))),
            "get_runtime_events" => Ok(RuntimeEvents::snapshot(
                args["after"].as_u64().unwrap_or(0),
                args["limit"].as_u64().unwrap_or(256) as usize,
            )),
            "studio_document"
            | "studio_history"
            | "studio_diff_runtime"
            | "studio_apply_diff"
            | "studio_undo"
            | "studio_redo" => execute_studio_tool(name, args, permissions),
            "start_ui_profile" => self.start_ui_profile(
                args["window_id"].as_u64().unwrap(), args["duration_ms"].as_u64().unwrap(),
            ),
            "get_ui_profile" => self.read_ui_profile(args["profile_id"].as_u64(), false),
            "stop_ui_profile" => self.read_ui_profile(args["profile_id"].as_u64(), true),
            "get_frame_stats" => {
                let windows = self.windows();
                Ok(Value::Array(
                    windows
                        .iter()
                        .map(|w| {
                            let layout = w.layout_manager();
                            let timing = layout.last_pass_timing();
                            let id = self.node_id(w);
                            let mut stats = self.frames[&id].snapshot();
                            stats["node_id"] = json!(id);
                            stats["layout_pass_count"] = json!(layout.total_pass_count());
                            stats["layout_timing_available"] = json!(timing.is_some());
                            stats["layout_ms"] = json!(timing.map_or(0.0, |t| t.elapsed.as_secs_f64() * 1000.0));
                            stats
                        })
                        .collect(),
                ))
            }
            _ => Err(format!("Unknown tool: {name}")),
        }
    }
}

/// Executes an MCP tool on the shared inspector of this thread ([`Inspector::shared`]). The
/// inspector is held only while it reads or changes the objects: input, live framebuffer
/// capture, and Designer Studio document bridge tools release the inspector before invoking
/// UI callbacks, compositor waits, or preview reloads so nested operations never conflict.
pub fn execute(name: &str, args: &Value, permissions: Permissions) -> InspectResult {
    Dispatcher::ui_thread().verify_access();
    validate(name, args)?;
    if is_studio_tool(name) {
        return catch(|| execute_studio_tool(name, args, permissions));
    }
    let shared = Inspector::shared();
    if is_input(name) {
        let object = {
            let mut inspector = shared
                .try_borrow_mut()
                .map_err(|_| "The inspector is busy".to_owned())?;
            inspector.prepare_input(name, args, permissions)?
        };
        return catch(|| input_result(name, &object, args, permissions));
    }
    if name == "capture_framebuffer" {
        let prepared = {
            let mut inspector = shared
                .try_borrow_mut()
                .map_err(|_| "The inspector is busy".to_owned())?;
            inspector.prune();
            framebuffer::prepare_capture_framebuffer(&mut inspector, args)?
        };
        return catch(|| framebuffer::run_capture_framebuffer(prepared));
    }
    let mut inspector = shared
        .try_borrow_mut()
        .map_err(|_| "The inspector is busy".to_owned())?;
    catch(|| inspector.execute_inner(name, args, permissions))
}

fn is_studio_tool(name: &str) -> bool {
    matches!(
        name,
        "studio_document"
            | "studio_history"
            | "studio_diff_runtime"
            | "studio_apply_diff"
            | "studio_undo"
            | "studio_redo"
    )
}

fn execute_studio_tool(name: &str, args: &Value, permissions: Permissions) -> InspectResult {
    match name {
        "studio_document" => with_document_bridge(|bridge| bridge.get_document(args)),
        "studio_history" => with_document_bridge(|bridge| bridge.get_history(args)),
        "studio_diff_runtime" => with_document_bridge(|bridge| bridge.diff_runtime(args)),
        "studio_apply_diff" => {
            let dry_run = args["dry_run"].as_bool().unwrap_or(false);
            if !dry_run && !permissions.allow_property_writes {
                return Err("Property writes are disabled".into());
            }
            with_document_bridge(|bridge| bridge.apply_diff(args))
        }
        "studio_undo" => {
            if !permissions.allow_property_writes {
                return Err("Property writes are disabled".into());
            }
            with_document_bridge(|bridge| bridge.undo(args))
        }
        "studio_redo" => {
            if !permissions.allow_property_writes {
                return Err("Property writes are disabled".into());
            }
            with_document_bridge(|bridge| bridge.redo(args))
        }
        _ => Err(format!("Unknown studio tool: {name}")),
    }
}

fn is_input(name: &str) -> bool {
    matches!(
        name,
        "click"
            | "type_text"
            | "press_key"
            | "window_keyboard"
            | "scroll"
            | "invoke_pattern"
            | "simulate_input"
    )
}

fn input_result(
    name: &str,
    object: &Ref<FerroObject>,
    args: &Value,
    permissions: Permissions,
) -> InspectResult {
    if name == "window_keyboard" {
        return keyboard::window_input(object, args);
    }
    if name == "simulate_input" {
        return headless_input::simulate_input(object, args);
    }
    input::execute(name, object, args, permissions)?;
    Ok(json!({"ok":true}))
}

fn catch(f: impl FnOnce() -> InspectResult) -> InspectResult {
    // Boundary (#567): a tool reaches application code (property changed and input handlers);
    // its panic answers the tool with an error. Arguments are validated before, so no expected
    // error travels here. Isolating the application needs a build that unwinds (`dev`, `release` or
    // `dist-unwind` profile).
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).unwrap_or_else(|error| {
        let message = error
            .downcast_ref::<String>()
            .map(String::as_str)
            .or_else(|| error.downcast_ref::<&str>().copied())
            .unwrap_or("UI operation panicked");
        Err(message.to_owned())
    })
}

fn properties_json(object: &FerroObject, filter: Option<&Value>) -> Value {
    let names = filter.and_then(Value::as_array);
    Value::Array(
        Inspector::properties(object)
            .into_iter()
            .filter(|p| names.is_none_or(|names| names.iter().any(|n| n == &p.name)))
            .map(|p| {
                json!({"name":p.name,"type":p.property.property_type_name(),"value":boxed(Some(p.value.clone())),"read_only":p.read_only,"priority":p.priority_name(),"binding":p.has_binding,"overridden_current_value":p.overridden_current_value})
            })
            .collect(),
    )
}

/// The name of the property as the tools and selectors use it: `Owner.Name` when attached.
pub fn property_name(p: &FerroProperty) -> String {
    if p.is_attached() {
        format!("{}.{}", p.owner_type().name(), p.name())
    } else {
        p.name().to_owned()
    }
}

/// The text of a value as the framework displays it.
pub fn display_value(value: Option<&BoxedValue>) -> String {
    value
        .cloned()
        .and_then(ValueTypes::normalize)
        .as_ref()
        .map(|v| ValueTypes::to_display_string(Some(v)))
        .unwrap_or_default()
}

fn rect(r: Rect) -> Value {
    json!({"x":r.x,"y":r.y,"width":r.width,"height":r.height})
}
fn boxed(value: Option<BoxedValue>) -> Value {
    let Some(value) = value.and_then(ValueTypes::normalize) else {
        return Value::Null;
    };
    macro_rules! scalar {($($t:ty),*) => {$(if let Some(v) = value.downcast_ref::<$t>() {return json!(v);})*};}
    scalar!(bool, String, i32, i64, u32, u64, usize);
    if let Some(v) = value.downcast_ref::<f64>() {
        return if v.is_finite() {
            json!(v)
        } else {
            json!(v.to_string())
        };
    }
    if let Some(v) = value.downcast_ref::<f32>() {
        return if v.is_finite() {
            json!(v)
        } else {
            json!(v.to_string())
        };
    }
    ValueTypes::try_to_string(&*value)
        .map(Value::String)
        .unwrap_or_else(|| json!({"opaque":true}))
}

// Style-only nesting and incomplete combinators panic in the framework's selector constructors
// or matcher. Validate the public grammar before constructing a selector from a remote request.
fn validate_selector(syntax: &[SelectorSyntax]) -> Result<(), String> {
    let mut term = false;
    for item in syntax {
        match item {
            SelectorSyntax::Nesting => {
                return Err("Style nesting selectors have no parent style in a query".into())
            }
            SelectorSyntax::Child
            | SelectorSyntax::Descendant
            | SelectorSyntax::Template
            | SelectorSyntax::Comma => {
                if !term {
                    return Err("Selector combinator requires a preceding selector".into());
                }
                term = false;
            }
            SelectorSyntax::Not { argument } => {
                validate_selector(argument)?;
                term = true;
            }
            _ => term = true,
        }
    }
    if !term {
        return Err("Selector requires a final selector term".into());
    }
    Ok(())
}

fn selector_references_sensitive_password_property(syntax: &[SelectorSyntax]) -> bool {
    syntax.iter().any(|item| match item {
        SelectorSyntax::Property { property, .. }
        | SelectorSyntax::AttachedProperty { property, .. } => {
            target::is_sensitive_password_property(property)
        }
        SelectorSyntax::Not { argument } => {
            selector_references_sensitive_password_property(argument)
        }
        _ => false,
    })
}

#[cfg(test)]
mod tests;
