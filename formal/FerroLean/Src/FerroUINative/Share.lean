/-!
  # src/FerroUI.Native :: macOS Sharing Service Picker (`mac_os_share.rs`, #1848)
-/

namespace FerroLean.Src.FerroUINative.Share

/-- `mac_os_share.rs`: share feature flag gates macOS `NSSharingServicePicker` support cleanly. -/
def macosShareSupported (featureEnabled hasTopLevel : Bool) : Bool :=
  featureEnabled && hasTopLevel

theorem macos_share_requires_feature_and_top_level (featureEnabled hasTopLevel : Bool) :
    macosShareSupported featureEnabled hasTopLevel = true ↔
      featureEnabled = true ∧ hasTopLevel = true := by
  unfold macosShareSupported
  cases featureEnabled <;> cases hasTopLevel <;> simp

end FerroLean.Src.FerroUINative.Share
