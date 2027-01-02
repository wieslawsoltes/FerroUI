#!/usr/bin/env python3
"""FerroLean Production Verification CLI.

Runs the full Lean 4 formal verification pipeline:
  - `--build`:             Run `lake build --wfail` with wall-clock timing
  - `--audit`:             Run `Audit.lean` (kernel axiom check, 0 sorry, 0 custom axioms)
  - `--write-laws`:        Write generated manifests/reports into `formal/build/`
  - `--contracts`:         Run source-code drift checker (`check_contracts.py`)
  - `--shader-coverage`:   Run 100% shader coverage gate (`check_shader_coverage.py`)
  - `--text-coverage`:     Run 100% text-stack coverage gate (`check_text_stack_coverage.py`)
  - `--codebase-coverage`: Run 100% codebase coverage gate (`check_codebase_coverage.py`)
  - `--proof-coverage`:    Run proof coverage & module hygiene gate (`proof_coverage.py`)
  - `--api-coverage`:      Run 100% public API proof coverage gate (`api_coverage.py`)
  - `--change-gate`:       Run shipped-code change-proof gate (`check_change_proof_gate.py`) & unit tests
  - `--oracle-test`:       Exercise `Oracle.lean` across all verified oracle commands
  - `--clean`:             Remove `formal/.lake` and `formal/build` caches
  - `--all`:               Run the full verification pipeline end-to-end
"""

from __future__ import annotations

import argparse
import shutil
import subprocess
import sys
import time
from pathlib import Path


