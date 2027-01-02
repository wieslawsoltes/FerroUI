//! DRM/KMS atomic modesetting controller: universal plane discovery,
//! `IN_FORMATS` modifier blob parsing, `DRM_MODE_ATOMIC_TEST_ONLY` validation,
//! atomic modesets and non-blocking page flips, `FB_DAMAGE_CLIPS`, VRR, DPMS,
//! mode switching, and automatic fallback to legacy KMS.
//!
//! The pure state machine, capability negotiation, plane selection, and format
//! modifier parsing compile on every Unix host so they can be exercised by unit
//! tests without physical DRM hardware. Live `libdrm` calls compile under
//! `#[cfg(target_os = "linux")]`.

use super::drm::lib_drm::{
    drmModeModeInfo, drm_atomic_flags, drm_cap, drm_client_cap, drm_dpms, drm_format_modifier,
    drm_format_modifier_blob, drm_mode_object, drm_mode_rect, drm_plane_type, drm_rotation, DrmModePageFlip,
};
use crate::DrmOutputOptions;
use ferroui_geometry::SurfaceOrientation;
use std::collections::BTreeMap;
use std::io;
use std::sync::{Arc, Mutex, PoisonError};

/// Classification of a DRM universal plane (`DRM_PLANE_TYPE_*`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DrmPlaneType {
    Overlay,
    Primary,
    Cursor,
}

impl DrmPlaneType {
    pub fn from_raw(value: u64) -> Option<Self> {
        match value {
            drm_plane_type::DRM_PLANE_TYPE_OVERLAY => Some(Self::Overlay),
            drm_plane_type::DRM_PLANE_TYPE_PRIMARY => Some(Self::Primary),
            drm_plane_type::DRM_PLANE_TYPE_CURSOR => Some(Self::Cursor),
            _ => None,
        }
    }

    pub const fn as_raw(self) -> u64 {
        match self {
            Self::Overlay => drm_plane_type::DRM_PLANE_TYPE_OVERLAY,
            Self::Primary => drm_plane_type::DRM_PLANE_TYPE_PRIMARY,
            Self::Cursor => drm_plane_type::DRM_PLANE_TYPE_CURSOR,
        }
    }
}

/// Display Power Management Signaling (DPMS) state for a DRM output.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum DrmDpmsMode {
    #[default]
    On,
    Standby,
    Suspend,
    Off,
}

impl DrmDpmsMode {
    pub const fn as_raw(self) -> u64 {
        match self {
            Self::On => drm_dpms::DRM_MODE_DPMS_ON,
            Self::Standby => drm_dpms::DRM_MODE_DPMS_STANDBY,
            Self::Suspend => drm_dpms::DRM_MODE_DPMS_SUSPEND,
            Self::Off => drm_dpms::DRM_MODE_DPMS_OFF,
        }
    }

    pub const fn is_active(self) -> bool {
        matches!(self, Self::On)
    }
}

/// Capabilities negotiated with the DRM/KMS kernel driver.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DrmCapabilities {
    pub universal_planes: bool,
    pub atomic: bool,
    pub cursor_plane_hotspot: bool,
    pub addfb2_modifiers: bool,
    pub dumb_buffer: bool,
    pub prime: bool,
    pub async_page_flip: bool,
    pub atomic_async_page_flip: bool,
    pub cursor_width: u32,
    pub cursor_height: u32,
}

impl Default for DrmCapabilities {
    fn default() -> Self {
        Self {
            universal_planes: false,
            atomic: false,
            cursor_plane_hotspot: false,
            addfb2_modifiers: false,
            dumb_buffer: false,
            prime: false,
            async_page_flip: false,
            atomic_async_page_flip: false,
            cursor_width: 64,
            cursor_height: 64,
        }
    }
}

/// Parsed `IN_FORMATS` blob advertising pixel formats and DRM format modifiers
/// supported by a plane.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DrmFormatModifierSet {
    formats: Vec<u32>,
    modifiers_by_format: BTreeMap<u32, Vec<u64>>,
}

impl DrmFormatModifierSet {
    /// Constructs a modifier set directly from format/modifier pairs (useful for tests).
    pub fn from_entries(formats: Vec<u32>, modifiers_by_format: BTreeMap<u32, Vec<u64>>) -> Self {
        Self { formats, modifiers_by_format }
    }

    /// Parses a raw kernel `IN_FORMATS` property blob (`struct drm_format_modifier_blob`).
    pub fn parse_in_formats_blob(data: &[u8]) -> io::Result<Self> {
        let header_size = std::mem::size_of::<drm_format_modifier_blob>();
        if data.len() < header_size {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("IN_FORMATS blob too short ({} < {header_size})", data.len()),
            ));
        }

        let read_u32 = |offset: usize| -> u32 {
            u32::from_ne_bytes([data[offset], data[offset + 1], data[offset + 2], data[offset + 3]])
        };
        let read_u64 = |offset: usize| -> u64 {
            u64::from_ne_bytes([
                data[offset],
                data[offset + 1],
                data[offset + 2],
                data[offset + 3],
                data[offset + 4],
                data[offset + 5],
                data[offset + 6],
                data[offset + 7],
            ])
        };

        let version = read_u32(0);
        if version != 1 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("Unsupported IN_FORMATS blob version {version}"),
            ));
        }
        let count_formats = read_u32(8) as usize;
        let formats_offset = read_u32(12) as usize;
        let count_modifiers = read_u32(16) as usize;
        let modifiers_offset = read_u32(20) as usize;

        let formats_bytes = count_formats
            .checked_mul(4)
            .and_then(|n| formats_offset.checked_add(n))
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "IN_FORMATS formats array overflow"))?;
        if formats_bytes > data.len() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("IN_FORMATS formats array out of bounds ({formats_bytes} > {})", data.len()),
            ));
        }

        let mod_entry_size = std::mem::size_of::<drm_format_modifier>();
        let modifiers_bytes = count_modifiers
            .checked_mul(mod_entry_size)
            .and_then(|n| modifiers_offset.checked_add(n))
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "IN_FORMATS modifiers array overflow"))?;
        if modifiers_bytes > data.len() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("IN_FORMATS modifiers array out of bounds ({modifiers_bytes} > {})", data.len()),
            ));
        }

        let mut formats = Vec::with_capacity(count_formats);
        for i in 0..count_formats {
            formats.push(read_u32(formats_offset + i * 4));
        }

        let mut modifiers_by_format: BTreeMap<u32, Vec<u64>> = BTreeMap::new();
        for &fmt in &formats {
            modifiers_by_format.entry(fmt).or_default();
        }

        for i in 0..count_modifiers {
            let base = modifiers_offset + i * mod_entry_size;
            let mask = read_u64(base);
            let offset = read_u32(base + 8) as usize;
            let modifier = read_u64(base + 16);
            for bit in 0..64 {
                if (mask & (1u64 << bit)) != 0 {
                    if let Some(&fourcc) = formats.get(offset.saturating_add(bit)) {
                        let list = modifiers_by_format.entry(fourcc).or_default();
                        if !list.contains(&modifier) {
                            list.push(modifier);
                        }
                    }
                }
            }
        }

        Ok(Self { formats, modifiers_by_format })
    }

    pub fn is_empty(&self) -> bool {
        self.formats.is_empty()
    }

    pub fn formats(&self) -> &[u32] {
        &self.formats
    }

    pub fn supports_format(&self, fourcc: u32) -> bool {
        self.formats.contains(&fourcc)
    }

    pub fn modifiers_for(&self, fourcc: u32) -> &[u64] {
        self.modifiers_by_format.get(&fourcc).map(Vec::as_slice).unwrap_or(&[])
    }

    pub fn supports_format_modifier(&self, fourcc: u32, modifier: u64) -> bool {
        self.modifiers_for(fourcc).contains(&modifier)
    }
}

/// Metadata for a single KMS property retrieved from an object.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DrmPropertyMetadata {
    pub id: u32,
    pub name: String,
    pub value: u64,
    pub enums: Vec<(String, u64)>,
}

/// Atomic property IDs discovered on a KMS plane.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DrmPlaneProps {
    pub type_id: Option<u32>,
    pub fb_id: Option<u32>,
    pub crtc_id: Option<u32>,
    pub src_x: Option<u32>,
    pub src_y: Option<u32>,
    pub src_w: Option<u32>,
    pub src_h: Option<u32>,
    pub crtc_x: Option<u32>,
    pub crtc_y: Option<u32>,
    pub crtc_w: Option<u32>,
    pub crtc_h: Option<u32>,
    pub rotation: Option<u32>,
    pub rotation_supported_mask: u64,
    pub in_formats: Option<u32>,
    pub fb_damage_clips: Option<u32>,
    pub hotspot_x: Option<u32>,
    pub hotspot_y: Option<u32>,
    pub zpos: Option<u32>,
    pub alpha: Option<u32>,
}

impl DrmPlaneProps {
    /// Returns `true` when all standard atomic geometry & binding properties are present.
    pub fn has_required_atomic_props(&self) -> bool {
        self.fb_id.is_some()
            && self.crtc_id.is_some()
            && self.src_x.is_some()
            && self.src_y.is_some()
            && self.src_w.is_some()
            && self.src_h.is_some()
            && self.crtc_x.is_some()
            && self.crtc_y.is_some()
            && self.crtc_w.is_some()
            && self.crtc_h.is_some()
    }
}

/// Discovered DRM plane descriptor, including its atomic property IDs and supported formats.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DrmPlaneInfo {
    pub plane_id: u32,
    pub plane_type: DrmPlaneType,
    pub possible_crtcs: u32,
    pub current_crtc_id: u32,
    pub formats: Vec<u32>,
    pub format_modifiers: DrmFormatModifierSet,
    pub props: DrmPlaneProps,
}

impl DrmPlaneInfo {
    pub fn compatible_with_crtc_index(&self, crtc_index: u32) -> bool {
        let Some(bit) = 1u32.checked_shl(crtc_index) else {
            return false;
        };
        (self.possible_crtcs & bit) != 0
    }

    pub fn supports_format(&self, fourcc: u32) -> bool {
        self.formats.contains(&fourcc) || self.format_modifiers.supports_format(fourcc)
    }

    pub fn supports_format_modifier(&self, fourcc: u32, modifier: u64) -> bool {
        if !self.format_modifiers.is_empty() {
            return self.format_modifiers.supports_format_modifier(fourcc, modifier);
        }
        // When IN_FORMATS is absent, only implicit / linear modifiers are assumed for advertised formats.
        self.formats.contains(&fourcc) && (modifier == 0 || modifier == 0x00ff_ffff_ffff_ffff)
    }
}

/// Atomic property IDs discovered on a KMS CRTC.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DrmCrtcAtomicProps {
    pub active: Option<u32>,
    pub mode_id: Option<u32>,
    pub vrr_enabled: Option<u32>,
    pub out_fence_ptr: Option<u32>,
}

impl DrmCrtcAtomicProps {
    pub fn has_required_atomic_props(&self) -> bool {
        self.active.is_some() && self.mode_id.is_some()
    }
}

/// Atomic property IDs discovered on a KMS connector.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DrmConnectorAtomicProps {
    pub crtc_id: Option<u32>,
    pub dpms: Option<u32>,
    pub vrr_capable: Option<u32>,
    pub vrr_capable_value: bool,
}

impl DrmConnectorAtomicProps {
    pub fn has_required_atomic_props(&self) -> bool {
        self.crtc_id.is_some()
    }
}

/// Selected primary, cursor, and overlay planes compatible with a CRTC.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SelectedCrtcPlanes {
    pub primary: Option<DrmPlaneInfo>,
    pub cursor: Option<DrmPlaneInfo>,
    pub overlays: Vec<DrmPlaneInfo>,
}

