/-!
  # FerroLean.Src.FerroUIMediaApple.Root
-/

namespace FerroLean.Src.FerroUIMediaApple.Root

-- 2. src/FerroUI.Media.Apple (`lib.rs:L60-96`)
def appleImportAdmit (supported : Bool) (frameGen ctxGen frameLuid ctxLuid : Nat) : Bool :=
  supported && (frameGen == ctxGen) && (frameLuid == ctxLuid)

theorem media_apple_import_rejects_stale_gen_or_wrong_device
    (sup : Bool) (fg cg fl cl : Nat) :
    (fg ≠ cg → appleImportAdmit sup fg cg fl cl = false) ∧
    (fl ≠ cl → appleImportAdmit sup fg cg fl cl = false) := by
  unfold appleImportAdmit
  constructor <;> (intro h; simp [h])

end FerroLean.Src.FerroUIMediaApple.Root
