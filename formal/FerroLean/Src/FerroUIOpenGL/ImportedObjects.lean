/-!
  # FerroLean.Src.FerroUIOpenGL.ImportedObjects

  An image of another graphics API as a texture of a context (`src/FerroUI.OpenGL/features/external_object_imports.rs`): a name for its
  memory and one for the texture are made, and the texture is bound for a moment. A step that fails takes back what was made before
  it. The importer ends an image once, whoever asks and however often; where the context is lost its names are gone with it, and an
  image of the display is destroyed all the same.
-/

namespace FerroLean.Src.FerroUIOpenGL.ImportedObjects

/-- How many names there are in the context and the display, and which texture is bound. -/
structure Names where
  memories : Nat
  textures : Nat
  bound : Nat
  deriving DecidableEq

/-- `import_image` and `import_dma_buf`: the memory is refused, or the texture is, or neither. -/
def importImage (s : Names) (memoryFails textureFails : Bool) (texture : Nat) : Names × Bool :=
  if memoryFails = true then (s, false)
  else
    let old := s.bound
    let made := { s with memories := s.memories + 1, textures := s.textures + 1, bound := texture }
    let back := { made with bound := old }
    if textureFails = true then ({ back with memories := back.memories - 1, textures := back.textures - 1 }, false) else (back, true)

/-- An import that fails leaves nothing behind, and the texture that was bound is bound. -/
theorem a_failure_leaves_nothing (s : Names) (memoryFails textureFails : Bool) (texture : Nat)
    (failed : (importImage s memoryFails textureFails texture).2 = false) : (importImage s memoryFails textureFails texture).1 = s := by
  cases memoryFails with
  | true => rfl
  | false =>
    cases textureFails with
    | true => rfl
    | false =>
      have failed : true = false := failed
      cases failed

/-- `ImportedImageTexture`: the image until it has ended. -/
structure Importer where
  names : Names
  has : Bool

/-- `dispose`. In a lost context the texture is gone; `ofDisplay`: the memory is an image of the display. -/
def dispose (ofDisplay lost : Bool) (s : Importer) : Importer :=
  if s.has = false then s
  else
    let memories := if lost && !ofDisplay then s.names.memories else s.names.memories - 1
    let textures := if lost = true then s.names.textures else s.names.textures - 1
    ⟨{ s.names with memories, textures }, false⟩

/-- Who ends an image again does nothing. -/
theorem ended_once (ofDisplay lost again : Bool) (s : Importer) :
    dispose ofDisplay again (dispose ofDisplay lost s) = dispose ofDisplay lost s := by
  obtain ⟨names, has⟩ := s
  cases has <;> rfl

/-- An image that was imported and has ended leaves the names there were, however often it is ended. -/
theorem nothing_is_left (s : Names) (ofDisplay : Bool) (texture : Nat) (times : Nat) :
    let start : Importer := ⟨(importImage s false false texture).1, true⟩
    (Nat.repeat (dispose ofDisplay false) (times + 1) start).names = s := by
  intro start
  have once : (dispose ofDisplay false start).names = s := rfl
  have all : ∀ n, Nat.repeat (dispose ofDisplay false) (n + 1) start = dispose ofDisplay false start := by
    intro n
    induction n with
    | zero => rfl
    | succ n ih =>
      show dispose ofDisplay false (Nat.repeat (dispose ofDisplay false) (n + 1) start) = _
      rw [ih]
      exact ended_once ofDisplay false false start
  rw [all times]
  exact once

/-- An image of the display is destroyed in a lost context too: its display outlives the context. -/
theorem of_a_lost_context_the_image_of_the_display_ends (s : Names) : (dispose true true ⟨{ s with memories := s.memories + 1 }, true⟩).names = s := rfl

end FerroLean.Src.FerroUIOpenGL.ImportedObjects