/// Selects the best primary, cursor, and overlay planes for `(crtc_index, crtc_id)`.
///
/// Prefers planes currently bound to `crtc_id`, then deterministic lowest `plane_id`
/// among planes whose `possible_crtcs` bitmask includes `1 << crtc_index`.
pub fn select_planes_for_crtc(planes: &[DrmPlaneInfo], crtc_index: u32, crtc_id: u32) -> SelectedCrtcPlanes {
    let mut compatible: Vec<&DrmPlaneInfo> =
        planes.iter().filter(|p| p.compatible_with_crtc_index(crtc_index)).collect();
    compatible.sort_by_key(|p| (p.current_crtc_id != crtc_id, p.plane_id));

    let mut selected = SelectedCrtcPlanes::default();
    for plane in compatible {
        match plane.plane_type {
            DrmPlaneType::Primary if selected.primary.is_none() => selected.primary = Some(plane.clone()),
            DrmPlaneType::Cursor if selected.cursor.is_none() => selected.cursor = Some(plane.clone()),
            DrmPlaneType::Overlay => selected.overlays.push(plane.clone()),
            _ => {}
        }
    }
    selected
}

/// Desired plane configuration for an atomic commit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AtomicPlaneState {
    pub plane_id: u32,
    pub fb_id: u32,
    pub crtc_id: u32,
    pub src_x_16_16: u64,
    pub src_y_16_16: u64,
    pub src_w_16_16: u64,
    pub src_h_16_16: u64,
    pub crtc_x: i32,
    pub crtc_y: i32,
    pub crtc_w: u32,
    pub crtc_h: u32,
    pub rotation: Option<u64>,
    pub hotspot: Option<(i32, i32)>,
    pub damage_clips: Vec<drm_mode_rect>,
}

impl AtomicPlaneState {
    /// Full-screen 1:1 scanout configuration covering `(0, 0, width, height)`.
    pub fn fullscreen(plane_id: u32, crtc_id: u32, fb_id: u32, width: u32, height: u32) -> Self {
        Self {
            plane_id,
            fb_id,
            crtc_id,
            src_x_16_16: 0,
            src_y_16_16: 0,
            src_w_16_16: (width as u64) << 16,
            src_h_16_16: (height as u64) << 16,
            crtc_x: 0,
            crtc_y: 0,
            crtc_w: width,
            crtc_h: height,
            rotation: None,
            hotspot: None,
            damage_clips: Vec::new(),
        }
    }

    /// Positioned 1:1 plane state (used for cursor and overlay planes).
    pub fn positioned(
        plane_id: u32,
        crtc_id: u32,
        fb_id: u32,
        crtc_x: i32,
        crtc_y: i32,
        width: u32,
        height: u32,
    ) -> Self {
        Self {
            plane_id,
            fb_id,
            crtc_id,
            src_x_16_16: 0,
            src_y_16_16: 0,
            src_w_16_16: (width as u64) << 16,
            src_h_16_16: (height as u64) << 16,
            crtc_x,
            crtc_y,
            crtc_w: width,
            crtc_h: height,
            rotation: None,
            hotspot: None,
            damage_clips: Vec::new(),
        }
    }

    /// Disables a plane by clearing `FB_ID` and `CRTC_ID` to `0`.
    pub fn disabled(plane_id: u32) -> Self {
        Self {
            plane_id,
            fb_id: 0,
            crtc_id: 0,
            src_x_16_16: 0,
            src_y_16_16: 0,
            src_w_16_16: 0,
            src_h_16_16: 0,
            crtc_x: 0,
            crtc_y: 0,
            crtc_w: 0,
            crtc_h: 0,
            rotation: None,
            hotspot: None,
            damage_clips: Vec::new(),
        }
    }
}

/// A single `(object_id, property_id, value)` entry inside an atomic commit request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AtomicPropertyWrite {
    pub object_id: u32,
    pub property_id: u32,
    pub value: u64,
}

/// Telemetry counters for DRM/KMS atomic and legacy commits.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DrmAtomicStats {
    pub atomic_enabled: bool,
    pub modeset_commits: u64,
    pub atomic_page_flips: u64,
    pub legacy_page_flips: u64,
    pub cursor_only_commits: u64,
    pub test_only_checks: u64,
    pub test_only_rejections: u64,
    pub damage_clip_commits: u64,
    pub async_flip_commits: u64,
    pub vrr_enabled: bool,
    pub dpms_mode: DrmDpmsMode,
}

/// Minimal plane fields returned by `drmModeGetPlane`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RawPlaneBasic {
    pub plane_id: u32,
    pub crtc_id: u32,
    pub possible_crtcs: u32,
    pub formats: Vec<u32>,
}

/// Low-level KMS atomic and legacy operations, abstracted for unit testing without DRM hardware.
pub(crate) trait KmsAtomicOps: Send + Sync {
    fn has_atomic_symbols(&self) -> bool;
    fn set_client_cap(&self, cap: u64, value: u64) -> io::Result<()>;
    fn get_cap(&self, cap: u64) -> io::Result<u64>;
    fn list_plane_ids(&self) -> io::Result<Vec<u32>>;
    fn get_plane_basic(&self, plane_id: u32) -> io::Result<RawPlaneBasic>;
    fn get_object_properties(&self, object_id: u32, object_type: u32) -> io::Result<Vec<DrmPropertyMetadata>>;
    fn get_property_blob(&self, blob_id: u32) -> io::Result<Vec<u8>>;
    fn create_property_blob(&self, data: &[u8]) -> io::Result<u32>;
    fn destroy_property_blob(&self, blob_id: u32) -> io::Result<()>;
    fn atomic_commit(&self, writes: &[AtomicPropertyWrite], flags: u32, user_data: usize) -> io::Result<()>;
    fn legacy_set_crtc(&self, crtc_id: u32, fb_id: u32, connector_id: u32, mode: &drmModeModeInfo) -> io::Result<()>;
    fn legacy_page_flip(
        &self,
        crtc_id: u32,
        fb_id: u32,
        flags: DrmModePageFlip,
        user_data: usize,
    ) -> io::Result<()>;
    fn legacy_connector_set_property(&self, connector_id: u32, property_id: u32, value: u64) -> io::Result<()>;
}

/// Converts a `drmModeModeInfo` struct to raw native-endian bytes for `drmModeCreatePropertyBlob`.
pub(crate) fn mode_info_as_bytes(mode: &drmModeModeInfo) -> Vec<u8> {
    let size = std::mem::size_of::<drmModeModeInfo>();
    // SAFETY: `drmModeModeInfo` is `#[repr(C)]` plain-old-data with no padding holes between fields
    // (68 bytes verified by ABI layout tests in `output/drm.rs`).
    let slice = unsafe { std::slice::from_raw_parts((mode as *const drmModeModeInfo).cast::<u8>(), size) };
    slice.to_vec()
}

/// Converts a slice of `drm_mode_rect` clips to raw native-endian bytes for `FB_DAMAGE_CLIPS`.
pub(crate) fn damage_rects_as_bytes(rects: &[drm_mode_rect]) -> Vec<u8> {
    let mut out = Vec::with_capacity(std::mem::size_of_val(rects));
    for rect in rects {
        out.extend_from_slice(&rect.x1.to_ne_bytes());
        out.extend_from_slice(&rect.y1.to_ne_bytes());
        out.extend_from_slice(&rect.x2.to_ne_bytes());
        out.extend_from_slice(&rect.y2.to_ne_bytes());
    }
    out
}

fn parse_plane_props(props: &[DrmPropertyMetadata]) -> (DrmPlaneProps, Option<DrmPlaneType>, Option<u32>) {
    let mut out = DrmPlaneProps::default();
    let mut plane_type = None;
    let mut in_formats_blob_id = None;

    for prop in props {
        match prop.name.as_str() {
            "type" => {
                out.type_id = Some(prop.id);
                plane_type = DrmPlaneType::from_raw(prop.value);
            }
            "FB_ID" => out.fb_id = Some(prop.id),
            "CRTC_ID" => out.crtc_id = Some(prop.id),
            "SRC_X" => out.src_x = Some(prop.id),
            "SRC_Y" => out.src_y = Some(prop.id),
            "SRC_W" => out.src_w = Some(prop.id),
            "SRC_H" => out.src_h = Some(prop.id),
            "CRTC_X" => out.crtc_x = Some(prop.id),
            "CRTC_Y" => out.crtc_y = Some(prop.id),
            "CRTC_W" => out.crtc_w = Some(prop.id),
            "CRTC_H" => out.crtc_h = Some(prop.id),
            "rotation" => {
                out.rotation = Some(prop.id);
                let mut mask = 0u64;
                for (_, val) in &prop.enums {
                    if *val < 64 {
                        mask |= 1u64 << *val;
                    }
                }
                out.rotation_supported_mask = mask;
            }
            "IN_FORMATS" => {
                out.in_formats = Some(prop.id);
                if prop.value != 0 {
                    in_formats_blob_id = Some(prop.value as u32);
                }
            }
            "FB_DAMAGE_CLIPS" => out.fb_damage_clips = Some(prop.id),
            "HOTSPOT_X" => out.hotspot_x = Some(prop.id),
            "HOTSPOT_Y" => out.hotspot_y = Some(prop.id),
            "zpos" => out.zpos = Some(prop.id),
            "alpha" => out.alpha = Some(prop.id),
            _ => {}
        }
    }

    (out, plane_type, in_formats_blob_id)
}

fn parse_crtc_props(props: &[DrmPropertyMetadata]) -> DrmCrtcAtomicProps {
    let mut out = DrmCrtcAtomicProps::default();
    for prop in props {
        match prop.name.as_str() {
            "ACTIVE" => out.active = Some(prop.id),
            "MODE_ID" => out.mode_id = Some(prop.id),
            "VRR_ENABLED" => out.vrr_enabled = Some(prop.id),
            "OUT_FENCE_PTR" => out.out_fence_ptr = Some(prop.id),
            _ => {}
        }
    }
    out
}

fn parse_connector_props(props: &[DrmPropertyMetadata]) -> DrmConnectorAtomicProps {
    let mut out = DrmConnectorAtomicProps::default();
    for prop in props {
        match prop.name.as_str() {
            "CRTC_ID" => out.crtc_id = Some(prop.id),
            "DPMS" => out.dpms = Some(prop.id),
            "vrr_capable" => {
                out.vrr_capable = Some(prop.id);
                out.vrr_capable_value = prop.value != 0;
            }
            _ => {}
        }
    }
    out
}

