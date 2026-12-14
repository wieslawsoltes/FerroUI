import FerroLean.Core.LawEntry

namespace FerroLean.Registry

def lawsPhase18Ieee754DeepBackends : List LawEntry := [
  -- IEEE-754 binary64 math utilities, layout rounding & dispatcher queue (src/FerroUI.Base)
  LawEntry.mk "FerroLean.Src.FerroUI.Base.Ieee754AndConcurrencyDeep.base_math_utilities_min_max_nan_and_signed_zero" "Core/IEEE754" "src/FerroUI.Base/utilities/math_utilities.rs" "L11-L39" "Bit-level proof that math_utilities::min/max propagate NaN and order -0.0 < +0.0.",
  LawEntry.mk "FerroLean.Src.FerroUI.Base.Ieee754AndConcurrencyDeep.base_math_utilities_equals_equivalence" "Core/IEEE754" "src/FerroUI.Base/utilities/math_utilities.rs" "L75-L77" "Bit-level proof that math_utilities::equals is reflexive (including NaN) and symmetric (equating -0.0 and +0.0).",
  LawEntry.mk "FerroLean.Src.FerroUI.Base.Ieee754AndConcurrencyDeep.base_layout_helper_round_ties_even_idempotent_and_half_bound" "Core/IEEE754" "src/FerroUI.Base/layout/layout_helper.rs" "L260-L302" "IEEE-754 round_ties_even banker's rounding is idempotent and stays within <= 0.5 px error.",
  LawEntry.mk "FerroLean.Src.FerroUI.Base.Ieee754AndConcurrencyDeep.dispatcher_priority_queue_pool_conservation" "Core/Concurrency" "src/FerroUI.Base/threading/dispatcher_priority_queue.rs" "L89-L149" "DispatcherPriorityQueue slab pool conserves live + free = capacity across enqueue and remove.",
  LawEntry.mk "FerroLean.Src.FerroUI.Base.Ieee754AndConcurrencyDeep.dispatcher_priority_queue_max_chain_bounded" "Core/Concurrency" "src/FerroUI.Base/threading/dispatcher_priority_queue.rs" "L74-L87" "DispatcherPriorityQueue u32 non_empty_chains bitmask yields max_chain strictly < 32.",
  LawEntry.mk "FerroLean.Src.FerroUI.Base.Ieee754AndConcurrencyDeep.dispatcher_priority_queue_max_chain_vectors" "Core/Concurrency" "src/FerroUI.Base/threading/dispatcher_priority_queue.rs" "L74-L87" "Highest-priority bitmask selection returns none on empty and highest set priority index otherwise.",
  -- Skia Graphite band_queue MPSC concurrency (src/Skia/FerroUI.Skia)
  LawEntry.mk "FerroLean.Src.Skia.FerroUISkia.BandQueueConcurrencyDeep.band_queue_zero_lost_wakeup_on_send" "Skia/Concurrency" "src/Skia/FerroUI.Skia/gpu/graphite/band_queue.rs" "L61-L75" "band_queue Sender::send always wakes a parked receiver under the shared mutex (zero lost wakeups).",
  LawEntry.mk "FerroLean.Src.Skia.FerroUISkia.BandQueueConcurrencyDeep.band_queue_zero_lost_wakeup_on_last_sender_drop" "Skia/Concurrency" "src/Skia/FerroUI.Skia/gpu/graphite/band_queue.rs" "L85-L98" "band_queue final Sender::drop always notifies a parked receiver so recv cannot deadlock.",
  LawEntry.mk "FerroLean.Src.Skia.FerroUISkia.BandQueueConcurrencyDeep.band_queue_recv_terminates_cleanly_when_empty_and_no_senders" "Skia/Concurrency" "src/Skia/FerroUI.Skia/gpu/graphite/band_queue.rs" "L103-L123" "band_queue Receiver::recv returns None cleanly when empty and all senders have dropped.",
  LawEntry.mk "FerroLean.Src.Skia.FerroUISkia.BandQueueConcurrencyDeep.band_queue_recv_preserves_wf" "Skia/Concurrency" "src/Skia/FerroUI.Skia/gpu/graphite/band_queue.rs" "L103-L123" "band_queue Receiver::recv preserves parked-only-when-empty-with-live-senders invariant.",
  -- Markup CharacterReader behavioral proofs (src/Markup/FerroUI.Markup.Syntax)
  LawEntry.mk "FerroLean.Src.Markup.FerroUIMarkupSyntax.CharacterReaderDeep.character_reader_take_progress_and_conservation" "Markup/Parser" "src/Markup/FerroUI.Markup.Syntax/character_reader.rs" "L125-L159" "CharacterReader::take preserves position + remaining = initial length and fails closed at EOF.",
  LawEntry.mk "FerroLean.Src.Markup.FerroUIMarkupSyntax.CharacterReaderDeep.character_reader_drain_terminates_at_eof" "Markup/Parser" "src/Markup/FerroUI.Markup.Syntax/character_reader.rs" "L125-L159" "Repeated CharacterReader::take reaches EOF in exact char-length steps.",
  LawEntry.mk "FerroLean.Src.Markup.FerroUIMarkupSyntax.CharacterReaderDeep.character_reader_bmp_and_whitespace_boundaries" "Markup/Parser" "src/Markup/FerroUI.Markup.Syntax/character_reader.rs" "L24-L33" "CharacterReader BMP predicate splits at U+10000 and includes U+001C..U+001F separators.",
  -- Browser SoftwareRenderTarget & ResizeHandler behavioral proofs (src/Browser/FerroUI.Browser)
  LawEntry.mk "FerroLean.Src.Browser.FerroUIBrowser.BrowserRenderResizeDeep.browser_software_unpremul_in_u8_and_opaque_white" "Browser/Rendering" "src/Browser/FerroUI.Browser/webapp/modules/ferroui/rendering/softwareRenderTarget.ts" "L57-L85" "SoftwareRenderTarget.unpremultiply clamps all straight-alpha channels to [0, 255] and maps premul (a, a) -> 255.",
  LawEntry.mk "FerroLean.Src.Browser.FerroUIBrowser.BrowserRenderResizeDeep.browser_resize_dpr_always_positive" "Browser/Resize" "src/Browser/FerroUI.Browser/webapp/modules/ferroui/rendering/resizeHandler.ts" "L10-L13" "ResizeHandler.currentDpr always returns a strictly positive ratio (defaulting non-finite/non-positive to 1).",
  LawEntry.mk "FerroLean.Src.Browser.FerroUIBrowser.BrowserRenderResizeDeep.browser_resize_resolved_dimensions_nonneg" "Browser/Resize" "src/Browser/FerroUI.Browser/webapp/modules/ferroui/rendering/resizeHandler.ts" "L83-L101" "ResizeHandler.onResize always emits non-negative physical pixel dimensions.",
  LawEntry.mk "FerroLean.Src.Browser.FerroUIBrowser.BrowserRenderResizeDeep.browser_resize_rejects_retina_doubling_and_stale_halving" "Browser/Resize" "src/Browser/FerroUI.Browser/webapp/modules/ferroui/rendering/resizeHandler.ts" "L88-L100" "ResizeHandler ±1px device-box consistency guard rejects Retina 2x doubling at DPR=1 and stale 1x halving at DPR=2.",
  -- Vulkan fence & swapchain lifecycle (src/FerroUI.Vulkan)
  LawEntry.mk "FerroLean.Src.FerroUI.Vulkan.SwapchainFenceDeep.vulkan_fence_disposed_absorbing_and_rejects_reset" "Vulkan/Sync" "src/FerroUI.Vulkan/interop/vulkan_fence.rs" "L13-L49" "Disposed Vulkan fences reject reset and never transition back to live state.",
  LawEntry.mk "FerroLean.Src.FerroUI.Vulkan.SwapchainFenceDeep.vulkan_fence_signal_reset_roundtrip" "Vulkan/Sync" "src/FerroUI.Vulkan/interop/vulkan_fence.rs" "L13-L49" "Signaled Vulkan fences reset cleanly to unsignaled while remaining live.",
  LawEntry.mk "FerroLean.Src.FerroUI.Vulkan.SwapchainFenceDeep.vulkan_swapchain_frame_slot_in_bounds" "Vulkan/Swapchain" "src/FerroUI.Vulkan/vulkan_khr_surface_render_target.rs" "L38-L60" "Swapchain frame ring index stays strictly below imageCount for any positive swapchain count."
]

end FerroLean.Registry
