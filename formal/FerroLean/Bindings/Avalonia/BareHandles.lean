/-!
  # FerroLean.Bindings.Avalonia.BareHandles

  Weak handles that FerroUI has without a serial: the one of an element, of a binding expression and of a template
  (`FerroWeak.cs`, `managed.rs`, `managed_binding.rs`). A call finds whatever has the handle now. So a handle may be
  reused only when nothing names it any more, the frames that are running included; one that is forgotten and never
  reused needs no such care.
-/

namespace FerroLean.Bindings.Avalonia.BareHandles

structure State where
  /-- The object a handle stands for. -/
  target : Nat → Option Nat
  /-- The handles that wait for the next object, the last one first (`Stack`). -/
  unused : List Nat
  /-- What FerroUI has, or a running call of it: handle and the object it was for. -/
  names : List (Nat × Nat)
  next : Nat
  objects : Nat

def start : State := ⟨fun _ => none, [], [], 0, 0⟩

inductive Op where
  /-- An object takes a handle, and FerroUI gets the name. -/
  | make
  /-- FerroUI, and every call that runs, has dropped a name. -/
  | dropName (name : Nat × Nat)
  /-- The object of a name goes; its handle stands for nothing and may be reused. -/
  | release (name : Nat × Nat)
  /-- As `release`, but the handle is never reused. -/
  | forget (name : Nat × Nat)
  deriving DecidableEq

/-- `careful` says whether a handle is reused only when nothing names it. -/
def step (careful : Bool) (s : State) : Op → State
  | .make =>
    match s.unused with
    | [] => { s with target := fun h => if h = s.next then some s.objects else s.target h
                     names := (s.next, s.objects) :: s.names, next := s.next + 1, objects := s.objects + 1 }
    | h :: rest => { s with target := fun x => if x = h then some s.objects else s.target x
                            names := (h, s.objects) :: s.names, unused := rest, objects := s.objects + 1 }
  | .dropName name => { s with names := s.names.filter (· != name) }
  | .release name =>
    if s.target name.1 = some name.2 then
      { s with target := fun h => if h = name.1 then none else s.target h
               unused := if careful ∧ (s.names.any (fun n => n.1 == name.1)) then s.unused else name.1 :: s.unused }
    else s
  | .forget name =>
    if s.target name.1 = some name.2 then { s with target := fun h => if h = name.1 then none else s.target h } else s

def run (careful : Bool) (ops : List Op) : State := ops.foldl (step careful) start

/-- A name reaches an object it was not made for. -/
def astray (s : State) : Bool := s.names.any (fun n => s.target n.1 != none && s.target n.1 != some n.2)

/-- A binding is disposed and another is made while a call of the first one still runs: what that call does next
    reaches the new binding, which has the handle that was released last. -/
theorem reuse_under_a_running_call_goes_astray : astray (run false [.make, .release (0, 0), .make]) = true := by decide

/-- The same with the handle forgotten, or reused only when nothing names it. -/
theorem forgetting_or_waiting_does_not :
    astray (run false [.make, .forget (0, 0), .make]) = false ∧ astray (run true [.make, .release (0, 0), .make]) = false ∧
    astray (run false [.make, .release (0, 0), .dropName (0, 0), .make]) = false := by decide

structure Sound (s : State) : Prop where
  fresh : ∀ h, s.next ≤ h → s.target h = none
  names : ∀ n, n ∈ s.names → n.1 < s.next
  unused : ∀ h, h ∈ s.unused → h < s.next ∧ s.target h = none ∧ ∀ n, n ∈ s.names → n.1 ≠ h
  once : s.unused.Nodup
  own : ∀ n o, n ∈ s.names → s.target n.1 = some o → o = n.2