fn append_plane_writes(
    writes: &mut Vec<AtomicPropertyWrite>,
    props: &DrmPlaneProps,
    state: &AtomicPlaneState,
    damage_blob_id: Option<u32>,
) -> io::Result<()> {
    let pid = state.plane_id;
    let push = |writes: &mut Vec<AtomicPropertyWrite>, prop: Option<u32>, name: &str, value: u64| -> io::Result<()> {
        let Some(id) = prop else {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                format!("DRM plane {pid} missing required atomic property {name}"),
            ));
        };
        writes.push(AtomicPropertyWrite { object_id: pid, property_id: id, value });
        Ok(())
    };

    push(writes, props.fb_id, "FB_ID", state.fb_id as u64)?;
    push(writes, props.crtc_id, "CRTC_ID", state.crtc_id as u64)?;
    push(writes, props.src_x, "SRC_X", state.src_x_16_16)?;
    push(writes, props.src_y, "SRC_Y", state.src_y_16_16)?;
    push(writes, props.src_w, "SRC_W", state.src_w_16_16)?;
    push(writes, props.src_h, "SRC_H", state.src_h_16_16)?;
    // Signed CRTC coordinates use 64-bit two's complement representation in DRM atomic properties.
    push(writes, props.crtc_x, "CRTC_X", state.crtc_x as i64 as u64)?;
    push(writes, props.crtc_y, "CRTC_Y", state.crtc_y as i64 as u64)?;
    push(writes, props.crtc_w, "CRTC_W", state.crtc_w as u64)?;
    push(writes, props.crtc_h, "CRTC_H", state.crtc_h as u64)?;

    if let (Some(rot_prop), Some(rot_val)) = (props.rotation, state.rotation) {
        if props.rotation_supported_mask == 0 || (props.rotation_supported_mask & rot_val) == rot_val {
            writes.push(AtomicPropertyWrite { object_id: pid, property_id: rot_prop, value: rot_val });
        }
    }

    if let Some((hx, hy)) = state.hotspot {
        if let (Some(hx_prop), Some(hy_prop)) = (props.hotspot_x, props.hotspot_y) {
            writes.push(AtomicPropertyWrite {
                object_id: pid,
                property_id: hx_prop,
                value: hx as i64 as u64,
            });
            writes.push(AtomicPropertyWrite {
                object_id: pid,
                property_id: hy_prop,
                value: hy as i64 as u64,
            });
        }
    }

    if let Some(damage_prop) = props.fb_damage_clips {
        // Always write FB_DAMAGE_CLIPS when supported: blob_id = 0 signals full-frame damage.
        writes.push(AtomicPropertyWrite {
            object_id: pid,
            property_id: damage_prop,
            value: damage_blob_id.unwrap_or(0) as u64,
        });
    }

    Ok(())
}

struct AtomicInner {
    mode: drmModeModeInfo,
    mode_blob_id: Option<u32>,
    active_damage_blob_id: Option<u32>,
    vrr_requested: bool,
    vrr_active: bool,
    allow_async_flip: bool,
    dpms_mode: DrmDpmsMode,
    modeset_done: bool,
    stats: DrmAtomicStats,
}

/// Thread-safe DRM/KMS atomic modesetting and presentation controller.
///
/// Manages capability negotiation, universal plane discovery, atomic property
/// commits (`TEST_ONLY`, `ALLOW_MODESET`, `NONBLOCK | PAGE_FLIP_EVENT`,
/// `FB_DAMAGE_CLIPS`, VRR, DPMS, mode switching), and seamless legacy KMS
/// fallback (`drmModeSetCrtc` / `drmModePageFlip`).
pub struct DrmAtomicController {
    ops: Arc<dyn KmsAtomicOps>,
    crtc_id: u32,
    connector_id: u32,
    capabilities: DrmCapabilities,
    atomic_enabled: bool,
    crtc_props: DrmCrtcAtomicProps,
    connector_props: DrmConnectorAtomicProps,
    planes: SelectedCrtcPlanes,
    inner: Mutex<AtomicInner>,
}

impl DrmAtomicController {
    /// Creates an atomic controller bound to a live Linux DRM card file descriptor.
    #[cfg(target_os = "linux")]
    pub fn new_linux(
        fd: i32,
        crtc_id: u32,
        crtc_index: u32,
        connector_id: u32,
        mode: drmModeModeInfo,
        options: &DrmOutputOptions,
    ) -> io::Result<Self> {
        let ops: Arc<dyn KmsAtomicOps> = Arc::new(linux_imp::LibDrmKmsAtomicOps::new(fd)?);
        Self::new_with_ops(ops, crtc_id, crtc_index, connector_id, mode, options)
    }

    /// Creates an atomic controller using an injected [`KmsAtomicOps`] backend (used by tests and Linux live path).
    pub(crate) fn new_with_ops(
        ops: Arc<dyn KmsAtomicOps>,
        crtc_id: u32,
        crtc_index: u32,
        connector_id: u32,
        mode: drmModeModeInfo,
        options: &DrmOutputOptions,
    ) -> io::Result<Self> {
        // Query passive device capabilities first (safe even in legacy mode).
        let mut caps = DrmCapabilities {
            dumb_buffer: ops.get_cap(drm_cap::DRM_CAP_DUMB_BUFFER).unwrap_or(0) != 0,
            prime: ops.get_cap(drm_cap::DRM_CAP_PRIME).unwrap_or(0) != 0,
            addfb2_modifiers: ops.get_cap(drm_cap::DRM_CAP_ADDFB2_MODIFIERS).unwrap_or(0) != 0,
            async_page_flip: ops.get_cap(drm_cap::DRM_CAP_ASYNC_PAGE_FLIP).unwrap_or(0) != 0,
            atomic_async_page_flip: ops.get_cap(drm_cap::DRM_CAP_ATOMIC_ASYNC_PAGE_FLIP).unwrap_or(0) != 0,
            ..DrmCapabilities::default()
        };
        if let Ok(w) = ops.get_cap(drm_cap::DRM_CAP_CURSOR_WIDTH) {
            if w > 0 && w <= 4096 {
                caps.cursor_width = w as u32;
            }
        }
        if let Ok(h) = ops.get_cap(drm_cap::DRM_CAP_CURSOR_HEIGHT) {
            if h > 0 && h <= 4096 {
                caps.cursor_height = h as u32;
            }
        }

        let want_atomic = options.use_atomic_modesetting.unwrap_or(true);
        let symbols_available = ops.has_atomic_symbols();

        if symbols_available {
            caps.universal_planes = ops.set_client_cap(drm_client_cap::DRM_CLIENT_CAP_UNIVERSAL_PLANES, 1).is_ok();
            if want_atomic && caps.universal_planes {
                caps.atomic = ops.set_client_cap(drm_client_cap::DRM_CLIENT_CAP_ATOMIC, 1).is_ok();
            }
            if caps.atomic {
                caps.cursor_plane_hotspot =
                    ops.set_client_cap(drm_client_cap::DRM_CLIENT_CAP_CURSOR_PLANE_HOTSPOT, 1).is_ok();
            }
        }

        let crtc_props = ops
            .get_object_properties(crtc_id, drm_mode_object::DRM_MODE_OBJECT_CRTC)
            .map(|p| parse_crtc_props(&p))
            .unwrap_or_default();
        let connector_props = ops
            .get_object_properties(connector_id, drm_mode_object::DRM_MODE_OBJECT_CONNECTOR)
            .map(|p| parse_connector_props(&p))
            .unwrap_or_default();

        let discovered_planes = if caps.universal_planes {
            discover_planes(&*ops)
        } else {
            Vec::new()
        };
        let planes = select_planes_for_crtc(&discovered_planes, crtc_index, crtc_id);

        let atomic_ready = caps.atomic
            && crtc_props.has_required_atomic_props()
            && connector_props.has_required_atomic_props()
            && planes.primary.as_ref().is_some_and(|p| p.props.has_required_atomic_props());

        let mode_blob_id = if atomic_ready {
            ops.create_property_blob(&mode_info_as_bytes(&mode)).ok()
        } else {
            None
        };
        let atomic_enabled = atomic_ready && mode_blob_id.is_some();

        let vrr_supported = crtc_props.vrr_enabled.is_some() && connector_props.vrr_capable_value;
        let vrr_active = atomic_enabled && options.enable_vrr && vrr_supported;

        let stats = DrmAtomicStats {
            atomic_enabled,
            vrr_enabled: vrr_active,
            dpms_mode: DrmDpmsMode::On,
            ..DrmAtomicStats::default()
        };

        Ok(Self {
            ops,
            crtc_id,
            connector_id,
            capabilities: caps,
            atomic_enabled,
            crtc_props,
            connector_props,
            planes,
            inner: Mutex::new(AtomicInner {
                mode,
                mode_blob_id,
                active_damage_blob_id: None,
                vrr_requested: options.enable_vrr,
                vrr_active,
                allow_async_flip: options.allow_async_flip,
                dpms_mode: DrmDpmsMode::On,
                modeset_done: false,
                stats,
            }),
        })
    }

    pub fn is_atomic(&self) -> bool {
        self.atomic_enabled
    }

    pub fn capabilities(&self) -> DrmCapabilities {
        self.capabilities
    }

    pub fn crtc_id(&self) -> u32 {
        self.crtc_id
    }

    pub fn connector_id(&self) -> u32 {
        self.connector_id
    }

    pub fn primary_plane(&self) -> Option<&DrmPlaneInfo> {
        self.planes.primary.as_ref()
    }

    pub fn cursor_plane(&self) -> Option<&DrmPlaneInfo> {
        self.planes.cursor.as_ref()
    }

    pub fn overlay_planes(&self) -> &[DrmPlaneInfo] {
        &self.planes.overlays
    }

    pub fn supports_vrr(&self) -> bool {
        self.atomic_enabled && self.crtc_props.vrr_enabled.is_some() && self.connector_props.vrr_capable_value
    }

    pub fn supports_async_flip(&self) -> bool {
        if self.atomic_enabled {
            self.capabilities.atomic_async_page_flip
        } else {
            self.capabilities.async_page_flip
        }
    }

    pub fn supports_damage_clips(&self) -> bool {
        self.atomic_enabled
            && self
                .planes
                .primary
                .as_ref()
                .is_some_and(|p| p.props.fb_damage_clips.is_some())
    }

