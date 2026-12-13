/-!
  # FerroLean.Src.FerroUI.ThemesMaterial.Accents
-/

namespace FerroLean.ThemesMaterial.Accents

def ensureColors (_dirty : Bool) : Bool := false
def accentKeys : List String :=
  ["SystemAccentColor", "SystemAccentColorDark1", "SystemAccentColorDark2",
   "SystemAccentColorDark3", "SystemAccentColorLight1", "SystemAccentColorLight2",
   "SystemAccentColorLight3"]

theorem material_accent_cache_ensure_idempotent_and_seven_keys (d : Bool) :
    ensureColors (ensureColors d) = false ∧
    accentKeys.length = 7 ∧ accentKeys.Nodup := by
  cases d <;> decide

end FerroLean.ThemesMaterial.Accents
