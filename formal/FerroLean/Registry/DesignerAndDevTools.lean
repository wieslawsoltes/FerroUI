import FerroLean.Core.LawEntry

namespace FerroLean.Registry

def lawsDesignerAndDevTools : List LawEntry := [
  { theoremName := "FerroLean.Tooling.designer_crdt_causal_space_transitive"
    subsystem   := "Designer/Collaboration"
    sourceFile  := "src/FerroUI.Designer.Collaboration/document.rs"
    sourceLines := "L1-L120"
    summary     := "Neighbor causal-space slack check (l2 - l1 >= s2 - s1) is transitive across all actor operations." },
  { theoremName := "FerroLean.Tooling.designer_crdt_undo_irreflexive"
    subsystem   := "Designer/Collaboration"
    sourceFile  := "src/FerroUI.Designer.Collaboration/model.rs"
    sourceLines := "L1-L120"
    summary     := "Strict Lamport ordering on UndoAttribute forbids self-undo cycles." },
  { theoremName := "FerroLean.Tooling.designer_patch_offset_monotone"
    subsystem   := "Designer/Core"
    sourceFile  := "src/FerroUI.Designer.Core/document/editing.rs"
    sourceLines := "L1-L120"
    summary     := "Cumulative patch delta translation strictly preserves ordering of surviving source offsets." },
  { theoremName := "FerroLean.Tooling.designer_animation_endpoints_exact"
    subsystem   := "Designer/Animation"
    sourceFile  := "src/FerroUI.Designer.Animation/easing.rs"
    sourceLines := "L50-L60"
    summary     := "Uniform endpoint clamping guarantees exact 0.0 and 1.0 endpoints for all named easings including ExponentialEaseInOut." },
  { theoremName := "FerroLean.Tooling.remote_bson_checked_advance_safe"
    subsystem   := "Remote/Protocol"
    sourceFile  := "src/FerroUI.Remote.Protocol/metsys_bson.rs"
    sourceLines := "L1925-L1945"
    summary     := "Checked BSON digested accounting prevents i32 overflow/wraparound and maintains 0 <= digested < docLen." },
  { theoremName := "FerroLean.Tooling.mcp_session_automaton_sound"
    subsystem   := "Mcp/Protocol"
    sourceFile  := "src/FerroUI.Mcp/protocol.rs"
    sourceLines := "L1-L120"
    summary     := "MCP 4-state session automaton is monotone, Closed(3) is absorbing, and methods execute iff Ready(2)." },
  { theoremName := "FerroLean.Tooling.inspect_union_schema_blocks_object_and_oversize_string"
    subsystem   := "Inspect/Schema"
    sourceFile  := "src/FerroUI.Inspect/schema.rs"
    sourceLines := "L30-L130"
    summary     := "Union JSON-schema type validation rejects disallowed object payloads and strings exceeding 64 KiB." },
  { theoremName := "FerroLean.Tooling.rsx_invocation_start_after_handles_boundary"
    subsystem   := "Tooling/DesignerRsx"
    sourceFile  := "src/FerroUI.Designer.Rsx/project.rs"
    sourceLines := "L164-L176"
    summary     := "Fixed invocation_start_after shifts zero-length inserts at before..before and rejects edits crossing before." },
  { theoremName := "FerroLean.Tooling.rsx_source_map_offsets_strictly_increasing"
    subsystem   := "Tooling/DesignerRsx"
    sourceFile  := "src/FerroUI.Designer.Rsx/markup.rs"
    sourceLines := "L28-L106"
    summary     := "RsxSourceMap emits strictly increasing control offsets, ensuring binary_search_by_key completeness." },
  { theoremName := "FerroLean.Tooling.rsx_xaml_text_escape_roundtrip"
    subsystem   := "Tooling/DesignerRsx"
    sourceFile  := "src/FerroUI.Designer.Rsx/literal.rs"
    sourceLines := "L228-L234"
    summary     := "XAML brace escaping and unescaping form an exact left-inverse roundtrip for all strings." },
  { theoremName := "FerroLean.Tooling.preview_hosted_unpremul_u16_safe_and_exact"
    subsystem   := "Tooling/DesignerPreview"
    sourceFile  := "src/FerroUI.Designer.Preview/hosted_frame.rs"
    sourceLines := "L14-L45"
    summary     := "Hosted frame premul->straight unpremultiplication never overflows u16 and preserves exact 0/255 endpoints." },
  { theoremName := "FerroLean.Tooling.preview_hosted_frame_bytes_bounded"
    subsystem   := "Tooling/DesignerPreview"
    sourceFile  := "src/FerroUI.Designer.Preview/hosted_frame.rs"
    sourceLines := "L14-L45"
    summary     := "Hosted frame pixel cap <= 4,194,304 bounds RGBA byte length <= 16,777,216 without integer overflow." },
  { theoremName := "FerroLean.Tooling.preview_hosted_relay_revision_and_ack_fence"
    subsystem   := "Tooling/DesignerPreview"
    sourceFile  := "src/FerroUI.Designer.Preview/hosted_relay.rs"
    sourceLines := "L425-L695"
    summary     := "Hosted relay enforces strictly monotonic positive revisions and exact (revision, sequence) ack fencing." },
  { theoremName := "FerroLean.Tooling.preview_scenario_diff_symmetric_and_gray_bounded"
    subsystem   := "Tooling/DesignerPreview"
    sourceFile  := "src/FerroUI.Designer.Preview/scenario_images.rs"
    sourceLines := "L147-L178"
    summary     := "Scenario pixel diff is reflexive, symmetric, tolerance-antitone, and dimmed gray stays in [112, 239]." },
  { theoremName := "FerroLean.Tooling.preview_patch_reverse_tiebreak_order"
    subsystem   := "Tooling/DesignerPreview"
    sourceFile  := "src/FerroUI.Designer.Preview/edit_selection.rs"
    sourceLines := "L25-L68"
    summary     := "Reverse patch comparator (Reverse start, Reverse end) orders (a,b) before (a,a) to prevent splice corruption." },
  { theoremName := "FerroLean.Tooling.inspect_wcag_luminance_and_contrast_bounds"
    subsystem   := "Tooling/Inspect"
    sourceFile  := "src/FerroUI.Inspect/text_contrast.rs"
    sourceLines := "L15-L75"
    summary     := "WCAG 2.1 luminance lies in [0, 1] and contrast ratio is symmetric, reflexive at 1, and bounded in [1, 21]." },
  { theoremName := "FerroLean.Tooling.motion_editor_timeline_rows_disjoint_and_inverse"
    subsystem   := "Designer/MotionEditor"
    sourceFile  := "src/FerroUI.Motion.Editor/src/timeline_canvas.rs"
    sourceLines := "L29-L33"
    summary     := "MotionTimelineCanvas rows partition y >= 24 into disjoint 26px bands with exact inverse hit mapping." },
  { theoremName := "FerroLean.Tooling.motion_editor_clamp_playhead_bounded_and_idempotent"
    subsystem   := "Designer/MotionEditor"
    sourceFile  := "src/FerroUI.Motion.Editor/src/session.rs"
    sourceLines := "L100-L120"
    summary     := "MotionEditorSession playhead clamp lands inside [min lo hi, max lo hi] and is idempotent." },
  { theoremName := "FerroLean.DirectToolingText.designer_snap_tolerance_bounded_and_antitone"
    subsystem   := "Designer"
    sourceFile  := "src/FerroUI.Designer/canvas_snapping.rs"
    sourceLines := "L29-L42"
    summary     := "CanvasSnapQuery world-space tolerance is bounded by 100*t and monotonically non-increasing in zoom." },
  { theoremName := "FerroLean.DirectToolingText.designer_collab_host_invite_forbids_owner_escalation"
    subsystem   := "Designer/CollabHost"
    sourceFile  := "src/FerroUI.Designer.Collaboration.Host/rooms.rs"
    sourceLines := "L270-L299"
    summary     := "RoomStore::invite_checked restricts creation to Owner and forbids Owner privilege escalation." },
  { theoremName := "FerroLean.DirectToolingText.designer_language_range_ordered_and_bounded"
    subsystem   := "Designer/Language"
    sourceFile  := "src/FerroUI.Designer.Language/line_index.rs"
    sourceLines := "L48-L140"
    summary     := "LineIndex enforces ordered spans start <= end <= docLen <= 16 MiB." },
  { theoremName := "FerroLean.DirectToolingText.designer_project_confined_path_strictly_inside_root"
    subsystem   := "Designer/Project"
    sourceFile  := "src/FerroUI.Designer.Project/design_handoff/paths.rs"
    sourceLines := "L8-L30"
    summary     := "Design handoff path confinement guarantees target path is strictly beneath root." },
  { theoremName := "FerroLean.DirectToolingText.designer_tools_guide_pigeonhole_fresh_id"
    subsystem   := "Designer/Tools"
    sourceFile  := "src/FerroUI.Designer.Tools/canvas_guides.rs"
    sourceLines := "L101-L167"
    summary     := "Pigeonhole bound over 1..=257 guarantees fresh nonzero guide ID whenever guides.len() < 256." },
  { theoremName := "FerroLean.DirectToolingText.designer_support_hosted_anim_strictly_monotonic"
    subsystem   := "Designer/Support"
    sourceFile  := "src/FerroUI.DesignerSupport/remote/hosted_animation.rs"
    sourceLines := "L350-L356"
    summary     := "HostedAnimations::claim enforces exact revision pin and strictly increasing request IDs." },
  { theoremName := "FerroLean.DirectToolingText.devtools_cdp_depth_bounded"
    subsystem   := "DevTools"
    sourceFile  := "src/FerroUI.DevTools/protocol.rs"
    sourceLines := "L65-L113"
    summary     := "CDP DOM depth validator normalizes -1 to 256 and bounds effective depth to [1, 256]." },
  { theoremName := "FerroLean.DirectToolingText.diagnostics_thickness_reentrancy_no_cycle"
    subsystem   := "Diagnostics"
    sourceFile  := "src/FerroUI.Diagnostics/diagnostics/controls/thickness_editor.rs"
    sourceLines := "L80-L110"
    summary     := "ThicknessEditor reentrancy guard prevents recursive update cycles and clears on exit." },
  { theoremName := "FerroLean.DirectToolingText.microcom_codegen_vtable_slots_monotone_ge_iunknown"
    subsystem   := "Tools/MicroCom"
    sourceFile  := "src/tools/MicroCom.CodeGenerator/rust.rs"
    sourceLines := "L448-L498"
    summary     := "MicroCom COM vtable inheritance preserves slot count >= base >= 3 (IUnknown)." },
  { theoremName := "FerroLean.DirectToolingText.richtext_oracle_tom_vtable_slots_ordered"
    subsystem   := "Tools/RichTextOracle"
    sourceFile  := "src/tools/RichTextOracle/probes.rs"
    sourceLines := "L118-L235"
    summary     := "RichTextOracle TOM COM vtable slot offsets are strictly increasing from IUnknown(3) to set_url(85)." }
]

end FerroLean.Registry