ORACLE_VECTORS: list[tuple[str, str]] = [
    ("ping", "pong"),
    ("frame_priority -1 0", "0 -1 0"),
    ("frame_priority -1 2", "2 -1 2"),
    ("frame_priority 1 1", "4 1 1"),
    ("frame_priority 2 0", "6 2 0"),
    ("frame_priority 3 2", "11 3 2"),
    ("reeval_fixed 42 99", "42 0 0"),
    ("reeval_fixed -7 123", "-7 0 0"),
    ("min_max nan 10 50", "10 50"),
    ("min_max nan 80 50", "80 80"),
    ("min_max 30 10 50", "30 30"),
    ("min_max 5 10 inf", "10 10"),
    ("align 0 100 40", "30"),
    ("align 1 100 40", "0"),
    ("align 2 100 40", "30"),
    ("align 3 100 40", "60"),
    ("grid_clamp 5 10 4", "3 1"),
    ("grid_clamp 1 10 4", "1 3"),
    ("grid_clamp 0 0 3", "0 1"),
    ("grid_classify 0 0 0", "1"),
    ("grid_classify 0 1 1", "2"),
    ("grid_classify 1 0 0", "3"),
    ("grid_classify 1 0 1", "4"),
    ("grid_classify 0 0 1", "4"),
    ("grid_stars 100 1,1,1", "33,33,34"),
    ("grid_stars 100 1,2,1", "25,50,25"),
    ("patch_list 7,7 7", "7"),
    ("patch_list 7 7,7", "7,7"),
    ("patch_list 1,2,1,3 3,1,1,1", "3,1,1,1"),
    ("selector_meet 4 2", "2"),
    ("selector_meet 0 4", "0"),
    ("nth_child 3 0 3", "1"),
    ("nth_child 4 0 3", "0"),
    ("nth_child 5 2 1", "1"),
    ("nth_child 4 2 1", "0"),
    ("can_focus 1 1 1", "1"),
    ("can_focus 1 0 1", "0"),
    ("coerce_offset 500 200 400", "300"),
    ("coerce_offset 100 200 50", "0"),
    ("extended_viewport 0 100 500 50", "0 200"),
    ("items_replaced 5 5 3 4", "0 2"),
    ("regular_snap 101 100 100", "100"),
    ("vello_reduction 10", "4"),
    ("std140_align 20 16", "32"),
    ("winui_corners 100 60 60", "50 50"),
    ("aff_mat_det 2 1 3 4", "5"),
    ("shader_count", "26"),
    ("text_unit_count", "48"),
    ("utf16_surrogate 128512", "55357 56832 128512"),
    ("char_offset_utf16 2,1,2 3", "5"),
    ("lb_measure_clamp 2 4 6", "4"),
    ("with_bidi_glyphs 1 0 3,2,1", "1,2,3"),
    ("with_bidi_glyphs 0 0 1,2,3", "1,2,3"),
    ("drawable_measure 0 4 0", "4"),
    ("caret_width 80 20", "60"),
    ("word_break_fits 5 5", "1"),
    ("pick_nearest 950 400 100,400,700,900,950", "950"),
    ("pick_nearest 9 5 1,3,5,7,9", "9"),
    ("password_select 1 12 3 7", "0 12"),
    ("line_content_end 15 10 7 2", "1"),
    ("core_text_range 9 2 10", "2 9"),
    ("rope_combine 5 1 1 4 1 1", "9 1"),
    ("offset_change 5 5 0 3 0", "5"),
    ("offset_change 5 5 0 3 1", "8"),
    ("unicode_wildcard 4 2", "1024 1279"),
    ("css_mirror_style 1 1", "1"),
    ("css_mirror_style 0 14", "-14"),
    ("sfnt_checksum 0", "2981146554"),
    ("codebase_unit_count", "224"),
    ("web_res_scheme https 0", "1"),
    ("web_res_scheme http 0", "0"),
    ("web_res_scheme http 1", "1"),
    ("web_res_scheme file 1", "0"),
    ("web_res_trim_budget 64 0", "64"),
    ("web_res_trim_budget 64 1", "32"),
    ("web_res_trim_budget 64 2", "0"),
    ("web_res_cancel_upstream 1", "1"),
    ("web_res_cancel_upstream 2", "0"),
    ("vi_quantize 0 32", "0"),
    ("vi_quantize 150 32", "160"),
    ("vi_decode_mode 64 64 256 256", "full"),
    ("vi_decode_mode 4000 2000 256 256", "width 256"),
    ("vi_decode_mode 2000 4000 256 256", "height 256"),
    ("phys_workgroups 0 65535", "0"),
    ("phys_workgroups 65 65535", "2"),
    ("phys_workgroups 1000 10", "none"),
    ("phys_simd_partition 19 4", "16 3"),
    ("phys_simd_partition 27 8", "24 3"),
    ("ng_lacing_len 0 5", "0"),
    ("ng_lacing_len 3 7", "7"),
    ("ng_can_align_distribute 1", "0 0"),
    ("ng_can_align_distribute 2", "1 0"),
    ("ng_can_align_distribute 3", "1 1"),
    ("skia_svg_fidelity_route 0 0 0", "0"),
    ("skia_svg_fidelity_route 0 1 0", "1"),
    ("skia_svg_fidelity_route 0 1 1", "3"),
    ("skia_svg_fidelity_route 1 0 0", "2"),
    ("skia_svg_semantic_node_id a-b c", "ferro-internal-ui-3-a-b-c"),
    ("skia_svg_semantic_node_id a b-c", "ferro-internal-ui-1-a-b-c"),

    ("dock_resize 5000 5000 4500 1000 9000 2000 9000", "8000 2000"),
    ("tdg_cell_end 3 -5 6", "0"),
    ("tdg_move_index 1 1 4 2", "4"),
    ("drag_effects 1 1 1", "4"),
    ("drag_effects 0 0 0", "2"),
    ("selection_coerce 2 -5 10", "0 2"),
    ("selection_coerce 5 2 4", "2 3"),
    ("hebrew_months 20", "235"),
    ("material_sheet 800 600", "200 400 800"),
    ("dd_page 51 5 25", "3 3 50 1"),
    ("dd_move_win 10 5 2 12", "0"),
    ("dd_move_win 10 5 11 14", "1"),
    ("rxui_cmd 1 0", "1 0"),
    ("rxui_cmd 1 1", "0 1"),
    ("di_validate 0 1 0 1", "1"),
    ("capi_handle 0 1", "4294967297 0 1"),
    ("zigzag_encode -1", "1"),
    ("zigzag_decode 4294967294", "2147483647"),
    ("compact_f64_tag 222", "254"),
    ("compact_f64_tag 223", "255"),
    ("mcp_step 1 method", "1 0"),
    ("mcp_step 2 method", "2 1"),
    ("mcp_step 3 init", "3 0"),
    ("bson_step 7 2147483642 20", "err"),
    ("vnc_tight_len 4194303", "255,255,255"),
    ("vnc_pf_valid 8 24 16 24 8 8 8 0", "0"),
    ("vulkan_swap_count 2 0", "3"),
    ("qr_plane_valid 10 4 10 1 40", "1"),
    ("qr_plane_valid 1281 720 1281 1 922320", "0"),
    ("headless_stride 5 3", "16"),
    ("wayland_geom 10 10 20 20 20 20", "9 9 1 1"),
    ("wayland_minmax 500 400 300 0", "300 400 300 0"),
    ("brotli_done 1 4", "0"),
    ("reload_fnv1a64 a", "12638187200555641996"),
    ("reload_frame_id 0", "1"),
    ("reload_frame_id 41", "42"),
    ("rsx_shift 10 10 10 5", "15"),
    ("rsx_shift 10 10 15 2", "err"),
    ("preview_unpremul 128 255", "128"),
    ("preview_unpremul 128 0", "0"),
    ("preview_gray 255 255 255", "239"),
    ("wcag_contrast 0 10000", "10500 500"),
    ("adaptive_qual 0 0 500 100 800", "0"),
    ("adaptive_qual 1 0 500 100 800", "1"),
    ("motion_loop_iters once 0", "1"),
    ("motion_loop_iters count 4294967295", "4294967295"),
    ("motion_loop_iters inf 0", "inf"),
    ("motion_row_index 23", "ruler"),
    ("motion_row_index 50", "1"),
    ("keytip_budget 5 10 10", "5"),
    ("keytip_budget 40 10 10", "9"),
    ("keytip_compat 65,66 65", "0"),
    ("keytip_compat 65,66 67", "1"),
    ("ribbon_reduce 0 large collapsed 500 200 50", "large 500"),
    ("ribbon_reduce 1 large medium 500 200 120", "medium 420"),
    ("candidate_clamp 9 4", "3"),
    ("candidate_clamp 0 0", "none"),
    ("mdi_clamp 900 300 1000", "700 300"),
    ("twist_delta 350 10", "20"),
    ("cdp_depth -1", "256"),
    ("cdp_depth 0", "err"),
    ("tm_pack 5 2 1 3 10 20", "335879685"),
    ("x11_density 350", "100"),
    ("virtualized_cap 1000000 800 40 2", "25"),
    ("avl_min_nodes 7", "33"),
    ("capi_gen_handle 42 3", "12884901931"),
    ("scratch_next_cap 8388608 10000000", "11048576"),
    ("headless_clock_advance 5 7", "12"),
    ("headless_clock_advance 18446744073709551610 10", "18446744073709551615"),
    ("headless_init_accent 0 0", "4278221015"),
    ("headless_init_accent 1 255", "255"),
    ("headless_init_accent 2 0", "err"),
    ("headless_init_accent 0 4294967296", "err"),
    ("headless_render_number 0", "0"),
    ("headless_render_number 3", "3"),
    ("capture_timeout", "10"),
    ("capture_step frame 0 0", "0"),
    ("capture_step not_ready 0 0", "retry"),
    ("capture_step not_ready 1 0", "-13"),
    ("capture_step not_ready 0 1", "-13"),
    ("capture_step not_supported 0 0", "-12"),
    ("capture_step not_supported 1 1", "-12"),
    ("capture_step other 0 0", "-1"),
    ("capture_step pending 0 1", "-1"),
    ("capture_step pending 0 0", "-13"),
    ("capture_shown 0 1 1", "-13"),
    ("capture_shown 1 0 1", "-12"),
    ("capture_shown 1 1 0", "-12"),
    ("capture_shown 1 1 1", "wait"),
    ("uses_edit_context 1 0 0 0", "1"),
    ("uses_edit_context 1 1 0 0", "0"),
    ("uses_edit_context 1 0 1 0", "0"),
    ("uses_edit_context 1 0 0 1", "0"),
    ("mipmap_total_pixels 1048576 10", "1398101"),
    ("section_total_bytes 100000 24000 4096", "128096"),
    ("round_up_grid 25 10", "30"),
    ("cache_dim_fixed 5", "1"),
    ("stack_extent 8 10,20,30", "76"),
    ("regular_snap_nearest 101 100 100", "100"),
    ("regular_snap_nearest 150 100 100", "200"),
    ("realized_rem_fixed 5 8 5", "0 0"),
    ("realized_rem_fixed 5 0 4", "0 1"),
    ("compound_match_fixed 2 4 4", "2"),
    ("dirty_fallback_empty 1 0 1", "0"),
    ("clip_mask_uploads 0 4", "0"),
    ("clip_mask_uploads 0 5", "1"),
    ("capi_gen_advance 4294967295", "1"),
    ("undo_replay_fixed 5 5 5", "4 5"),
    ("rope_merge_leaves 1 1", "1 1"),
    ("rope_merge_leaves 300 300", "2 2"),
    ("object_pool_cas 31 32", "32 1"),
    ("object_pool_cas 2147483647 2147483647", "2147483647 0"),
    ("wrap_spacing_fixed 0", "0"),
    ("wrap_spacing_fixed 4", "3"),
    ("vsp_nearing_edge 1 0 1 1", "1"),
    ("webgpu_pending_cap 0 63", "64 1"),
    ("webgpu_pending_cap 0 64", "0 0"),
    ("webgpu_pending_cap 1 10", "0 0"),
    ("a11y_next_id 4294967295", "1"),
    ("ieee_min64 0 9223372036854775808", "9223372036854775808"),
    ("ieee_max64 0 9223372036854775808", "0"),
    ("ieee_min64 9221120237041090560 4607182418800017408", "9221120237041090560"),
    ("ieee_eq64 0 9223372036854775808", "1"),
    ("ieee_eq64 9221120237041090560 9221120237041090561", "1"),
    ("round_ties_even_half 1", "0"),
    ("round_ties_even_half 3", "2"),
    ("round_ties_even_half 5", "2"),
    ("round_ties_even_half 7", "4"),
    ("browser_unpremul 128 128", "255"),
    ("browser_unpremul 64 128", "128"),
    ("browser_unpremul 10 255", "10"),
    ("browser_unpremul 10 0", "10"),
    ("browser_resize_box 320000 844000 640000 1688000", "320 844"),
    ("browser_resize_box 640000 1688000 320000 844000", "640 1688"),
    ("browser_resize_box 400200 300200 401000 300000", "401 300"),
    ("dispatcher_max_chain 0", "none"),
    ("dispatcher_max_chain 36", "5"),
    ("band_queue_send 0 1 1 1", "1 1 1"),
    ("band_queue_send 0 1 0 0", "0 0 0"),
    ("vulkan_next_slot 2 3", "0"),
    # XamlX & XAML standard formal verification oracle vectors
    ("xaml_ws_norm " + "  a\t\n  b  ".encode().hex() + " 1 1", "a b".encode().hex()),
    ("xaml_ws_norm " + "  a\t\n  b  ".encode().hex() + " 0 0", " a b ".encode().hex()),
    ("xaml_ws_norm " + "   \r\n\t  ".encode().hex() + " 1 1", "-"),
    ("xaml_split_cond_ns " + "using:App?IsApiContractPresent(Foo,5)".encode().hex(), "using:App|-|IsApiContractPresent|Foo,5"),
    ("xaml_split_cond_ns " + "clr-namespace:A?p:Custom(1,2)".encode().hex(), "clr-namespace:A|p|Custom|1,2"),
    ("xaml_split_cond_ns " + "http://example.com".encode().hex(), "none"),
    ("xaml_paren_check 64 " + "A(B,C(D))".encode().hex(), "ok"),
    ("xaml_paren_check 64 " + "A(B".encode().hex(), "unclosed_open"),
    ("xaml_paren_check 64 " + "A)B".encode().hex(), "unmatched_close"),
    ("xaml_paren_check 64 " + "A(B)C".encode().hex(), "invalid_after_close"),
    ("xaml_paren_check 2 " + "A((B))".encode().hex(), "depth_exceeded"),
    ("xaml_me_unescape " + r"a\,b\\c".encode().hex(), r"a,b\c".encode().hex()),
    ("xaml_bracket_balanced " + "[a(b{c})]".encode().hex(), "1"),
    ("xaml_bracket_balanced " + "[a(b]c)".encode().hex(), "0"),
    ("xaml_diag_agg 0,1", "ok"),
    ("xaml_diag_agg 0,2,1", "single"),
    ("xaml_diag_agg 2,3,2", "aggregate:3"),
    ("xaml_ty_assign object int32", "1 0"),
    ("xaml_ty_assign nullable_int32 int32", "1 0"),
    ("xaml_ty_assign int32 null", "0 0"),
    ("xaml_ty_assign nullable_int32 null", "1 0"),
    ("xaml_ty_assign base derived", "1 1"),
    ("xaml_xmlns_kind " + "clr-namespace:My.App;assembly=MyAsm".encode().hex(), "clr:My.App:MyAsm"),
    ("xaml_xmlns_kind " + "using:FerroUI.Controls".encode().hex(), "using:FerroUI.Controls"),
    ("xaml_xmlns_kind " + "https://ferroui.dev".encode().hex(), "mapped:https://ferroui.dev"),
    ("xaml_pipeline_check 1", "16 1 1"),
    ("xaml_pipeline_check 0", "0 0 1"),
    ("xaml_emit_type_check void void", "ok_void"),
    ("xaml_emit_type_check 5 5", "ok_exact"),
    ("xaml_emit_type_check 5 7", "ok_convert:5:7"),
    ("xaml_emit_type_check 5 void", "err_void_mismatch"),
    ("xaml_emit_wrapped 0 1", "1 1"),
    ("xaml_emit_wrapped 1 1", "1 1"),
    ("xaml_emit_wrapped 0 0", "0 0"),
    ("xaml_cond_contract 5 2 5 2", "1"),
    ("xaml_cond_contract 5 3 5 2", "0"),
    ("xaml_cond_contract 5 9 6 0", "1"),
    ("xaml_or_lca button,textbox", "control"),
    ("xaml_or_lca ifoo,button,textbox", "none"),
    ("xaml_or_lca ifoo,button", "ifoo"),
    ("xaml_binding_sources 0 1 0", "1 1"),
    ("xaml_binding_sources 0 1 1", "2 0"),
    ("xaml_brace_balance " + "let c: char = '{'; fn f() {}".encode().hex(), "0"),
    ("xaml_brace_balance " + "fn f<'a>() { let q = '\"'; }".encode().hex(), "0"),
    ("xaml_bracket_depth " + "a[0]]".encode().hex(), "0"),
    ("uleb128_encode 0", "0"),
    ("uleb128_encode 300", "172,2"),
    ("uleb128_decode_prefix 172,2,99", "300 1"),
    ("packed_argb16 4278221015", "30935 65280 4278221015"),
    ("packed_row_bounds 12 4 2", "8 12"),
    ("packed_row_bounds 12 4 3", "none"),
    ("constr_reg_codec 1 7", "15 1 7"),
    ("constr_reg_codec 0 7", "14 0 7"),
    ("xbind_validate 1 0 1 1 1 0 0", "1"),
    ("xbind_validate 1 25 0 0 0 0 0", "0"),
    ("xbind_validate 2 0 1 0 0 1 0", "0"),
    ("xbind_validate 1 0 0 0 0 0 1", "0"),
    ("xbind_next_phase 5,1,3,1 1", "3"),
    ("xbind_next_phase 5,1,3 5", "-1"),
    ("indexer_notify move 2 0 1 4 1", "1"),
    ("indexer_notify move 5 0 1 4 1", "0"),
    ("winui_edits_check 10 2:4:5;6:8:1", "12 4 6"),
    ("winui_edits_check 10 2:6:1;4:8:1", "none"),
    ("winui_ns_class " + "http://schemas.microsoft.com/winfx/2006/xaml/presentation?IsApiContractPresent(A,5)".encode().hex(), "1 1"),
    ("winui_ns_class " + "using:Microsoft.UI.Xaml.Controls?IsTypePresent(Foo)".encode().hex(), "1 1"),
    ("winui_ns_class " + "using:Microsoft.UI.Xaml.Media?IsTypePresent(Foo)".encode().hex(), "1 0"),
    ("build_diag_cap 2 0,0,0,2,2", "2 1"),
    ("build_diag_cap 2 0,0,0,1", "0 0"),
    ("build_diag_cap 2 0,2,2,2", "2 1"),
    ("build_det_id_i32 0", "1"),
    ("build_det_id_i32 2147483647", "-2147483648"),
    # FerroUI.Automation W3C WebDriver 1/2, Appium 2/3, Wire Security & OS Driver oracle vectors
    ("auto_standards_count", "28 45 13 5 6 32"),
    ("auto_w3c_err " + "no such cookie".encode().hex(), "404 no such cookie"),
    ("auto_w3c_err " + "detached shadow root".encode().hex(), "404 detached shadow root"),
    ("auto_w3c_err " + "unknown method".encode().hex(), "405 unknown method"),
    ("auto_w3c_err " + "invalid element state".encode().hex(), "400 invalid element state"),
    ("auto_w3c_err " + "bogus".encode().hex(), "none"),
    ("auto_w3c_route GET status", "valid"),
    ("auto_w3c_route POST status", "unknown_method"),
    ("auto_w3c_route GET session/s1/cookie", "valid"),
    ("auto_w3c_route DELETE session/s1/actions", "valid"),
    ("auto_w3c_route GET session/s1/actions", "unknown_method"),
    ("auto_w3c_route GET nonexistent", "unknown_command"),
    ("auto_w3c_caps_conflict platformName browserName", "0"),
    ("auto_w3c_caps_conflict platformName,browserName browserName", "1"),
    ("auto_w3c_release 10,20,30 1,2 7,8 1", "30,20,10|2,1|7,8|1"),
    ("auto_locator " + "accessibility id".encode().hex(), "ok:accessibility id"),
    ("auto_locator " + "-ios class chain".encode().hex(), "ok:-ios class chain"),
    ("auto_locator " + "bad strategy".encode().hex(), "none"),
    ("auto_ct_eq " + "secret".encode().hex() + " " + "secret".encode().hex(), "1"),
    ("auto_ct_eq " + "secret".encode().hex() + " " + "secreX".encode().hex(), "0"),
    ("auto_static_path " + "pkg/app.wasm".encode().hex(), "1"),
    ("auto_static_path " + "../etc/passwd".encode().hex(), "0"),
    ("auto_win32_abs 960 0 1920", "32785"),
    ("auto_win32_abs -500 0 1920", "0"),
    ("auto_win32_abs 5000 0 1920", "65535"),
    ("auto_ios_canvas 100 400 400 200", "300"),
    ("auto_ios_canvas 0 400 0 100", "none"),
    ("auto_android_bounds 40 80 160 240", "100 160"),
    ("auto_android_bounds 200 100 50 120", "none"),
    ("auto_cdp_mods 1 1 0 1", "11"),
    ("auto_golden_yiq 100 150 200 100 150 200", "0"),
    # FerroUI.Verified layout invariants, convergence, focus/keyboard routing & state-machine oracle vectors
    ("verified_stack_nonoverlap 1 8 40 20,30,50", "1 3"),
    ("verified_stack_nonoverlap 0 0 100 10,20,30,40", "1 4"),
    ("verified_dock_nonoverlap 800 600 1", "1 5"),
    ("verified_dock_nonoverlap 800 600 0", "1 5"),
    ("verified_conv_steps 3 2 0", "1 converged"),
    ("verified_conv_steps 0 0 0", "0 converged"),
    ("verified_conv_steps 2 0 1", "10 budget_exhausted"),
    ("verified_tab_step 1 1 3 2", "0"),
    ("verified_tab_step 1 0 3 0", "2"),
    ("verified_tab_step 2 1 3 2", "none"),
    ("verified_tab_step 4 1 3 none", "none"),
    ("verified_key_route 1 0 0 1", "ime_processed"),
    ("verified_key_route 0 1 0 1", "handled_in_tunnel"),
    ("verified_key_route 0 0 0 1", "focus_navigation"),
    ("verified_progpu_mod 1", "4"),
    ("verified_progpu_mod 4", "1"),
    ("verified_progpu_mod 11", "14"),
    ("verified_sm_step CommonControl Normal PointerEnter", "PointerOver"),
    ("verified_sm_step CommonControl Disabled PointerPress", "none"),
    ("verified_sm_step ModalDialog Open BeginClose", "Closing"),
    ("verified_sm_step AsyncView Submitting Validate", "none"),
    ("verified_sm_step WizardFlow Welcome Apply", "none"),
    ("verified_sm_step WizardFlow Review Apply", "Applying"),
]


