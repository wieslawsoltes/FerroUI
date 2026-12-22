/-!
  # FerroLean.Bindings.Avalonia.FramesOfTextures

  What an application draws with OpenGL for the composition (`native/src/members_opengl.rs`): a context, textures made with it,
  and frames drawn into a texture. FerroUI's texture has its context weakly, and a frame ends with its texture. .NET has a
  handle of each, and its collector gives them back in any order. So the handle of a texture holds the context, and that of a
  frame holds the texture.

  The laws are about every history of handles of one context, one texture and its frames.
-/

namespace FerroLean.Bindings.Avalonia.FramesOfTextures

/-- How many handles .NET has of each. -/
structure Handles where
  context : Nat := 1
  texture : Nat := 0
  frames : Nat := 0

inductive Act where
  | makeTexture
  | beginFrame
  | releaseContext
  | releaseTexture
  | releaseFrame

/-- Something is there while a handle of it is, or something that holds it. `holds` is whether a handle holds what it was made with. -/
def textureLives (holds : Bool) (h : Handles) : Bool := decide (0 < h.texture) || (holds && decide (0 < h.frames))
def contextLives (holds : Bool) (h : Handles) : Bool := decide (0 < h.context) || (holds && textureLives holds h)

/-- A call for a texture needs a handle of the context, and one for a frame a handle of the texture. -/
def step (h : Handles) : Act → Handles
  | .makeTexture => match h.context with | 0 => h | _ + 1 => { h with texture := h.texture + 1 }
  | .beginFrame => match h.texture with | 0 => h | _ + 1 => { h with frames := h.frames + 1 }
  | .releaseContext => { h with context := h.context - 1 }
  | .releaseTexture => { h with texture := h.texture - 1 }
  | .releaseFrame => { h with frames := h.frames - 1 }

def run (acts : List Act) : Handles := acts.foldl step {}

/-- As long as .NET has a frame, the texture and the context it is drawn with are there, whatever else was given back. -/
theorem a_frame_has_its_texture_and_context (acts : List Act) (drawing : 0 < (run acts).frames) :
    textureLives true (run acts) = true ∧ contextLives true (run acts) = true := by
  have lives : textureLives true (run acts) = true := by
    unfold textureLives
    rw [decide_eq_true drawing]
    exact Bool.or_true _
  refine ⟨lives, ?_⟩
  unfold contextLives
  rw [lives]
  exact Bool.or_true _

/-- Counterexample: where a handle holds nothing, one that begins a frame and lets go of the rest draws into a texture that is gone. -/
theorem without_the_hold_it_is_drawn_into_nothing :
    let h := run [.makeTexture, .beginFrame, .releaseTexture, .releaseContext]
    (h.frames, textureLives false h, contextLives false h, textureLives true h, contextLives true h) = (1, false, false, true, true) := by decide

/-- When everything was given back, nothing is left: none of the three holds itself. -/
theorem nothing_holds_itself : textureLives true ⟨0, 0, 0⟩ = false ∧ contextLives true ⟨0, 0, 0⟩ = false := by decide

end FerroLean.Bindings.Avalonia.FramesOfTextures