    pub fn mode(&self) -> drmModeModeInfo {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner).mode
    }

    pub fn stats(&self) -> DrmAtomicStats {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner).stats
    }

    /// Returns the DRM `rotation` property bitmask matching `orientation` when the primary plane
    /// advertises hardware support for it.
    pub fn primary_supports_rotation(&self, orientation: SurfaceOrientation) -> Option<u64> {
        let mask = self.planes.primary.as_ref()?.props.rotation_supported_mask;
        let bit = match orientation {
            SurfaceOrientation::Rotation0 => drm_rotation::DRM_MODE_ROTATE_0,
            SurfaceOrientation::Rotation90 => drm_rotation::DRM_MODE_ROTATE_90,
            SurfaceOrientation::Rotation180 => drm_rotation::DRM_MODE_ROTATE_180,
            SurfaceOrientation::Rotation270 => drm_rotation::DRM_MODE_ROTATE_270,
        };
        if bit == drm_rotation::DRM_MODE_ROTATE_0 || (mask & bit) == bit {
            Some(bit)
        } else {
            None
        }
    }

    /// Validates whether scanning out `fb_id` (and an optional cursor plane state) on the primary
    /// plane is accepted by the KMS driver via `DRM_MODE_ATOMIC_TEST_ONLY` without mutating screen state.
    pub fn test_primary_fb(
        &self,
        fb_id: u32,
        width: u32,
        height: u32,
        cursor: Option<&AtomicPlaneState>,
    ) -> io::Result<bool> {
        self.test_planes(fb_id, width, height, &[], cursor)
    }

    /// Validates a multi-plane KMS configuration (primary plane + optional hardware overlay planes
    /// + optional cursor plane) via `DRM_MODE_ATOMIC_TEST_ONLY` without mutating screen state.
    pub fn test_planes(
        &self,
        primary_fb_id: u32,
        width: u32,
        height: u32,
        overlays: &[AtomicPlaneState],
        cursor: Option<&AtomicPlaneState>,
    ) -> io::Result<bool> {
        if !self.atomic_enabled {
            return Ok(false);
        }
        let Some(primary) = self.planes.primary.as_ref() else {
            return Ok(false);
        };

        let mut inner = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
        inner.stats.test_only_checks += 1;

        let mut writes = Vec::with_capacity(24 + overlays.len() * 12);
        let primary_state = AtomicPlaneState::fullscreen(primary.plane_id, self.crtc_id, primary_fb_id, width, height);
        append_plane_writes(&mut writes, &primary.props, &primary_state, None)?;

        for overlay_state in overlays {
            let Some(overlay_plane) = self.planes.overlays.iter().find(|p| p.plane_id == overlay_state.plane_id) else {
                inner.stats.test_only_rejections += 1;
                return Ok(false);
            };
            if !overlay_plane.props.has_required_atomic_props() {
                inner.stats.test_only_rejections += 1;
                return Ok(false);
            }
            append_plane_writes(&mut writes, &overlay_plane.props, overlay_state, None)?;
        }

        if let (Some(cursor_plane), Some(cursor_state)) = (self.planes.cursor.as_ref(), cursor) {
            if cursor_plane.props.has_required_atomic_props() {
                append_plane_writes(&mut writes, &cursor_plane.props, cursor_state, None)?;
            }
        }

        match self.ops.atomic_commit(&writes, drm_atomic_flags::DRM_MODE_ATOMIC_TEST_ONLY, 0) {
            Ok(()) => Ok(true),
            Err(_) => {
                inner.stats.test_only_rejections += 1;
                Ok(false)
            }
        }
    }

    /// Performs the initial modeset (or re-enables the CRTC) with `fb_id` on the primary plane
    /// and an optional initial cursor plane state.
    pub fn commit_modeset(&self, fb_id: u32, cursor: Option<&AtomicPlaneState>) -> io::Result<()> {
        let mut inner = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
        if !self.atomic_enabled {
            self.ops.legacy_set_crtc(self.crtc_id, fb_id, self.connector_id, &inner.mode)?;
            inner.modeset_done = true;
            inner.dpms_mode = DrmDpmsMode::On;
            inner.stats.modeset_commits += 1;
            inner.stats.dpms_mode = DrmDpmsMode::On;
            return Ok(());
        }

        let primary = self.planes.primary.as_ref().ok_or_else(|| {
            io::Error::new(io::ErrorKind::Unsupported, "Atomic modeset requires a primary DRM plane")
        })?;
        let mode_blob_id = inner.mode_blob_id.ok_or_else(|| {
            io::Error::other("Atomic modeset missing MODE_ID property blob")
        })?;

        let mut writes = Vec::with_capacity(28);
        writes.push(AtomicPropertyWrite {
            object_id: self.connector_id,
            property_id: self.connector_props.crtc_id.expect("checked in constructor"),
            value: self.crtc_id as u64,
        });
        writes.push(AtomicPropertyWrite {
            object_id: self.crtc_id,
            property_id: self.crtc_props.mode_id.expect("checked in constructor"),
            value: mode_blob_id as u64,
        });
        writes.push(AtomicPropertyWrite {
            object_id: self.crtc_id,
            property_id: self.crtc_props.active.expect("checked in constructor"),
            value: 1,
        });
        if let Some(vrr_prop) = self.crtc_props.vrr_enabled {
            if self.connector_props.vrr_capable_value {
                writes.push(AtomicPropertyWrite {
                    object_id: self.crtc_id,
                    property_id: vrr_prop,
                    value: u64::from(inner.vrr_requested),
                });
            }
        }

        let primary_state = AtomicPlaneState::fullscreen(
            primary.plane_id,
            self.crtc_id,
            fb_id,
            inner.mode.hdisplay as u32,
            inner.mode.vdisplay as u32,
        );
        append_plane_writes(&mut writes, &primary.props, &primary_state, None)?;

        if let (Some(cursor_plane), Some(cursor_state)) = (self.planes.cursor.as_ref(), cursor) {
            if cursor_plane.props.has_required_atomic_props() {
                append_plane_writes(&mut writes, &cursor_plane.props, cursor_state, None)?;
            }
        }

        self.ops
            .atomic_commit(&writes, drm_atomic_flags::DRM_MODE_ATOMIC_ALLOW_MODESET, 0)?;
        if let Some(prev_blob) = inner.active_damage_blob_id.take() {
            if prev_blob != 0 {
                let _ = self.ops.destroy_property_blob(prev_blob);
            }
        }
        inner.modeset_done = true;
        inner.dpms_mode = DrmDpmsMode::On;
        inner.vrr_active = inner.vrr_requested && self.connector_props.vrr_capable_value && self.crtc_props.vrr_enabled.is_some();
        inner.stats.modeset_commits += 1;
        inner.stats.dpms_mode = DrmDpmsMode::On;
        inner.stats.vrr_enabled = inner.vrr_active;
        Ok(())
    }

    /// Commits a steady-state non-blocking page flip (atomic when enabled, legacy otherwise).
    ///
    /// When atomic KMS is active:
    /// - Optionally attaches `FB_DAMAGE_CLIPS` if `damage_clips` is non-empty and supported.
    /// - Optionally batches a pending hardware cursor plane update into the same atomic request.
    /// - Optionally enables `DRM_MODE_PAGE_FLIP_ASYNC` when requested and supported, with automatic
    ///   synchronous-vblank retry if the driver rejects async for this frame.
    pub fn commit_page_flip(
        &self,
        fb_id: u32,
        damage_clips: &[drm_mode_rect],
        cursor: Option<&AtomicPlaneState>,
        user_data: usize,
        allow_async_override: Option<bool>,
    ) -> io::Result<()> {
        self.commit_page_flip_with_overlays(fb_id, damage_clips, &[], cursor, user_data, allow_async_override)
    }

    /// Commits a steady-state non-blocking page flip alongside zero or more hardware overlay plane
    /// states and an optional hardware cursor plane state in a single atomic request.
    pub fn commit_page_flip_with_overlays(
        &self,
        fb_id: u32,
        damage_clips: &[drm_mode_rect],
        overlays: &[AtomicPlaneState],
        cursor: Option<&AtomicPlaneState>,
        user_data: usize,
        allow_async_override: Option<bool>,
    ) -> io::Result<()> {
        let mut inner = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
        let want_async = allow_async_override.unwrap_or(inner.allow_async_flip);

        if !self.atomic_enabled {
            let mut flags = DrmModePageFlip::EVENT;
            let used_async = want_async && self.capabilities.async_page_flip;
            if used_async {
                flags = DrmModePageFlip(flags.0 | DrmModePageFlip::ASYNC.0);
            }
            let res = self.ops.legacy_page_flip(self.crtc_id, fb_id, flags, user_data);
            if res.is_err() && used_async {
                self.ops
                    .legacy_page_flip(self.crtc_id, fb_id, DrmModePageFlip::EVENT, user_data)?;
                inner.stats.legacy_page_flips += 1;
                return Ok(());
            }
            res?;
            inner.stats.legacy_page_flips += 1;
            if used_async {
                inner.stats.async_flip_commits += 1;
            }
            return Ok(());
        }

        let primary = self.planes.primary.as_ref().ok_or_else(|| {
            io::Error::new(io::ErrorKind::Unsupported, "Atomic page flip requires a primary DRM plane")
        })?;

        let new_damage_blob = if !damage_clips.is_empty() && primary.props.fb_damage_clips.is_some() {
            self.ops.create_property_blob(&damage_rects_as_bytes(damage_clips)).ok()
        } else {
            None
        };

        let mut writes = Vec::with_capacity(24 + overlays.len() * 12);
        let primary_state = AtomicPlaneState::fullscreen(
            primary.plane_id,
            self.crtc_id,
            fb_id,
            inner.mode.hdisplay as u32,
            inner.mode.vdisplay as u32,
        );
        if let Err(err) = append_plane_writes(&mut writes, &primary.props, &primary_state, new_damage_blob) {
            if let Some(blob) = new_damage_blob {
                let _ = self.ops.destroy_property_blob(blob);
            }
            return Err(err);
        }

        let mut has_extra_planes = false;
        for overlay_state in overlays {
            let Some(overlay_plane) = self.planes.overlays.iter().find(|p| p.plane_id == overlay_state.plane_id) else {
                if let Some(blob) = new_damage_blob {
                    let _ = self.ops.destroy_property_blob(blob);
                }
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!("DRM overlay plane {} is not available for CRTC {}", overlay_state.plane_id, self.crtc_id),
                ));
            };
            if let Err(err) = append_plane_writes(&mut writes, &overlay_plane.props, overlay_state, None) {
                if let Some(blob) = new_damage_blob {
                    let _ = self.ops.destroy_property_blob(blob);
                }
                return Err(err);
            }
            has_extra_planes = true;
        }

        if let (Some(cursor_plane), Some(cursor_state)) = (self.planes.cursor.as_ref(), cursor) {
            if cursor_plane.props.has_required_atomic_props() {
                if let Err(err) = append_plane_writes(&mut writes, &cursor_plane.props, cursor_state, None) {
                    if let Some(blob) = new_damage_blob {
                        let _ = self.ops.destroy_property_blob(blob);
                    }
                    return Err(err);
                }
                has_extra_planes = true;
            }
        }

        let base_flags = drm_atomic_flags::DRM_MODE_ATOMIC_NONBLOCK | drm_atomic_flags::DRM_MODE_PAGE_FLIP_EVENT;
        // Kernel forbids combining DRM_MODE_PAGE_FLIP_ASYNC with multi-plane commits on many drivers.
        let use_async = want_async && self.capabilities.atomic_async_page_flip && !has_extra_planes;
        let flags = if use_async {
            base_flags | drm_atomic_flags::DRM_MODE_PAGE_FLIP_ASYNC
        } else {
            base_flags
        };

        let mut actually_async = use_async;
        let commit_res = self.ops.atomic_commit(&writes, flags, user_data);
        let final_res = if commit_res.is_err() && use_async {
            actually_async = false;
            self.ops.atomic_commit(&writes, base_flags, user_data)
        } else {
            commit_res
        };

        match final_res {
            Ok(()) => {
                if let Some(prev_blob) = inner.active_damage_blob_id.replace(new_damage_blob.unwrap_or(0)) {
                    if prev_blob != 0 {
                        let _ = self.ops.destroy_property_blob(prev_blob);
                    }
                }
                if new_damage_blob.is_none() {
                    inner.active_damage_blob_id = None;
                } else {
                    inner.stats.damage_clip_commits += 1;
                }
                inner.stats.atomic_page_flips += 1;
                if actually_async {
                    inner.stats.async_flip_commits += 1;
                }
                Ok(())
            }
            Err(error) => {
                if let Some(blob) = new_damage_blob {
                    let _ = self.ops.destroy_property_blob(blob);
                }
                Err(error)
            }
        }
    }

    /// Updates only the hardware cursor plane in a non-blocking atomic commit (for low-latency
    /// pointer motion between application frames).
    pub fn commit_cursor_plane(&self, state: &AtomicPlaneState) -> io::Result<()> {
        self.commit_cursor_plane_with_flags(state, drm_atomic_flags::DRM_MODE_ATOMIC_NONBLOCK)
    }

    /// Updates only the hardware cursor plane synchronously (blocking), used when tearing down
    /// the cursor plane before freeing its scanout buffers.
    pub fn commit_cursor_plane_blocking(&self, state: &AtomicPlaneState) -> io::Result<()> {
        self.commit_cursor_plane_with_flags(state, 0)
    }

    fn commit_cursor_plane_with_flags(&self, state: &AtomicPlaneState, flags: u32) -> io::Result<()> {
        if !self.atomic_enabled {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "Atomic cursor plane commit requires atomic modesetting",
            ));
        }
        let cursor_plane = self.planes.cursor.as_ref().ok_or_else(|| {
            io::Error::new(io::ErrorKind::Unsupported, "No atomic cursor plane available for CRTC")
        })?;
        if !cursor_plane.props.has_required_atomic_props() {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "Cursor plane lacks required atomic properties",
            ));
        }

        let mut writes = Vec::with_capacity(14);
        append_plane_writes(&mut writes, &cursor_plane.props, state, None)?;
        self.ops.atomic_commit(&writes, flags, 0)?;

        let mut inner = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
        inner.stats.cursor_only_commits += 1;
        Ok(())
    }

    /// Transitions the connector / CRTC DPMS power state (`On`, `Standby`, `Suspend`, `Off`).
    pub fn set_dpms_mode(&self, mode: DrmDpmsMode) -> io::Result<()> {
        let mut inner = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
        if self.atomic_enabled {
            let writes = [AtomicPropertyWrite {
                object_id: self.crtc_id,
                property_id: self.crtc_props.active.expect("checked in constructor"),
                value: u64::from(mode.is_active()),
            }];
            self.ops
                .atomic_commit(&writes, drm_atomic_flags::DRM_MODE_ATOMIC_ALLOW_MODESET, 0)?;
        } else if let Some(dpms_prop) = self.connector_props.dpms {
            self.ops
                .legacy_connector_set_property(self.connector_id, dpms_prop, mode.as_raw())?;
        } else {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "Connector does not expose DPMS property",
            ));
        }

        inner.dpms_mode = mode;
        inner.stats.dpms_mode = mode;
        Ok(())
    }

    /// Enables or disables Variable Refresh Rate (`VRR_ENABLED`) on the atomic CRTC.
    /// Returns `Ok(true)` when VRR is active, `Ok(false)` when disabled or unsupported.
    pub fn set_vrr_enabled(&self, enabled: bool) -> io::Result<bool> {
        let mut inner = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
        inner.vrr_requested = enabled;
        if !self.supports_vrr() {
            inner.vrr_active = false;
            inner.stats.vrr_enabled = false;
            return Ok(false);
        }

        let vrr_prop = self.crtc_props.vrr_enabled.expect("checked by supports_vrr");
        let writes = [AtomicPropertyWrite {
            object_id: self.crtc_id,
            property_id: vrr_prop,
            value: u64::from(enabled),
        }];
        self.ops
            .atomic_commit(&writes, drm_atomic_flags::DRM_MODE_ATOMIC_ALLOW_MODESET, 0)?;
        inner.vrr_active = enabled;
        inner.stats.vrr_enabled = enabled;
        Ok(enabled)
    }

    /// Switches the CRTC to `new_mode` with `fb_id`, validating via `DRM_MODE_ATOMIC_TEST_ONLY`
    /// before committing when atomic modesetting is active.
    pub fn switch_mode(
        &self,
        new_mode: drmModeModeInfo,
        fb_id: u32,
        cursor: Option<&AtomicPlaneState>,
    ) -> io::Result<()> {
        let mut inner = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
        if !self.atomic_enabled {
            self.ops
                .legacy_set_crtc(self.crtc_id, fb_id, self.connector_id, &new_mode)?;
            inner.mode = new_mode;
            inner.modeset_done = true;
            inner.dpms_mode = DrmDpmsMode::On;
            inner.stats.modeset_commits += 1;
            inner.stats.dpms_mode = DrmDpmsMode::On;
            return Ok(());
        }

        let primary = self.planes.primary.as_ref().ok_or_else(|| {
            io::Error::new(io::ErrorKind::Unsupported, "Atomic mode switch requires a primary DRM plane")
        })?;
        let new_blob = self.ops.create_property_blob(&mode_info_as_bytes(&new_mode))?;

        let mut writes = Vec::with_capacity(28);
        writes.push(AtomicPropertyWrite {
            object_id: self.connector_id,
            property_id: self.connector_props.crtc_id.expect("checked in constructor"),
            value: self.crtc_id as u64,
        });
        writes.push(AtomicPropertyWrite {
            object_id: self.crtc_id,
            property_id: self.crtc_props.mode_id.expect("checked in constructor"),
            value: new_blob as u64,
        });
        writes.push(AtomicPropertyWrite {
            object_id: self.crtc_id,
            property_id: self.crtc_props.active.expect("checked in constructor"),
            value: 1,
        });
        if let Some(vrr_prop) = self.crtc_props.vrr_enabled {
            if self.connector_props.vrr_capable_value {
                writes.push(AtomicPropertyWrite {
                    object_id: self.crtc_id,
                    property_id: vrr_prop,
                    value: u64::from(inner.vrr_requested),
                });
            }
        }

        let primary_state = AtomicPlaneState::fullscreen(
            primary.plane_id,
            self.crtc_id,
            fb_id,
            new_mode.hdisplay as u32,
            new_mode.vdisplay as u32,
        );
        if let Err(err) = append_plane_writes(&mut writes, &primary.props, &primary_state, None) {
            let _ = self.ops.destroy_property_blob(new_blob);
            return Err(err);
        }
        if let (Some(cursor_plane), Some(cursor_state)) = (self.planes.cursor.as_ref(), cursor) {
            if cursor_plane.props.has_required_atomic_props() {
                if let Err(err) = append_plane_writes(&mut writes, &cursor_plane.props, cursor_state, None) {
                    let _ = self.ops.destroy_property_blob(new_blob);
                    return Err(err);
                }
            }
        }

        inner.stats.test_only_checks += 1;
        let test_flags = drm_atomic_flags::DRM_MODE_ATOMIC_TEST_ONLY | drm_atomic_flags::DRM_MODE_ATOMIC_ALLOW_MODESET;
        if let Err(err) = self.ops.atomic_commit(&writes, test_flags, 0) {
            inner.stats.test_only_rejections += 1;
            let _ = self.ops.destroy_property_blob(new_blob);
            return Err(err);
        }

        if let Err(err) = self
            .ops
            .atomic_commit(&writes, drm_atomic_flags::DRM_MODE_ATOMIC_ALLOW_MODESET, 0)
        {
            let _ = self.ops.destroy_property_blob(new_blob);
            return Err(err);
        }

        if let Some(old_blob) = inner.mode_blob_id.replace(new_blob) {
            let _ = self.ops.destroy_property_blob(old_blob);
        }
        if let Some(prev_blob) = inner.active_damage_blob_id.take() {
            if prev_blob != 0 {
                let _ = self.ops.destroy_property_blob(prev_blob);
            }
        }
        inner.mode = new_mode;
        inner.modeset_done = true;
        inner.dpms_mode = DrmDpmsMode::On;
        inner.vrr_active =
            inner.vrr_requested && self.connector_props.vrr_capable_value && self.crtc_props.vrr_enabled.is_some();
        inner.stats.modeset_commits += 1;
        inner.stats.dpms_mode = DrmDpmsMode::On;
        inner.stats.vrr_enabled = inner.vrr_active;
        Ok(())
    }
}