def run_step(label: str, cmd: list[str], cwd: Path) -> float:
    t0 = time.monotonic()
    print(f"[ferroui-verify] >> {label}: {' '.join(cmd)}")
    res = subprocess.run(cmd, cwd=str(cwd))
    dt = time.monotonic() - t0
    if res.returncode != 0:
        raise RuntimeError(f"{label} failed with exit code {res.returncode} ({dt:.2f}s)")
    print(f"[ferroui-verify] OK {label} ({dt:.2f}s)")
    return dt


def run_oracle_tests(formal_dir: Path) -> float:
    t0 = time.monotonic()
    stdin_payload = "\n".join(q for q, _ in ORACLE_VECTORS) + "\n"
    proc = subprocess.run(
        ["lake", "env", "lean", "--run", "Oracle.lean"],
        input=stdin_payload,
        text=True,
        capture_output=True,
        cwd=str(formal_dir),
    )
    if proc.returncode != 0:
        raise RuntimeError(f"Oracle.lean exited with {proc.returncode}: {proc.stderr}")
    lines = [ln.strip() for ln in proc.stdout.splitlines() if ln.strip()]
    if len(lines) != len(ORACLE_VECTORS):
        raise RuntimeError(f"Expected {len(ORACLE_VECTORS)} oracle responses, got {len(lines)}")
    for (query, expected), actual in zip(ORACLE_VECTORS, lines):
        if actual != expected:
            raise RuntimeError(f"Oracle mismatch for {query!r}: expected {expected!r}, got {actual!r}")
    dt = time.monotonic() - t0
    print(f"[ferroui-verify] OK oracle-test ({len(ORACLE_VECTORS)}/{len(ORACLE_VECTORS)} vectors verified in {dt:.3f}s)")
    return dt


