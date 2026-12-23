/-!
  # FerroLean.Src.FerroUIOpenGL.RootPart01
-/

namespace FerroLean.Src.FerroUIOpenGL.RootPart01

/-- Fixed `OpenGL` swapchain `cleanup_and_find_next_entry` (fixes Bug #1!):
    broken entries are disposed & skipped (NEVER returned as reusable!). -/
def glSwapchainCanReuse (broken matchesFmt ready : Bool) : Bool :=
  !broken && matchesFmt && ready

theorem opengl_swapchain_never_reuses_broken (matchesFmt ready : Bool) :
    glSwapchainCanReuse true matchesFmt ready = false := rfl

end FerroLean.Src.FerroUIOpenGL.RootPart01
