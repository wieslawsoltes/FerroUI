/-!
  # FerroLean.Src.FerroUIMediaVideoLinux.Root
-/

namespace FerroLean.Src.FerroUIMediaVideoLinux.Root

-- 20. src/FerroUI.Media.Video.Linux (`lib.rs:L18-36`)
def pctEncByteLen (isUnreserved : Bool) : Nat := if isUnreserved then 1 else 3

def fileUriLen (flags : List Bool) : Nat := 7 + (flags.map pctEncByteLen).foldl (· + ·) 0

private theorem foldl_add_bounds (acc : Nat) (flags : List Bool) :
    acc + flags.length ≤ (flags.map pctEncByteLen).foldl (· + ·) acc ∧
    (flags.map pctEncByteLen).foldl (· + ·) acc ≤ acc + 3 * flags.length := by
  induction flags generalizing acc with
  | nil => simp
  | cons f tl ih =>
    simp only [List.map_cons, List.foldl_cons, List.length_cons]
    have hstep := ih (acc + pctEncByteLen f)
    cases f
    · simp only [pctEncByteLen, Bool.false_eq_true, ↓reduceIte] at hstep ⊢; omega
    · simp only [pctEncByteLen, ↓reduceIte] at hstep ⊢; omega

theorem media_video_linux_file_uri_length_bounds (flags : List Bool) :
    7 + flags.length ≤ fileUriLen flags ∧ fileUriLen flags ≤ 7 + 3 * flags.length := by
  unfold fileUriLen
  have h := foldl_add_bounds 0 flags
  omega

end FerroLean.Src.FerroUIMediaVideoLinux.Root
