/-!
  # FerroLean.Src.FerroUIOpenGL.EglSwitch

  What is current on a thread while a context of OpenGL is switched to (`src/FerroUI.OpenGL/egl/egl_current.rs`): an API, and a display
  with a context and the surfaces it draws to and reads from, or nothing. `switch` reads it, ends it, and makes the context
  current. Where EGL refuses, and at the end of what was switched to, what was before is current again.

  EGL is a function here that says which switches it refuses. What was current before is taken again (`takes`), except for
  a context that was lost in between.
-/

namespace FerroLean.Src.FerroUIOpenGL.EglSwitch

/-- A display, a context, and the surfaces it draws to and reads from. -/
structure Bound where
  display : Nat
  context : Nat
  draw : Nat
  read : Nat
  deriving DecidableEq

/-- Nothing is current. -/
def nothing : Bound := ⟨0, 0, 0, 0⟩

structure Thread where
  api : Nat
  bound : Bound
  deriving DecidableEq

/-- `eglMakeCurrent`: without a context nothing is current then; a switch that is refused changes nothing. -/
def makeCurrent (refuses : Bound → Bool) (t : Thread) (to : Bound) : Thread :=
  if to.context = 0 then { t with bound := nothing } else if refuses to = true then t else { t with bound := to }

/-- `EglCurrent::read`: without a display nothing is current, which is said with a display that there is. -/
def read (t : Thread) (display : Nat) : Thread := if t.bound.display = 0 then ⟨t.api, ⟨display, 0, 0, 0⟩⟩ else t

/-- `EglCurrent::restore`. -/
def restore (refuses : Bound → Bool) (old t : Thread) : Thread := makeCurrent refuses { t with api := old.api } old.bound

/-- `EglCurrent::switch`, with whether EGL took it. -/
def switch (refuses : Bound → Bool) (t : Thread) (api : Nat) (to : Bound) : Thread × Bool :=
  let unbound := makeCurrent refuses { t with api := api } ⟨to.display, 0, 0, 0⟩
  if refuses to = true then (restore refuses (read t to.display) unbound, false) else (makeCurrent refuses unbound to, true)

/-- What can be current: nothing, or a context of a display. -/
def Thread.fits (t : Thread) : Prop := t.bound = nothing ∨ (t.bound.display ≠ 0 ∧ t.bound.context ≠ 0)

/-- What was before is current again, from whatever is current now. -/
theorem restored (refuses : Bound → Bool) (t now : Thread) (display : Nat) (fits : t.fits) (takes : refuses t.bound = false) :
    restore refuses (read t display) now = t := by
  obtain ⟨api, bound⟩ := t
  rcases fits with empty | ⟨hasDisplay, hasContext⟩
  · have empty : bound = nothing := empty
    subst empty
    simp [restore, read, nothing, makeCurrent]
  · have hasDisplay : bound.display ≠ 0 := hasDisplay
    have hasContext : bound.context ≠ 0 := hasContext
    have takes : refuses bound = false := takes
    simp [restore, read, makeCurrent, hasDisplay, hasContext, takes]

/-- A switch that is refused leaves the thread as it was. -/
theorem refused_changes_nothing (refuses : Bound → Bool) (t : Thread) (api : Nat) (to : Bound) (fits : t.fits)
    (takes : refuses t.bound = false) (refused : (switch refuses t api to).2 = false) : (switch refuses t api to).1 = t := by
  by_cases is : refuses to = true
  · have here : (switch refuses t api to).1 =
        restore refuses (read t to.display) (makeCurrent refuses { t with api := api } ⟨to.display, 0, 0, 0⟩) := by
      simp [switch, is]
    rw [here]
    exact restored refuses t _ to.display fits takes
  · simp [switch, is] at refused

/-- After the end of a switch, whatever was switched to meanwhile, the thread is as it was. -/
theorem ended_it_is_as_before (refuses : Bound → Bool) (t meanwhile : Thread) (display : Nat) (fits : t.fits)
    (takes : refuses t.bound = false) : restore refuses (read t display) meanwhile = t :=
  restored refuses t meanwhile display fits takes

/-- Counterexample: a switch that is refused and does not make what was before current again leaves the thread without a context. -/
theorem left_alone_nothing_is_current :
    let t : Thread := ⟨1, ⟨5, 7, 0, 0⟩⟩
    let refuses : Bound → Bool := fun b => b.context == 9
    (makeCurrent refuses (makeCurrent refuses t ⟨5, 0, 0, 0⟩) ⟨5, 9, 0, 0⟩).bound = nothing := by decide

end FerroLean.Src.FerroUIOpenGL.EglSwitch
