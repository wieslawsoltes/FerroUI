/-!
  # FerroLean.Src.Dock.FerroDockSettings.Root
-/

namespace FerroLean.Src.Dock.FerroDockSettings.Root

-- 28. src/Dock/FerroDock.Settings (`dock_settings.rs:L454-501`)
inductive HostMode | default | managed | native
  deriving Repr, DecidableEq

def resolveHostMode (rootMode globalMode : HostMode) (useManaged : Bool) : HostMode :=
  if rootMode != .default then rootMode
  else if globalMode != .default then globalMode
  else if useManaged then .managed else .native

theorem dock_settings_host_mode_never_default (r g : HostMode) (um : Bool) :
    resolveHostMode r g um ≠ .default := by
  cases r <;> cases g <;> cases um <;> decide

end FerroLean.Src.Dock.FerroDockSettings.Root
