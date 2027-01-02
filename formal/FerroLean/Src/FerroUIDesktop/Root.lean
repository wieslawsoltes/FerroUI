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

def desktopMedia3dBackend (media3d backendEnabled : Bool) : Bool :=
  media3d && backendEnabled

theorem desktop_media3d_opt_in_propagates_to_enabled_backends
    (media3d skia vello quartz direct2d : Bool) :
    (media3d = false →
      desktopMedia3dBackend media3d skia = false ∧
      desktopMedia3dBackend media3d vello = false ∧
      desktopMedia3dBackend media3d quartz = false ∧
      desktopMedia3dBackend media3d direct2d = false) ∧
    (media3d = true →
      desktopMedia3dBackend media3d skia = skia ∧
      desktopMedia3dBackend media3d vello = vello ∧
      desktopMedia3dBackend media3d quartz = quartz ∧
      desktopMedia3dBackend media3d direct2d = direct2d) := by
  cases media3d <;> cases skia <;> cases vello <;> cases quartz <;> cases direct2d <;> decide

/-- The parts of the system menus of macOS that the feature `platform-menu` links: the NSMenu of
    the native crate, and the windowing subsystem that turns it on for the controls. -/
def desktopPlatformMenuParts (platformMenu : Bool) : Bool × Bool := (platformMenu, platformMenu)

theorem desktop_platform_menu_links_the_menu_and_what_enables_it (platformMenu : Bool) :
    (desktopPlatformMenuParts platformMenu).1 = (desktopPlatformMenuParts platformMenu).2 ∧
    desktopPlatformMenuParts false = (false, false) := ⟨rfl, rfl⟩

end FerroLean.Src.FerroUIDesktop.Root
