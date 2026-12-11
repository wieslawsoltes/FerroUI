/-!
  # FerroLean.Src.FerroUI.OpenGL
-/

namespace FerroLean.Graphics

/-- Fixed `OpenGL` swapchain `cleanup_and_find_next_entry` (fixes Bug #1!):
    broken entries are disposed & skipped (NEVER returned as reusable!). -/
def glSwapchainCanReuse (broken matchesFmt ready : Bool) : Bool :=
  !broken && matchesFmt && ready

theorem opengl_swapchain_never_reuses_broken (matchesFmt ready : Bool) :
    glSwapchainCanReuse true matchesFmt ready = false := rfl

end FerroLean.Graphics