impl Drop for DrmAtomicController {
    fn drop(&mut self) {
        let mut inner = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(blob) = inner.active_damage_blob_id.take() {
            if blob != 0 {
                let _ = self.ops.destroy_property_blob(blob);
            }
        }
        if let Some(blob) = inner.mode_blob_id.take() {
            if blob != 0 {
                let _ = self.ops.destroy_property_blob(blob);
            }
        }
    }
}

fn discover_planes(ops: &dyn KmsAtomicOps) -> Vec<DrmPlaneInfo> {
    let Ok(plane_ids) = ops.list_plane_ids() else {
        return Vec::new();
    };
    let mut planes = Vec::with_capacity(plane_ids.len());
    for plane_id in plane_ids {
        let Ok(basic) = ops.get_plane_basic(plane_id) else {
            continue;
        };
        let Ok(prop_meta) = ops.get_object_properties(plane_id, drm_mode_object::DRM_MODE_OBJECT_PLANE) else {
            continue;
        };
        let (props, plane_type, in_formats_blob_id) = parse_plane_props(&prop_meta);
        let Some(plane_type) = plane_type else {
            continue;
        };
        let format_modifiers = in_formats_blob_id
            .and_then(|blob_id| ops.get_property_blob(blob_id).ok())
            .and_then(|bytes| DrmFormatModifierSet::parse_in_formats_blob(&bytes).ok())
            .unwrap_or_default();

        planes.push(DrmPlaneInfo {
            plane_id: basic.plane_id,
            plane_type,
            possible_crtcs: basic.possible_crtcs,
            current_crtc_id: basic.crtc_id,
            formats: basic.formats,
            format_modifiers,
            props,
        });
    }
    planes
}

#[cfg(target_os = "linux")]
mod linux_imp {
    use super::*;
    use crate::output::drm::lib_drm::LibDrm;
    use std::ffi::{c_void, CStr};

    pub(crate) struct LibDrmKmsAtomicOps {
        fd: i32,
        lib: &'static LibDrm,
    }

    impl LibDrmKmsAtomicOps {
        pub(crate) fn new(fd: i32) -> io::Result<Self> {
            Ok(Self { fd, lib: LibDrm::get()? })
        }
    }

    fn c_name_to_string(buf: &[std::ffi::c_char; 32]) -> String {
        let bytes: Vec<u8> = buf.iter().map(|&c| c as u8).collect();
        match CStr::from_bytes_until_nul(&bytes) {
            Ok(s) => s.to_string_lossy().into_owned(),
            Err(_) => String::from_utf8_lossy(&bytes).into_owned(),
        }
    }

    fn rc_to_io(rc: std::ffi::c_int, name: &str) -> io::Result<()> {
        if rc == 0 {
            return Ok(());
        }
        let os_err = io::Error::last_os_error();
        if os_err.raw_os_error().unwrap_or(0) != 0 {
            Err(io::Error::new(os_err.kind(), format!("{name} failed ({rc}): {os_err}")))
        } else {
            Err(io::Error::from_raw_os_error(-rc))
        }
    }

    impl KmsAtomicOps for LibDrmKmsAtomicOps {
        fn has_atomic_symbols(&self) -> bool {
            self.lib.atomic.has_atomic_symbols()
        }

        fn set_client_cap(&self, cap: u64, value: u64) -> io::Result<()> {
            // SAFETY: open DRM card descriptor and valid client capability constants.
            let rc = unsafe { self.lib.drm_set_client_cap(self.fd, cap, value) };
            rc_to_io(rc, "drmSetClientCap")
        }

        fn get_cap(&self, cap: u64) -> io::Result<u64> {
            let mut value = 0u64;
            // SAFETY: open DRM card descriptor and valid output pointer.
            let rc = unsafe { self.lib.drm_get_cap(self.fd, cap, &mut value) };
            rc_to_io(rc, "drmGetCap")?;
            Ok(value)
        }

        fn list_plane_ids(&self) -> io::Result<Vec<u32>> {
            let Some(get_res) = self.lib.atomic.drm_mode_get_plane_resources else {
                return Err(io::Error::new(io::ErrorKind::Unsupported, "drmModeGetPlaneResources unavailable"));
            };
            let Some(free_res) = self.lib.atomic.drm_mode_free_plane_resources else {
                return Err(io::Error::new(io::ErrorKind::Unsupported, "drmModeFreePlaneResources unavailable"));
            };

            // SAFETY: open DRM fd; returned pointer is freed once before returning.
            let res = unsafe { get_res(self.fd) };
            if res.is_null() {
                return Err(io::Error::last_os_error());
            }
            // SAFETY: `res` is non-null and its `planes` array holds `count_planes` elements.
            let ids = unsafe {
                let r = &*res;
                let mut v = Vec::with_capacity(r.count_planes as usize);
                if !r.planes.is_null() {
                    for i in 0..r.count_planes as usize {
                        v.push(*r.planes.add(i));
                    }
                }
                free_res(res);
                v
            };
            Ok(ids)
        }