theorem step_is_sound (s : State) (h : Sound s) (op : Op) : Sound (step true s op) := by
  cases op with
  | make =>
    simp only [step]; split
    · rename_i none_
      refine ⟨fun x hx => ?_, fun n hn => ?_, by simp [none_], by simp [none_], fun n o hn ho => ?_⟩
      · simp only at hx ⊢; rw [ite_eq_right (by omega)]; exact h.fresh x (by omega)
      · rcases List.mem_cons.mp hn with e | e
        · rw [e]; exact Nat.lt_succ_self _
        · exact Nat.lt_succ_of_lt (h.names n e)
      · simp only at ho
        rcases List.mem_cons.mp hn with e | e
        · subst e; simpa using ho.symm
        · have := h.names n e
          rw [ite_eq_right (by omega)] at ho; exact h.own n o e ho
    · rename_i x rest list
      have first := h.unused x (by rw [list]; exact List.mem_cons_self ..)
      have once := List.nodup_cons.mp (list ▸ h.once)
      refine ⟨fun y hy => ?_, fun n hn => ?_, fun y hy => ?_, once.2, fun n o hn ho => ?_⟩
      · simp only; rw [ite_eq_right (by have := first.1; simp only at hy; omega)]; exact h.fresh y hy
      · rcases List.mem_cons.mp hn with e | e
        · rw [e]; exact first.1
        · exact h.names n e
      · have old := h.unused y (by rw [list]; exact List.mem_cons_of_mem _ hy)
        have ne : y ≠ x := fun e => once.1 (e ▸ hy)
        refine ⟨old.1, by simp only [ne, ite_false]; exact old.2.1, fun n hn => ?_⟩
        rcases List.mem_cons.mp hn with e | e
        · rw [e]; exact fun q => ne q.symm
        · exact old.2.2 n e
      · simp only at ho
        rcases List.mem_cons.mp hn with e | e
        · subst e; simpa using ho.symm
        · rw [ite_eq_right (first.2.2 n e)] at ho; exact h.own n o e ho
  | dropName name =>
    have less : ∀ n, n ∈ s.names.filter (· != name) → n ∈ s.names := fun n hn => (List.mem_filter.mp hn).1
    exact ⟨h.fresh, fun n hn => h.names n (less n hn), fun x hx => ⟨(h.unused x hx).1, (h.unused x hx).2.1, fun n hn => (h.unused x hx).2.2 n (less n hn)⟩,
      h.once, fun n o hn ho => h.own n o (less n hn) ho⟩
  | release name =>
    simp only [step]; split
    · rename_i there
      have inside : name.1 < s.next := by
        by_cases c : name.1 < s.next
        · exact c
        · rw [h.fresh name.1 (by omega)] at there; cases there
      have notUnused : name.1 ∉ s.unused := fun c => by rw [(h.unused _ c).2.1] at there; cases there
      have gone : ∀ x o, (if x = name.1 then none else s.target x) = some o → s.target x = some o := by
        intro x o hx; split at hx
        · cases hx
        · exact hx
      have quiet : ∀ x, s.target x = none → (if x = name.1 then none else s.target x) = none := by
        intro x hx; split
        · rfl
        · exact hx
      refine ⟨fun x hx => quiet x (h.fresh x hx), h.names, fun x hx => ?_, ?_, fun n o hn ho => h.own n o hn (gone _ _ ho)⟩
      · simp only at hx
        split at hx
        · have := h.unused x hx; exact ⟨this.1, quiet x this.2.1, this.2.2⟩
        · rename_i free
          rcases List.mem_cons.mp hx with e | e
          · subst e
            refine ⟨inside, by simp, fun n hn c => free ⟨trivial, List.any_eq_true.mpr ⟨n, hn, by simp [c]⟩⟩⟩
          · have := h.unused x e; exact ⟨this.1, quiet x this.2.1, this.2.2⟩
      · simp only; split
        · exact h.once
        · exact List.nodup_cons.mpr ⟨notUnused, h.once⟩
    · exact h
  | forget name =>
    simp only [step]; split
    · have gone : ∀ x o, (if x = name.1 then none else s.target x) = some o → s.target x = some o := by
        intro x o hx; split at hx
        · cases hx
        · exact hx
      have quiet : ∀ x, s.target x = none → (if x = name.1 then none else s.target x) = none := by
        intro x hx; split
        · rfl
        · exact hx
      exact ⟨fun x hx => quiet x (h.fresh x hx), h.names, fun x hx => ⟨(h.unused x hx).1, quiet x (h.unused x hx).2.1, (h.unused x hx).2.2⟩,
        h.once, fun n o hn ho => h.own n o hn (gone _ _ ho)⟩
    · exact h

/-- Reused only when nothing names it, a handle leads to its own object or to none, after every history. -/
theorem careful_reuse_never_goes_astray (ops : List Op) : astray (run true ops) = false := by
  have all : Sound (run true ops) := by
    suffices ∀ s, Sound s → Sound (ops.foldl (step true) s) from this _ ⟨by simp [start], by simp [start], by simp [start], by simp [start], by simp [start]⟩
    induction ops with
    | nil => exact fun _ h => h
    | cons op rest ih => exact fun _ h => ih _ (step_is_sound _ h op)
  simp only [astray, List.any_eq_false]
  intro n hn
  cases ht : (run true ops).target n.1 with
  | none => simp
  | some o => simp [all.own n o hn ht]

end FerroLean.Bindings.Avalonia.BareHandles