def run_conformance_check(formal_dir: Path) -> float:
    t0 = time.monotonic()
    run_step("build export_conformance", ["lake", "build", "--wfail", "export_conformance"], formal_dir)
    proc = subprocess.run(
        ["lake", "exe", "export_conformance"],
        text=True,
        capture_output=True,
        cwd=str(formal_dir),
    )
    if proc.returncode != 0:
        raise RuntimeError(f"export_conformance exited with {proc.returncode}: {proc.stderr}")
    committed = formal_dir / "conformance_vectors.json"
    if not committed.is_file():
        raise RuntimeError(f"Missing committed conformance fixture: {committed}")
    expected = committed.read_text(encoding="utf-8")
    if proc.stdout != expected:
        raise RuntimeError(
            "conformance_vectors.json drift detected! Re-run: lake exe export_conformance --write conformance_vectors.json"
        )
    dt = time.monotonic() - t0
    print(f"[ferroui-verify] OK conformance-vectors (zero drift vs {committed.name} in {dt:.2f}s)")
    return dt


def run_boundary_map_check(formal_dir: Path) -> float:
    return run_step(
        "boundary map of FerroUI.DotNet",
        [sys.executable, str(formal_dir / "tools" / "check_boundary_map.py")],
        formal_dir,
    )


VERIFIED_BINDING_FILES: tuple[str, ...] = (
    "src/FerroUI.Verified/verified_bindings.rs",
    "src/FerroUI.Verified/xaml/VerifiedStateMachines.xaml",
    "src/FerroUI.Verified/xaml/VerifiedLayoutAndFocus.xaml",
)


