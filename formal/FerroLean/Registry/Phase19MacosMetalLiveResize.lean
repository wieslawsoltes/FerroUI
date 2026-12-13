import FerroLean.Core.LawEntry

namespace FerroLean.Registry

def lawsPhase19MacosMetalLiveResize : List LawEntry := [
  LawEntry.mk "FerroLean.Native.FerroUINative.MetalLiveResizeDeep.metal_end_live_resize_gates_background_until_main_queue" "platformOs" "native/FerroUI.Native/src/OSX/metal.mm" "L259-L296" "SetInLiveResize(false) clears _inLiveResize immediately, keeps background rendering gated via _pendingMainThreadTransaction, and releases presentsWithTransaction on the main queue.",
  LawEntry.mk "FerroLean.Native.FerroUINative.MetalLiveResizeDeep.metal_zoom_restore_synchronous_paint_releases_presentation" "platformOs" "native/FerroUI.Native/src/OSX/metal.mm" "L259-L350" "A synchronous main-thread paint between SetInLiveResize(false) and the main-queue turn supersedes the generation, schedules its own EndMainThreadTransaction completion, and unblocks background frames.",
  LawEntry.mk "FerroLean.Native.FerroUINative.MetalLiveResizeDeep.metal_restarted_live_resize_protected_from_stale_completion" "platformOs" "native/FerroUI.Native/src/OSX/metal.mm" "L259-L296" "A subsequent SetInLiveResize(true) before the deferred completion runs stays transactional and rejects stale main-queue completions."
]

end FerroLean.Registry