        fn get_plane_basic(&self, plane_id: u32) -> io::Result<RawPlaneBasic> {
            let Some(get_plane) = self.lib.atomic.drm_mode_get_plane else {
                return Err(io::Error::new(io::ErrorKind::Unsupported, "drmModeGetPlane unavailable"));
            };
            let Some(free_plane) = self.lib.atomic.drm_mode_free_plane else {
                return Err(io::Error::new(io::ErrorKind::Unsupported, "drmModeFreePlane unavailable"));
            };

            // SAFETY: open DRM fd and plane_id; returned pointer is freed once.
            let plane = unsafe { get_plane(self.fd, plane_id) };
            if plane.is_null() {
                return Err(io::Error::last_os_error());
            }
            // SAFETY: `plane` is non-null and its `formats` array has `count_formats` elements.
            let basic = unsafe {
                let p = &*plane;
                let mut formats = Vec::with_capacity(p.count_formats as usize);
                if !p.formats.is_null() {
                    for i in 0..p.count_formats as usize {
                        formats.push(*p.formats.add(i));
                    }
                }
                let out = RawPlaneBasic {
                    plane_id: p.plane_id,
                    crtc_id: p.crtc_id,
                    possible_crtcs: p.possible_crtcs,
                    formats,
                };
                free_plane(plane);
                out
            };
            Ok(basic)
        }

        fn get_object_properties(&self, object_id: u32, object_type: u32) -> io::Result<Vec<DrmPropertyMetadata>> {
            let (Some(get_obj), Some(free_obj), Some(get_prop), Some(free_prop)) = (
                self.lib.atomic.drm_mode_object_get_properties,
                self.lib.atomic.drm_mode_free_object_properties,
                self.lib.atomic.drm_mode_get_property,
                self.lib.atomic.drm_mode_free_property,
            ) else {
                return Err(io::Error::new(
                    io::ErrorKind::Unsupported,
                    "drmModeObjectGetProperties unavailable",
                ));
            };

            // SAFETY: open DRM fd; returned property table is freed once.
            let obj_props = unsafe { get_obj(self.fd, object_id, object_type) };
            if obj_props.is_null() {
                return Err(io::Error::last_os_error());
            }

            let mut out = Vec::new();
            // SAFETY: `obj_props` is valid until `free_obj`; arrays have length `count_props`.
            unsafe {
                let op = &*obj_props;
                if !op.props.is_null() && !op.prop_values.is_null() {
                    out.reserve(op.count_props as usize);
                    for i in 0..op.count_props as usize {
                        let prop_id = *op.props.add(i);
                        let value = *op.prop_values.add(i);
                        let prop = get_prop(self.fd, prop_id);
                        if prop.is_null() {
                            continue;
                        }
                        let p = &*prop;
                        let name = c_name_to_string(&p.name);
                        let mut enums = Vec::new();
                        if !p.enums.is_null() && p.count_enums > 0 {
                            enums.reserve(p.count_enums as usize);
                            for e in 0..p.count_enums as usize {
                                let item = &*p.enums.add(e);
                                enums.push((c_name_to_string(&item.name), item.value));
                            }
                        }
                        out.push(DrmPropertyMetadata { id: prop_id, name, value, enums });
                        free_prop(prop);
                    }
                }
                free_obj(obj_props);
            }
            Ok(out)
        }

        fn get_property_blob(&self, blob_id: u32) -> io::Result<Vec<u8>> {
            let (Some(get_blob), Some(free_blob)) = (
                self.lib.atomic.drm_mode_get_property_blob,
                self.lib.atomic.drm_mode_free_property_blob,
            ) else {
                return Err(io::Error::new(io::ErrorKind::Unsupported, "drmModeGetPropertyBlob unavailable"));
            };

            // SAFETY: open DRM fd; returned blob is freed once.
            let blob = unsafe { get_blob(self.fd, blob_id) };
            if blob.is_null() {
                return Err(io::Error::last_os_error());
            }
            // SAFETY: `blob` is non-null and `data` points to `length` readable bytes.
            let bytes = unsafe {
                let b = &*blob;
                let data = if !b.data.is_null() && b.length > 0 {
                    std::slice::from_raw_parts(b.data.cast::<u8>(), b.length as usize).to_vec()
                } else {
                    Vec::new()
                };
                free_blob(blob);
                data
            };
            Ok(bytes)
        }

        fn create_property_blob(&self, data: &[u8]) -> io::Result<u32> {
            let Some(create_blob) = self.lib.atomic.drm_mode_create_property_blob else {
                return Err(io::Error::new(
                    io::ErrorKind::Unsupported,
                    "drmModeCreatePropertyBlob unavailable",
                ));
            };
            let mut blob_id = 0u32;
            // SAFETY: `data` is readable for `data.len()` bytes and `blob_id` is writable.
            let rc = unsafe { create_blob(self.fd, data.as_ptr().cast::<c_void>(), data.len(), &mut blob_id) };
            rc_to_io(rc, "drmModeCreatePropertyBlob")?;
            Ok(blob_id)
        }

        fn destroy_property_blob(&self, blob_id: u32) -> io::Result<()> {
            let Some(destroy_blob) = self.lib.atomic.drm_mode_destroy_property_blob else {
                return Err(io::Error::new(
                    io::ErrorKind::Unsupported,
                    "drmModeDestroyPropertyBlob unavailable",
                ));
            };
            // SAFETY: open DRM fd and blob ID previously created by `create_property_blob`.
            let rc = unsafe { destroy_blob(self.fd, blob_id) };
            rc_to_io(rc, "drmModeDestroyPropertyBlob")
        }

        fn atomic_commit(&self, writes: &[AtomicPropertyWrite], flags: u32, user_data: usize) -> io::Result<()> {
            let (Some(alloc), Some(free), Some(add_prop), Some(commit)) = (
                self.lib.atomic.drm_mode_atomic_alloc,
                self.lib.atomic.drm_mode_atomic_free,
                self.lib.atomic.drm_mode_atomic_add_property,
                self.lib.atomic.drm_mode_atomic_commit,
            ) else {
                return Err(io::Error::new(io::ErrorKind::Unsupported, "drmModeAtomicCommit unavailable"));
            };

            // SAFETY: allocates a fresh `drmModeAtomicReq`, freed unconditionally below.
            let req = unsafe { alloc() };
            if req.is_null() {
                return Err(io::Error::new(io::ErrorKind::OutOfMemory, "drmModeAtomicAlloc failed"));
            }

            let mut result = Ok(());
            for write in writes {
                // SAFETY: `req` is live; adding property value to atomic request.
                let rc = unsafe { add_prop(req, write.object_id, write.property_id, write.value) };
                if rc < 0 {
                    result = rc_to_io(rc, "drmModeAtomicAddProperty");
                    break;
                }
            }

            if result.is_ok() {
                // SAFETY: `req` is fully populated; `user_data` is caller-provided page-flip token.
                let rc = unsafe { commit(self.fd, req, flags, user_data as *mut c_void) };
                result = rc_to_io(rc, "drmModeAtomicCommit");
            }

            // SAFETY: `req` was allocated above and is freed exactly once.
            unsafe { free(req) };
            result
        }

        fn legacy_set_crtc(
            &self,
            crtc_id: u32,
            fb_id: u32,
            connector_id: u32,
            mode: &drmModeModeInfo,
        ) -> io::Result<()> {
            let mut conn = connector_id;
            let mut mode_copy = *mode;
            // SAFETY: valid DRM fd, stack connector array of length 1, and mode struct.
            let rc = unsafe {
                self.lib
                    .drm_mode_set_crtc(self.fd, crtc_id, fb_id, 0, 0, &mut conn, 1, &mut mode_copy)
            };
            rc_to_io(rc, "drmModeSetCrtc")
        }

        fn legacy_page_flip(
            &self,
            crtc_id: u32,
            fb_id: u32,
            flags: DrmModePageFlip,
            user_data: usize,
        ) -> io::Result<()> {
            // SAFETY: valid DRM fd, CRTC/FB IDs, and caller-provided flip callback token.
            let rc = unsafe {
                self.lib
                    .drm_mode_page_flip(self.fd, crtc_id, fb_id, flags, user_data as *mut c_void)
            };
            rc_to_io(rc, "drmModePageFlip")
        }

