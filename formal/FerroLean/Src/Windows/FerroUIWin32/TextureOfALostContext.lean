/-!
  # FerroLean.Src.Windows.FerroUIWin32.TextureOfALostContext

  A shared texture is given back at its end (`src/Windows/FerroUI.Win32/open_gl/angle/angle_external_d3d11_texture2_d.rs`), which may come twice: by its
  owner, and when it is dropped. The context of it may be lost by then, or be lost only when it is asked for.

  * The name of the texture is given back once at most, and never to a context that is not current.
  * With a lost context it is forgotten: its textures went with it.
-/

namespace FerroLean.Src.Windows.FerroUIWin32.TextureOfALostContext

/-- The name of the texture, 0 for none, and the names given back so far. -/
structure Texture where
  name : Nat
  given_back : List Nat := []
deriving DecidableEq

/-- `dispose`. `known_lost`: the context says so; `becomes_current`: it can be made current. -/
def dispose (texture : Texture) (known_lost becomes_current : Bool) : Texture :=
  if known_lost = false ∧ texture.name ≠ 0 ∧ becomes_current = true then { name := 0, given_back := texture.name :: texture.given_back }
  else { texture with name := 0 }

theorem a_lost_context_gets_nothing (texture : Texture) (known_lost becomes_current : Bool) (lost : known_lost = true ∨ becomes_current = false) :
    dispose texture known_lost becomes_current = { texture with name := 0 } := by
  rcases lost with is | is <;> subst is <;> simp [dispose]

/-- Whatever the ends are, the first one decides. -/
theorem given_back_once (ends : List (Bool × Bool)) : ∀ texture : Texture, texture.name = 0 →
    ends.foldl (fun texture one => dispose texture one.1 one.2) texture = texture := by
  induction ends with
  | nil => intro texture _; rfl
  | cons one ends ih =>
    intro texture none
    obtain ⟨its, before⟩ := texture
    change its = 0 at none
    subst none
    have same : dispose { name := 0, given_back := before } one.1 one.2 = { name := 0, given_back := before } := by simp [dispose]
    rw [List.foldl_cons, same]
    exact ih _ rfl

theorem the_name_is_gone_after_the_first_end (texture : Texture) (known_lost becomes_current : Bool) :
    (dispose texture known_lost becomes_current).name = 0 := by
  unfold dispose
  split <;> rfl

end FerroLean.Src.Windows.FerroUIWin32.TextureOfALostContext
