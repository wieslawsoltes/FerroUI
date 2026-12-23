/-!
  # FerroLean.Src.FerroUIDesktop.Root
-/

namespace FerroLean.Src.FerroUIDesktop.Root

-- 22. src/FerroUI.Desktop (`app_builder_desktop_extensions.rs:L62-111`)
def macosQuartzBranch (q _s _v : Bool) : Bool := q

def macosSkiaBranch (q s _v : Bool) : Bool := s && !q

def macosVelloBranch (q s v : Bool) : Bool := v && !s && !q

theorem desktop_macos_renderer_branches_mutually_exclusive (q s v : Bool) :
    (if macosQuartzBranch q s v then 1 else 0) +
    (if macosSkiaBranch q s v then 1 else 0) +
    (if macosVelloBranch q s v then 1 else 0) ≤ 1 := by
  cases q <;> cases s <;> cases v <;> decide

end FerroLean.Src.FerroUIDesktop.Root