        fn legacy_connector_set_property(&self, connector_id: u32, property_id: u32, value: u64) -> io::Result<()> {
            // SAFETY: valid DRM fd and connector property ID.
            let rc = unsafe {
                self.lib
                    .drm_mode_connector_set_property(self.fd, connector_id, property_id, value)
            };
            rc_to_io(rc, "drmModeConnectorSetProperty")
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::output::drm::lib_drm::{drm_rotation, gbm_color_formats};
    use crate::output::drm_bindings::tests::mode;
    use std::collections::HashMap;

    #[derive(Clone, Debug, PartialEq, Eq)]
    pub(crate) struct RecordedAtomicCommit {
        pub writes: Vec<AtomicPropertyWrite>,
        pub flags: u32,
        pub user_data: usize,
    }

    #[derive(Default)]
    pub(crate) struct MockKmsState {
        pub has_symbols: bool,
        pub allow_universal_planes: bool,
        pub allow_atomic: bool,
        pub allow_cursor_hotspot: bool,
        pub caps: HashMap<u64, u64>,
        pub planes: Vec<RawPlaneBasic>,
        pub object_props: HashMap<(u32, u32), Vec<DrmPropertyMetadata>>,
        pub blobs: HashMap<u32, Vec<u8>>,
        pub next_blob_id: u32,
        pub destroyed_blobs: Vec<u32>,
        pub atomic_commits: Vec<RecordedAtomicCommit>,
        pub legacy_set_crtcs: Vec<(u32, u32, u32, u16, u16)>,
        pub legacy_flips: Vec<(u32, u32, u32, usize)>,
        pub legacy_connector_props: Vec<(u32, u32, u64)>,
        pub reject_test_only_fbs: Vec<u32>,
        pub reject_async_flips: bool,
        pub fail_atomic_commit: bool,
    }

    pub(crate) struct MockKmsAtomicOps {
        pub state: Mutex<MockKmsState>,
    }

    impl MockKmsAtomicOps {
        pub(crate) fn new_atomic_ready() -> Arc<Self> {
            let mut state = MockKmsState {
                has_symbols: true,
                allow_universal_planes: true,
                allow_atomic: true,
                allow_cursor_hotspot: true,
                next_blob_id: 500,
                ..Default::default()
            };
            state.caps.insert(drm_cap::DRM_CAP_DUMB_BUFFER, 1);
            state.caps.insert(drm_cap::DRM_CAP_PRIME, 1);
            state.caps.insert(drm_cap::DRM_CAP_ADDFB2_MODIFIERS, 1);
            state.caps.insert(drm_cap::DRM_CAP_ASYNC_PAGE_FLIP, 1);
            state.caps.insert(drm_cap::DRM_CAP_ATOMIC_ASYNC_PAGE_FLIP, 1);
            state.caps.insert(drm_cap::DRM_CAP_CURSOR_WIDTH, 64);
            state.caps.insert(drm_cap::DRM_CAP_CURSOR_HEIGHT, 64);

            // Build a valid IN_FORMATS blob for XRGB8888 + ARGB8888 with LINEAR (0) and AFBC modifier.
            let in_formats_blob = build_test_in_formats_blob(
                &[gbm_color_formats::GBM_FORMAT_XRGB8888, gbm_color_formats::GBM_FORMAT_ARGB8888],
                &[(0b11, 0, 0), (0b01, 0, 0x0800_0000_0000_0001)],
            );
            state.blobs.insert(900, in_formats_blob);

            // Planes: 31 primary (crtc 10), 32 cursor (crtc 10), 33 overlay (crtc 10), 34 primary (other crtc).
            state.planes = vec![
                RawPlaneBasic {
                    plane_id: 34,
                    crtc_id: 11,
                    possible_crtcs: 0b10,
                    formats: vec![gbm_color_formats::GBM_FORMAT_XRGB8888],
                },
                RawPlaneBasic {
                    plane_id: 31,
                    crtc_id: 10,
                    possible_crtcs: 0b01,
                    formats: vec![gbm_color_formats::GBM_FORMAT_XRGB8888, gbm_color_formats::GBM_FORMAT_ARGB8888],
                },
                RawPlaneBasic {
                    plane_id: 32,
                    crtc_id: 10,
                    possible_crtcs: 0b01,
                    formats: vec![gbm_color_formats::GBM_FORMAT_ARGB8888],
                },
                RawPlaneBasic {
                    plane_id: 33,
                    crtc_id: 0,
                    possible_crtcs: 0b11,
                    formats: vec![gbm_color_formats::GBM_FORMAT_XRGB8888],
                },
            ];

            let standard_plane_props = |base: u32, plane_type: u64, with_damage: bool, with_hotspot: bool| {
                let mut props = vec![
                    DrmPropertyMetadata { id: base + 1, name: "type".into(), value: plane_type, enums: vec![] },
                    DrmPropertyMetadata { id: base + 2, name: "FB_ID".into(), value: 0, enums: vec![] },
                    DrmPropertyMetadata { id: base + 3, name: "CRTC_ID".into(), value: 0, enums: vec![] },
                    DrmPropertyMetadata { id: base + 4, name: "SRC_X".into(), value: 0, enums: vec![] },
                    DrmPropertyMetadata { id: base + 5, name: "SRC_Y".into(), value: 0, enums: vec![] },
                    DrmPropertyMetadata { id: base + 6, name: "SRC_W".into(), value: 0, enums: vec![] },
                    DrmPropertyMetadata { id: base + 7, name: "SRC_H".into(), value: 0, enums: vec![] },
                    DrmPropertyMetadata { id: base + 8, name: "CRTC_X".into(), value: 0, enums: vec![] },
                    DrmPropertyMetadata { id: base + 9, name: "CRTC_Y".into(), value: 0, enums: vec![] },
                    DrmPropertyMetadata { id: base + 10, name: "CRTC_W".into(), value: 0, enums: vec![] },
                    DrmPropertyMetadata { id: base + 11, name: "CRTC_H".into(), value: 0, enums: vec![] },
                    DrmPropertyMetadata {
                        id: base + 12,
                        name: "rotation".into(),
                        value: drm_rotation::DRM_MODE_ROTATE_0,
                        enums: vec![
                            ("rotate-0".into(), 0),
                            ("rotate-90".into(), 1),
                            ("rotate-180".into(), 2),
                            ("rotate-270".into(), 3),
                        ],
                    },
                    DrmPropertyMetadata { id: base + 13, name: "IN_FORMATS".into(), value: 900, enums: vec![] },
                ];
                if with_damage {
                    props.push(DrmPropertyMetadata {
                        id: base + 14,
                        name: "FB_DAMAGE_CLIPS".into(),
                        value: 0,
                        enums: vec![],
                    });
                }
                if with_hotspot {
                    props.push(DrmPropertyMetadata { id: base + 15, name: "HOTSPOT_X".into(), value: 0, enums: vec![] });
                    props.push(DrmPropertyMetadata { id: base + 16, name: "HOTSPOT_Y".into(), value: 0, enums: vec![] });
                }
                props
            };

            state.object_props.insert(
                (31, drm_mode_object::DRM_MODE_OBJECT_PLANE),
                standard_plane_props(100, drm_plane_type::DRM_PLANE_TYPE_PRIMARY, true, false),
            );
            state.object_props.insert(
                (32, drm_mode_object::DRM_MODE_OBJECT_PLANE),
                standard_plane_props(200, drm_plane_type::DRM_PLANE_TYPE_CURSOR, false, true),
            );
            state.object_props.insert(
                (33, drm_mode_object::DRM_MODE_OBJECT_PLANE),
                standard_plane_props(300, drm_plane_type::DRM_PLANE_TYPE_OVERLAY, false, false),
            );
            state.object_props.insert(
                (34, drm_mode_object::DRM_MODE_OBJECT_PLANE),
                standard_plane_props(400, drm_plane_type::DRM_PLANE_TYPE_PRIMARY, false, false),
            );

            state.object_props.insert(
                (10, drm_mode_object::DRM_MODE_OBJECT_CRTC),
                vec![
                    DrmPropertyMetadata { id: 50, name: "ACTIVE".into(), value: 1, enums: vec![] },
                    DrmPropertyMetadata { id: 51, name: "MODE_ID".into(), value: 0, enums: vec![] },
                    DrmPropertyMetadata { id: 52, name: "VRR_ENABLED".into(), value: 0, enums: vec![] },
                ],
            );
            state.object_props.insert(
                (20, drm_mode_object::DRM_MODE_OBJECT_CONNECTOR),
                vec![
                    DrmPropertyMetadata { id: 60, name: "CRTC_ID".into(), value: 10, enums: vec![] },
                    DrmPropertyMetadata { id: 61, name: "DPMS".into(), value: 0, enums: vec![] },
                    DrmPropertyMetadata { id: 62, name: "vrr_capable".into(), value: 1, enums: vec![] },
                ],
            );

            Arc::new(Self { state: Mutex::new(state) })
        }
    }

    pub(crate) fn build_test_in_formats_blob(formats: &[u32], modifiers: &[(u64, u32, u64)]) -> Vec<u8> {
        let header_size = 24u32;
        let formats_offset = header_size;
        let modifiers_offset = formats_offset + (formats.len() as u32) * 4;
        let mut out = Vec::new();
        out.extend_from_slice(&1u32.to_ne_bytes()); // version
        out.extend_from_slice(&0u32.to_ne_bytes()); // flags
        out.extend_from_slice(&(formats.len() as u32).to_ne_bytes());
        out.extend_from_slice(&formats_offset.to_ne_bytes());
        out.extend_from_slice(&(modifiers.len() as u32).to_ne_bytes());
        out.extend_from_slice(&modifiers_offset.to_ne_bytes());
        for &f in formats {
            out.extend_from_slice(&f.to_ne_bytes());
        }
        for &(mask, offset, modifier) in modifiers {
            out.extend_from_slice(&mask.to_ne_bytes());
            out.extend_from_slice(&offset.to_ne_bytes());
            out.extend_from_slice(&0u32.to_ne_bytes());
            out.extend_from_slice(&modifier.to_ne_bytes());
        }
        out
    }

    impl KmsAtomicOps for MockKmsAtomicOps {
        fn has_atomic_symbols(&self) -> bool {
            self.state.lock().unwrap().has_symbols
        }

        fn set_client_cap(&self, cap: u64, _value: u64) -> io::Result<()> {
            let st = self.state.lock().unwrap();
            let ok = match cap {
                drm_client_cap::DRM_CLIENT_CAP_UNIVERSAL_PLANES => st.allow_universal_planes,
                drm_client_cap::DRM_CLIENT_CAP_ATOMIC => st.allow_atomic,
                drm_client_cap::DRM_CLIENT_CAP_CURSOR_PLANE_HOTSPOT => st.allow_cursor_hotspot,
                _ => false,
            };
            if ok {
                Ok(())
            } else {
                Err(io::Error::new(io::ErrorKind::Unsupported, format!("cap {cap} rejected")))
            }
        }

        fn get_cap(&self, cap: u64) -> io::Result<u64> {
            self.state
                .lock()
                .unwrap()
                .caps
                .get(&cap)
                .copied()
                .ok_or_else(|| io::Error::new(io::ErrorKind::Unsupported, "unknown cap"))
        }

        fn list_plane_ids(&self) -> io::Result<Vec<u32>> {
            Ok(self.state.lock().unwrap().planes.iter().map(|p| p.plane_id).collect())
        }

        fn get_plane_basic(&self, plane_id: u32) -> io::Result<RawPlaneBasic> {
            self.state
                .lock()
                .unwrap()
                .planes
                .iter()
                .find(|p| p.plane_id == plane_id)
                .cloned()
                .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "plane not found"))
        }

