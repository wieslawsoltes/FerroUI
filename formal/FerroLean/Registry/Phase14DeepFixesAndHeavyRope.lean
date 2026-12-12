import FerroLean.Core.LawEntry

namespace FerroLean.Registry

def lawsPhase14DeepFixesAndHeavyRope : List LawEntry := [
  -- Utf16Rope Heavy-Branch AVL Leaf-Packing Proof (src/FerroUI.Edit.Core)
  LawEntry.mk "FerroLean.Performance.Utf16RopeHeavyBranchProof.avl_heavy_branch_linear_leaf_cap" "Performance/MemoryEdit" "src/FerroUI.Edit.Core/utils/rope.rs" "L119-L202" "Inductive proof: every AVL heavy-branch Utf16Rope satisfies 512 * leaves < 3 * totalLen (true O(N/512) bound).",
  LawEntry.mk "FerroLean.Performance.Utf16RopeHeavyBranchProof.merge_or_branch_preserves_len_and_heavy" "Performance/MemoryEdit" "src/FerroUI.Edit.Core/utils/rope.rs" "L119-L175" "merge_or_branch in Utf16Rope::balance preserves exact length and the heavy-branch invariant on every rotation.",
  LawEntry.mk "FerroLean.Performance.Utf16RopeHeavyBranchProof.merge_or_branch_eliminates_tiny_branch_counterexample" "Performance/MemoryEdit" "src/FerroUI.Edit.Core/utils/rope.rs" "L119-L130" "merge_or_branch merges two 1-unit leaves into a single leaf, eliminating the 512x leaf-amplification counterexample.",
  -- FerroUI.Base Wave 2 Fixes (src/FerroUI.Base)
  LawEntry.mk "FerroLean.Performance.LayoutStyleMemoryWave2Fixes.not_selector_in_template_preserves_previous" "Performance/Styling" "src/FerroUI.Base/styling/not_selector.rs" "L22-L26" "NotSelector::in_template preserves template scope across both previous and argument selectors.",
  LawEntry.mk "FerroLean.Performance.LayoutStyleMemoryWave2Fixes.control_theme_based_on_cycle_terminates" "Performance/Styling" "src/FerroUI.Base/styled_element.rs" "L1179-L1200" "ControlTheme::based_on visited-set traversal terminates on cyclic theme graphs without stack overflow.",
  LawEntry.mk "FerroLean.Performance.LayoutStyleMemoryWave2Fixes.object_pool_cas_bounded_and_overflow_free" "Performance/Memory" "src/FerroUI.Base/utilities/object_pool.rs" "L71-L86" "ObjectPool::return_item atomic CAS preserves count <= max_size and prevents i32::MAX overflow.",
  LawEntry.mk "FerroLean.Performance.LayoutStyleMemoryWave2Fixes.release_burst_zst_never_spurious" "Performance/Memory" "src/FerroUI.Base/utilities/resting.rs" "L65-L75" "ReleaseAtRest release_burst! maps ZST item_bytes=0 to usize::MAX so Vec<()> never triggers spurious bursts.",
  LawEntry.mk "FerroLean.Performance.LayoutStyleMemoryWave2Fixes.value_store_reparent_clears_inherited_lookups" "Performance/Memory" "src/FerroUI.Base/property_store/value_store.rs" "L980-L1118" "ValueStore clears inherited_lookups on reparent/detach to drop stale strong ancestor Rc references.",
  -- FerroUI.Controls Wave 2 Fixes (src/FerroUI.Controls)
  LawEntry.mk "FerroLean.Performance.GridWrapVspWave2Fixes.grid_choose_zero_star_returns_some_true" "Performance/LayoutPanels" "src/FerroUI.Controls/grid.rs" "L2683-L2704" "Grid::choose guards min_ratio <= 0.0 -> Some(true), eliminating 0/0 NaN inversion on 0* definitions.",
  LawEntry.mk "FerroLean.Performance.GridWrapVspWave2Fixes.wrap_panel_spacing_count_nonneg" "Performance/LayoutPanels" "src/FerroUI.Controls/wrap_panel.rs" "L314-L355" "WrapPanel::arrange clamps spacing_count >= 0 so all-invisible lines never subtract negative spacing.",
  LawEntry.mk "FerroLean.Performance.GridWrapVspWave2Fixes.vsp_nearing_edge_symmetric_and_bug_witness" "Performance/Virtualization" "src/FerroUI.Controls/virtualizing_stack_panel.rs" "L1908-L1935" "VirtualizingStackPanel nearing_edge |= !has_reached_end is symmetric and never clobbers leading-edge measure.",
  -- Browser WebGPU & A11y Memory Bounds (src/Browser/FerroUI.Browser)
  LawEntry.mk "FerroLean.Performance.BrowserBridgeBoundedQueues.webgpu_bridge_queues_strictly_bounded_and_fail_closed" "Performance/MemoryBrowser" "src/Browser/FerroUI.Browser/webapp/modules/ferroui/rendering/progpuWebGpuBridge.ts" "L488-L802" "ProGpuWebGpuBridge bounds pendingPackets <= 64 and validationErrors <= 256 and fails closed on init failure.",
  LawEntry.mk "FerroLean.Performance.BrowserBridgeBoundedQueues.browser_a11y_next_id_never_zero_root_sentinel" "Performance/MemoryBrowser" "src/Browser/FerroUI.Browser/browser_accessibility.rs" "L660-L672" "BrowserAccessibility::node_for skips 0 on 32-bit next_id wraparound to prevent root-sentinel collision."
]

end FerroLean.Registry