def run_verified_bindings_check(formal_dir: Path) -> float:
    t0 = time.monotonic()
    repo_root = formal_dir.parent
    for rel_path in VERIFIED_BINDING_FILES:
        proc = subprocess.run(
            ["lake", "exe", "export_conformance", "--verified-file", rel_path],
            text=True,
            capture_output=True,
            cwd=str(formal_dir),
        )
        if proc.returncode != 0:
            raise RuntimeError(
                f"export_conformance --verified-file {rel_path} exited with {proc.returncode}: {proc.stderr}"
            )
        committed = repo_root / rel_path
        if not committed.is_file():
            raise RuntimeError(f"Missing committed proof-generated binding file: {committed}")
        expected = committed.read_text(encoding="utf-8")
        if proc.stdout != expected:
            raise RuntimeError(
                f"Proof-generated binding drift detected in {rel_path}! "
                "Re-run: lake exe export_conformance --verified-bindings .."
            )
    dt = time.monotonic() - t0
    print(
        f"[ferroui-verify] OK verified-bindings "
        f"({len(VERIFIED_BINDING_FILES)}/{len(VERIFIED_BINDING_FILES)} Rust/XAML bindings zero drift in {dt:.2f}s)"
    )
    return dt


def main() -> int:
    parser = argparse.ArgumentParser(description="FerroLean formal verification runner")
    parser.add_argument("--build", action="store_true", help="Build Lean 4 proofs (--wfail)")
    parser.add_argument("--audit", action="store_true", help="Run kernel axiom audit (0 sorry, 0 custom axioms)")
    parser.add_argument("--kernel-check", action="store_true", help="Run independent kernel replay (`lake env leanchecker --fresh FerroLean`)")
    parser.add_argument("--conformance", action="store_true", help="Run `lake exe export_conformance` and assert zero drift vs conformance_vectors.json")
    parser.add_argument("--write-laws", action="store_true", help="Write generated manifests/reports into formal/build/")
    parser.add_argument("--contracts", action="store_true", help="Run source-contract drift check")
    parser.add_argument("--shader-coverage", action="store_true", help="Run 100%% shader coverage & drift gate")
    parser.add_argument("--text-coverage", action="store_true", help="Run 100%% full text stack coverage & drift gate")
    parser.add_argument("--codebase-coverage", action="store_true", help="Run 100%% full codebase coverage & drift gate")
    parser.add_argument("--proof-coverage", action="store_true", help="Run detailed proof coverage & file-hygiene gate (100%% submodules, <=300L, aligned)")
    parser.add_argument("--api-coverage", action="store_true", help="Run 100%% public API surface proof coverage gate")
    parser.add_argument("--change-gate", action="store_true", help="Run shipped-code change-proof gate and gate unit tests")
    parser.add_argument("--naming", action="store_true", help="Run formal proof naming & organization gate and unit tests")
    parser.add_argument("--base-ref", default=None, help="Git base ref for shipped-code change-proof diff gate")
    parser.add_argument("--head-ref", default="HEAD", help="Git head ref for shipped-code change-proof diff gate")
    parser.add_argument("--oracle-test", action="store_true", help="Run Lean oracle self-tests")
    parser.add_argument("--ast-constants", action="store_true", help="Run AST/header/TS/Rust constant parity gate against Lean Oracle")
    parser.add_argument("--cross-lang-oracle", action="store_true", help="Run live C/C++20 and Browser/TypeScript differential oracle tests")
    parser.add_argument("--clean", action="store_true", help="Remove formal/.lake and formal/build caches")
    parser.add_argument("--all", action="store_true", help="Run full verification pipeline")
    args = parser.parse_args()

    formal_dir = Path(__file__).resolve().parent.parent

    if not any([args.build, args.audit, args.kernel_check, args.conformance, args.write_laws, args.contracts, args.shader_coverage, args.text_coverage, args.codebase_coverage, args.proof_coverage, args.api_coverage, args.change_gate, args.naming, args.oracle_test, args.ast_constants, args.cross_lang_oracle, args.clean, args.all]):
        args.all = True

    timings: list[tuple[str, float]] = []
    try:
        if args.all or args.build:
            timings.append(("lake build --wfail", run_step("lake build --wfail", ["lake", "build", "--wfail"], formal_dir)))
        if args.kernel_check:
            try:
                import resource
                soft, hard = resource.getrlimit(resource.RLIMIT_NOFILE)
                if soft < 8192:
                    resource.setrlimit(resource.RLIMIT_NOFILE, (min(8192, hard), hard))
            except Exception:
                pass
            timings.append(("leanchecker replay", run_step("leanchecker replay", ["lake", "env", "leanchecker", "--fresh", "FerroLean"], formal_dir)))
        if args.all or args.audit or args.write_laws:
            cmd = ["lake", "env", "lean", "--run", "Audit.lean", "write"]
            timings.append(("kernel axiom audit", run_step("kernel axiom audit", cmd, formal_dir)))
        if args.all or args.conformance:
            timings.append(("conformance export", run_conformance_check(formal_dir)))
            timings.append(("verified bindings", run_verified_bindings_check(formal_dir)))
            timings.append(("boundary map", run_boundary_map_check(formal_dir)))
        if args.all or args.contracts:
            timings.append((
                "source contracts",
                run_step("source contracts", [sys.executable, str(formal_dir / "tools" / "check_contracts.py")], formal_dir),
            ))
        if args.all or args.shader_coverage:
            timings.append((
                "100% shader coverage",
                run_step("100% shader coverage", [sys.executable, str(formal_dir / "tools" / "check_shader_coverage.py")], formal_dir),
            ))
        if args.all or args.text_coverage:
            timings.append((
                "100% text stack coverage",
                run_step("100% text stack coverage", [sys.executable, str(formal_dir / "tools" / "check_text_stack_coverage.py"), "--strict-file-counts"], formal_dir),
            ))
        if args.all or args.codebase_coverage:
            timings.append((
                "100% codebase coverage",
                run_step("100% codebase coverage", [sys.executable, str(formal_dir / "tools" / "check_codebase_coverage.py"), "--strict-file-counts"], formal_dir),
            ))
        if args.all or args.proof_coverage or args.write_laws:
            pc_cmd = [
                sys.executable,
                str(formal_dir / "tools" / "proof_coverage.py"),
                "--summary",
                "--check",
                "--require-submodules-100",
                "--require-files-100",
                "--require-all-units-100",
                "--require-aligned",
                "--write",
            ]
            timings.append((
                "proof coverage & hygiene",
                run_step("proof coverage & hygiene", pc_cmd, formal_dir),
            ))
        if args.all or args.api_coverage or args.write_laws:
            api_cmd = [
                sys.executable,
                str(formal_dir / "tools" / "api_coverage.py"),
                "--summary",
                "--check",
                "--require-api-100",
                "--write",
            ]
            timings.append((
                "100% public API coverage",
                run_step("100% public API coverage", api_cmd, formal_dir),
            ))
        if args.all or args.change_gate:
            gate_cmd = [sys.executable, str(formal_dir / "tools" / "check_change_proof_gate.py")]
            if args.base_ref:
                gate_cmd.extend(["--base-ref", args.base_ref, "--head-ref", args.head_ref])
            timings.append((
                "shipped-code proof gate",
                run_step("shipped-code proof gate", gate_cmd, formal_dir),
            ))
            gate_tests = formal_dir / "tools" / "test_change_proof_gate.py"
            if gate_tests.is_file():
                timings.append((
                    "proof gate unit tests",
                    run_step("proof gate unit tests", [sys.executable, "-m", "unittest", str(gate_tests)], formal_dir),
                ))
        if args.all or args.naming:
            timings.append((
                "naming & org gate",
                run_step(
                    "naming & org gate",
                    [sys.executable, str(formal_dir / "tools" / "check_naming_and_organization.py"), "--require-laws-manifest"],
                    formal_dir,
                ),
            ))
            naming_tests = formal_dir / "tools" / "test_naming_and_organization.py"
            if naming_tests.is_file():
                timings.append((
                    "naming gate unit tests",
                    run_step("naming gate unit tests", [sys.executable, "-m", "unittest", str(naming_tests)], formal_dir),
                ))
        if args.all or args.oracle_test:
            timings.append(("oracle self-test", run_oracle_tests(formal_dir)))
        if args.all or args.ast_constants:
            timings.append((
                "AST constant parity",
                run_step("AST constant parity", [sys.executable, str(formal_dir / "tools" / "check_ast_constants.py")], formal_dir),
            ))
        if args.all or args.cross_lang_oracle:
            timings.append((
                "cross-lang live oracle",
                run_step("cross-lang live oracle", [sys.executable, str(formal_dir / "tools" / "run_cross_lang_oracles.py")], formal_dir),
            ))
        if args.clean:
            timings.append(("lake clean", run_step("lake clean", ["lake", "clean"], formal_dir)))
            build_dir = formal_dir / "build"
            if build_dir.exists():
                shutil.rmtree(build_dir)
    except RuntimeError as exc:
        print(f"[ferroui-verify] ERROR: {exc}", file=sys.stderr)
        return 1

    total = sum(dt for _, dt in timings)
    print("\n=== FerroLean Verification Profile ===")
    for name, dt in timings:
        print(f"  {name:<24} {dt:>6.2f}s")
    print(f"  {'TOTAL':<24} {total:>6.2f}s")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