        fn get_object_properties(&self, object_id: u32, object_type: u32) -> io::Result<Vec<DrmPropertyMetadata>> {
            self.state
                .lock()
                .unwrap()
                .object_props
                .get(&(object_id, object_type))
                .cloned()
                .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "object props not found"))
        }

        fn get_property_blob(&self, blob_id: u32) -> io::Result<Vec<u8>> {
            self.state
                .lock()
                .unwrap()
                .blobs
                .get(&blob_id)
                .cloned()
                .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "blob not found"))
        }

        fn create_property_blob(&self, data: &[u8]) -> io::Result<u32> {
            let mut st = self.state.lock().unwrap();
            let id = st.next_blob_id;
            st.next_blob_id += 1;
            st.blobs.insert(id, data.to_vec());
            Ok(id)
        }

        fn destroy_property_blob(&self, blob_id: u32) -> io::Result<()> {
            let mut st = self.state.lock().unwrap();
            st.blobs.remove(&blob_id);
            st.destroyed_blobs.push(blob_id);
            Ok(())
        }

        fn atomic_commit(&self, writes: &[AtomicPropertyWrite], flags: u32, user_data: usize) -> io::Result<()> {
            let mut st = self.state.lock().unwrap();
            if st.fail_atomic_commit {
                return Err(io::Error::other("injected atomic failure"));
            }
            if (flags & drm_atomic_flags::DRM_MODE_PAGE_FLIP_ASYNC) != 0 && st.reject_async_flips {
                return Err(io::Error::new(io::ErrorKind::InvalidInput, "async flip rejected"));
            }
            if (flags & drm_atomic_flags::DRM_MODE_ATOMIC_TEST_ONLY) != 0 {
                for w in writes {
                    if w.property_id == 102 && st.reject_test_only_fbs.contains(&(w.value as u32)) {
                        return Err(io::Error::new(io::ErrorKind::InvalidInput, "FB rejected by TEST_ONLY"));
                    }
                }
            }
            st.atomic_commits.push(RecordedAtomicCommit {
                writes: writes.to_vec(),
                flags,
                user_data,
            });
            Ok(())
        }

        fn legacy_set_crtc(
            &self,
            crtc_id: u32,
            fb_id: u32,
            connector_id: u32,
            mode: &drmModeModeInfo,
        ) -> io::Result<()> {
            self.state
                .lock()
                .unwrap()
                .legacy_set_crtcs
                .push((crtc_id, fb_id, connector_id, mode.hdisplay, mode.vdisplay));
            Ok(())
        }

        fn legacy_page_flip(
            &self,
            crtc_id: u32,
            fb_id: u32,
            flags: DrmModePageFlip,
            user_data: usize,
        ) -> io::Result<()> {
            let mut st = self.state.lock().unwrap();
            if (flags.0 & DrmModePageFlip::ASYNC.0) != 0 && st.reject_async_flips {
                return Err(io::Error::new(io::ErrorKind::InvalidInput, "legacy async rejected"));
            }
            st.legacy_flips.push((crtc_id, fb_id, flags.0, user_data));
            Ok(())
        }

        fn legacy_connector_set_property(&self, connector_id: u32, property_id: u32, value: u64) -> io::Result<()> {
            self.state
                .lock()
                .unwrap()
                .legacy_connector_props
                .push((connector_id, property_id, value));
            Ok(())
        }
    }

    #[test]
    fn parses_in_formats_blob_and_rejects_corrupt_blobs() {
        let blob = build_test_in_formats_blob(
            &[gbm_color_formats::GBM_FORMAT_XRGB8888, gbm_color_formats::GBM_FORMAT_ARGB8888],
            &[(0b11, 0, 0), (0b10, 0, 0x0100_0000_0000_0001)],
        );
        let set = DrmFormatModifierSet::parse_in_formats_blob(&blob).unwrap();
        assert!(set.supports_format(gbm_color_formats::GBM_FORMAT_XRGB8888));
        assert!(set.supports_format_modifier(gbm_color_formats::GBM_FORMAT_XRGB8888, 0));
        assert!(!set.supports_format_modifier(gbm_color_formats::GBM_FORMAT_XRGB8888, 0x0100_0000_0000_0001));
        assert!(set.supports_format_modifier(gbm_color_formats::GBM_FORMAT_ARGB8888, 0));
        assert!(set.supports_format_modifier(gbm_color_formats::GBM_FORMAT_ARGB8888, 0x0100_0000_0000_0001));

        assert!(DrmFormatModifierSet::parse_in_formats_blob(&[0u8; 8]).is_err());
        let mut bad_version = blob.clone();
        bad_version[0] = 2;
        assert!(DrmFormatModifierSet::parse_in_formats_blob(&bad_version).is_err());
        assert!(DrmFormatModifierSet::parse_in_formats_blob(&blob[..blob.len() - 4]).is_err());
    }

    #[test]
    fn atomic_controller_discovers_planes_and_commits_modeset_and_flips() {
        let mock = MockKmsAtomicOps::new_atomic_ready();
        let options = DrmOutputOptions { enable_vrr: true, ..Default::default() };
        let controller =
            DrmAtomicController::new_with_ops(mock.clone(), 10, 0, 20, mode(1920, 1080, true), &options).unwrap();

        assert!(controller.is_atomic());
        assert!(controller.supports_vrr());
        assert!(controller.supports_damage_clips());
        assert!(controller.supports_async_flip());
        assert_eq!(controller.primary_plane().unwrap().plane_id, 31);
        assert_eq!(controller.cursor_plane().unwrap().plane_id, 32);
        assert_eq!(controller.overlay_planes().len(), 1);
        assert!(controller
            .primary_plane()
            .unwrap()
            .supports_format_modifier(gbm_color_formats::GBM_FORMAT_XRGB8888, 0x0800_0000_0000_0001));

        // Initial modeset with a cursor positioned partially off-screen (negative CRTC_X).
        let mut cursor_state = AtomicPlaneState::positioned(32, 10, 77, -4, 12, 64, 64);
        cursor_state.hotspot = Some((4, 2));
        controller.commit_modeset(42, Some(&cursor_state)).unwrap();

        // Steady-state page flip with damage clips and batched cursor.
        let clips = [drm_mode_rect { x1: 10, y1: 20, x2: 300, y2: 240 }];
        controller.commit_page_flip(43, &clips, Some(&cursor_state), 0x1234, None).unwrap();

        // Second flip without damage clips frees the previous damage blob.
        controller.commit_page_flip(44, &[], None, 0x5678, Some(true)).unwrap();

        let stats = controller.stats();
        assert_eq!(stats.modeset_commits, 1);
        assert_eq!(stats.atomic_page_flips, 2);
        assert_eq!(stats.damage_clip_commits, 1);
        assert_eq!(stats.async_flip_commits, 1);
        assert!(stats.vrr_enabled);

        {
            let st = mock.state.lock().unwrap();
            assert_eq!(st.atomic_commits.len(), 3);
            assert_eq!(st.atomic_commits[0].flags, drm_atomic_flags::DRM_MODE_ATOMIC_ALLOW_MODESET);
            // Verify negative CRTC_X (-4) was encoded as two's complement u64.
            assert!(st.atomic_commits[0]
                .writes
                .contains(&AtomicPropertyWrite { object_id: 32, property_id: 208, value: (-4i64) as u64 }));
            assert!(st.atomic_commits[0]
                .writes
                .contains(&AtomicPropertyWrite { object_id: 32, property_id: 215, value: 4 }));
            // Flip 1 has damage blob (501), flip 2 cleared damage blob to 0 and destroyed 501.
            assert!(st.atomic_commits[1]
                .writes
                .contains(&AtomicPropertyWrite { object_id: 31, property_id: 114, value: 501 }));
            assert!(st.destroyed_blobs.contains(&501));
            assert_eq!(
                st.atomic_commits[2].flags,
                drm_atomic_flags::DRM_MODE_ATOMIC_NONBLOCK
                    | drm_atomic_flags::DRM_MODE_PAGE_FLIP_EVENT
                    | drm_atomic_flags::DRM_MODE_PAGE_FLIP_ASYNC
            );
        }

        // Drop destroys the owned mode blob (500).
        drop(controller);
        assert!(mock.state.lock().unwrap().destroyed_blobs.contains(&500));
    }

    #[test]
    fn atomic_test_only_mode_switch_async_retry_and_dpms() {
        let mock = MockKmsAtomicOps::new_atomic_ready();
        mock.state.lock().unwrap().reject_test_only_fbs.push(999);
        mock.state.lock().unwrap().reject_async_flips = true;

        let options = DrmOutputOptions { allow_async_flip: true, ..Default::default() };
        let controller =
            DrmAtomicController::new_with_ops(mock.clone(), 10, 0, 20, mode(1920, 1080, true), &options).unwrap();

        assert!(controller.test_primary_fb(42, 1920, 1080, None).unwrap());
        assert!(!controller.test_primary_fb(999, 1920, 1080, None).unwrap());
        assert_eq!(controller.stats().test_only_checks, 2);
        assert_eq!(controller.stats().test_only_rejections, 1);

        // Async flip rejected -> automatically retries without ASYNC flag.
        controller.commit_page_flip(42, &[], None, 1, Some(true)).unwrap();
        assert_eq!(controller.stats().atomic_page_flips, 1);
        assert_eq!(controller.stats().async_flip_commits, 0);

        // Mode switch validates via TEST_ONLY, commits new mode blob, and destroys old mode blob (500).
        controller.switch_mode(mode(1280, 720, false), 45, None).unwrap();
        assert_eq!(controller.mode().hdisplay, 1280);
        assert!(mock.state.lock().unwrap().destroyed_blobs.contains(&500));

        // DPMS off & back on.
        controller.set_dpms_mode(DrmDpmsMode::Off).unwrap();
        assert_eq!(controller.stats().dpms_mode, DrmDpmsMode::Off);
        controller.set_dpms_mode(DrmDpmsMode::On).unwrap();
        assert_eq!(controller.stats().dpms_mode, DrmDpmsMode::On);

        // VRR toggle.
        assert!(controller.set_vrr_enabled(true).unwrap());
        assert!(controller.stats().vrr_enabled);
        assert!(!controller.set_vrr_enabled(false).unwrap());
        assert!(!controller.stats().vrr_enabled);
    }

    #[test]
    fn falls_back_cleanly_to_legacy_kms_when_atomic_disabled_or_unavailable() {
        let mock = MockKmsAtomicOps::new_atomic_ready();
        let legacy_opts = DrmOutputOptions { use_atomic_modesetting: Some(false), ..Default::default() };
        let controller =
            DrmAtomicController::new_with_ops(mock.clone(), 10, 0, 20, mode(1024, 768, true), &legacy_opts).unwrap();

        assert!(!controller.is_atomic());
        controller.commit_modeset(11, None).unwrap();
        controller.commit_page_flip(12, &[], None, 0x99, None).unwrap();
        controller.set_dpms_mode(DrmDpmsMode::Standby).unwrap();

        let st = mock.state.lock().unwrap();
        assert!(st.atomic_commits.is_empty());
        assert_eq!(st.legacy_set_crtcs, vec![(10, 11, 20, 1024, 768)]);
        assert_eq!(st.legacy_flips, vec![(10, 12, DrmModePageFlip::EVENT.0, 0x99)]);
        assert_eq!(st.legacy_connector_props, vec![(20, 61, drm_dpms::DRM_MODE_DPMS_STANDBY)]);
    }

    #[test]
    fn overlay_planes_blocking_cursor_commit_and_mode_switch_vrr_and_damage_cleanup() {
        let mock = MockKmsAtomicOps::new_atomic_ready();
        let options = DrmOutputOptions { enable_vrr: true, allow_async_flip: true, ..Default::default() };
        let controller =
            DrmAtomicController::new_with_ops(mock.clone(), 10, 0, 20, mode(1920, 1080, true), &options).unwrap();

        // Mock primary plane advertises all four 90-degree rotations.
        assert_eq!(
            controller.primary_supports_rotation(SurfaceOrientation::Rotation0),
            Some(drm_rotation::DRM_MODE_ROTATE_0)
        );
        assert_eq!(
            controller.primary_supports_rotation(SurfaceOrientation::Rotation90),
            Some(drm_rotation::DRM_MODE_ROTATE_90)
        );
        assert_eq!(
            controller.primary_supports_rotation(SurfaceOrientation::Rotation180),
            Some(drm_rotation::DRM_MODE_ROTATE_180)
        );
        assert_eq!(
            controller.primary_supports_rotation(SurfaceOrientation::Rotation270),
            Some(drm_rotation::DRM_MODE_ROTATE_270)
        );

        // Restricting primary plane rotation bitmask to rotate-0 causes 90/180/270 to return None.
        let no_rot_mock = MockKmsAtomicOps::new_atomic_ready();
        if let Some(props) = no_rot_mock
            .state
            .lock()
            .unwrap()
            .object_props
            .get_mut(&(31, drm_mode_object::DRM_MODE_OBJECT_PLANE))
        {
            if let Some(rot) = props.iter_mut().find(|p| p.name == "rotation") {
                rot.enums = vec![("rotate-0".into(), 0)];
            }
        }
        let no_rot_ctrl = DrmAtomicController::new_with_ops(
            no_rot_mock,
            10,
            0,
            20,
            mode(1920, 1080, true),
            &options,
        )
        .unwrap();
        assert_eq!(
            no_rot_ctrl.primary_supports_rotation(SurfaceOrientation::Rotation0),
            Some(drm_rotation::DRM_MODE_ROTATE_0)
        );
        assert_eq!(no_rot_ctrl.primary_supports_rotation(SurfaceOrientation::Rotation90), None);
        assert_eq!(no_rot_ctrl.primary_supports_rotation(SurfaceOrientation::Rotation270), None);

        let overlay_id = controller.overlay_planes()[0].plane_id;
        let overlay = AtomicPlaneState::positioned(overlay_id, 10, 77, 100, 100, 640, 360);
        assert!(controller.test_planes(40, 1920, 1080, &[overlay.clone()], None).unwrap());
        let bogus = AtomicPlaneState::positioned(999, 10, 77, 0, 0, 64, 64);
        assert!(!controller.test_planes(40, 1920, 1080, &[bogus], None).unwrap());

        controller.commit_modeset(40, None).unwrap();
        let damage = [drm_mode_rect { x1: 0, y1: 0, x2: 120, y2: 80 }];
        controller
            .commit_page_flip_with_overlays(41, &damage, &[overlay], None, 0x123, Some(true))
            .unwrap();
        // Multi-plane overlay commit suppresses ASYNC flag cleanly.
        assert_eq!(controller.stats().async_flip_commits, 0);

        // Mode switch preserves VRR_ENABLED and destroys the active damage blob (501).
        controller.switch_mode(mode(1280, 720, false), 42, None).unwrap();
        assert!(controller.stats().vrr_enabled);
        {
            let st = mock.state.lock().unwrap();
            assert!(st.destroyed_blobs.contains(&501));
            let last = st.atomic_commits.last().unwrap();
            assert!(
                last.writes.iter().any(|w| w.object_id == 10 && w.property_id == 52 && w.value == 1),
                "switch_mode must preserve VRR_ENABLED=1"
            );
        }

        // Blocking cursor plane disable commits with flags = 0 (no NONBLOCK).
        let cursor_id = controller.cursor_plane().unwrap().plane_id;
        controller
            .commit_cursor_plane_blocking(&AtomicPlaneState::disabled(cursor_id))
            .unwrap();
        assert_eq!(mock.state.lock().unwrap().atomic_commits.last().unwrap().flags, 0);
    }
}
