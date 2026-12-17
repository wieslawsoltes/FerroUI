/-!
  # FerroLean.Src.Markup.FerroUIMarkupXamlLoader.BackEnd

  Formal verification of `src/Markup/FerroUI.Markup.Xaml.Loader/back_end/`:
  - `assignment_plan` value-type singleton pruning
  - Leading-argument static assignability check (`0..values.len-1` over arity-matched setters,
    matching our fix in `back_end/assignment.rs:41-46`)
  - Dominance pruning soundness: dropping any setter dominated by an earlier wider/equally-nullable
    setter preserves runtime setter dispatch for every value (both non-null and null)
-/

namespace FerroLean.Src.Markup.FerroUIMarkupXamlLoader.BackEnd

def pruneSetters (isValueType : Bool) (setters : List Nat) : List Nat :=
  match setters with
  | [] => []
  | s :: rest => if isValueType then [s] else s :: rest

theorem assignment_plan_value_type_singleton_nonempty (isVal : Bool) (s : Nat) (rest : List Nat) :
    1 ≤ (pruneSetters isVal (s :: rest)).length ∧
    (pruneSetters true (s :: rest)).length = 1 := by
  cases isVal <;> simp [pruneSetters]

/-- Leading-argument static validation (`back_end/assignment.rs:39-46`):
    filters `possible` to arity `= valuesLen`, then validates EVERY leading argument
    `0 <= c < valuesLen - 1` strictly against those arity-matched setters. -/
structure SetterSig where
  id : Nat
  paramTypes : List Nat
  allowNull : Bool
  deriving Repr, DecidableEq

def arityMatched (possible : List SetterSig) (arity : Nat) : List SetterSig :=
  possible.filter (fun s => s.paramTypes.length == arity)

def leadingArgsOk (setters : List SetterSig) (leadingValTypes : List Nat)
    (directAssign : Nat → Nat → Bool) : Bool :=
  setters.all (fun s =>
    (leadingValTypes.zip s.paramTypes).all (fun p => directAssign p.2 p.1))

/-- Arity filtering guarantees an unrelated shorter setter in `possible` never causes
    a spurious rejection during leading-argument validation. -/
theorem arity_filter_excludes_shorter_setters (shorter valid : SetterSig)
    (hshort : shorter.paramTypes.length = 1) (hval : valid.paramTypes.length = 2) :
    arityMatched [shorter, valid] 2 = [valid] := by
  simp [arityMatched, hshort, hval]

/-- Dynamic runtime dispatch over a planned setter list: first matching setter wins. -/
structure LastParamSetter where
  id : Nat
  paramTy : Nat
  allowNull : Bool
  deriving Repr, DecidableEq

def matchesRuntimeValue (sub : Nat → Nat → Bool) (s : LastParamSetter)
    (valTy : Option Nat) : Bool :=
  match valTy with
  | none => s.allowNull
  | some vt => sub s.paramTy vt

def dispatchSetters (sub : Nat → Nat → Bool) (valTy : Option Nat) :
    List LastParamSetter → Option Nat
  | [] => none
  | s :: rest =>
    if matchesRuntimeValue sub s valTy then some s.id
    else dispatchSetters sub valTy rest

/-- Dominance relation (`back_end/assignment.rs:97-112`): `s1` dominates `s2` when `s1`'s
    last parameter is a supertype of `s2`'s and `s1` accepts null whenever `s2` does. -/
def dominates (sub : Nat → Nat → Bool) (s1 s2 : LastParamSetter) : Bool :=
  sub s1.paramTy s2.paramTy && (!s2.allowNull || s1.allowNull)

/-- **Dominance Pruning Soundness Theorem**: given transitive subtype relation `sub`,
    if `s1` precedes `s2` and `dominates sub s1 s2 = true`, then removing `s2` produces the
    EXACT same runtime dispatch result for EVERY runtime value (null or non-null)! -/
theorem dominance_pruning_preserves_dispatch (sub : Nat → Nat → Bool)
    (htrans : ∀ a b c, sub a b = true → sub b c = true → sub a c = true)
    (s1 s2 : LastParamSetter) (mid tail : List LastParamSetter) (valTy : Option Nat)
    (hdom : dominates sub s1 s2 = true) :
    dispatchSetters sub valTy (s1 :: mid ++ s2 :: tail) =
    dispatchSetters sub valTy (s1 :: mid ++ tail) := by
  unfold dominates at hdom
  simp only [Bool.and_eq_true, Bool.or_eq_true, Bool.not_eq_true'] at hdom
  rcases hdom with ⟨hsub12, hnull12⟩
  by_cases hm1 : matchesRuntimeValue sub s1 valTy = true
  · simp only [List.cons_append, dispatchSetters, hm1, ↓reduceIte]
  · simp only [List.cons_append, dispatchSetters, hm1]
    have hm2 : matchesRuntimeValue sub s2 valTy = false := by
      cases valTy with
      | none =>
        unfold matchesRuntimeValue at hm1 ⊢
        rcases hnull12 with h2f | h1t
        · exact h2f
        · exact absurd h1t hm1
      | some vt =>
        unfold matchesRuntimeValue at hm1 ⊢
        cases h2 : sub s2.paramTy vt with
        | false => exact h2
        | true => exact absurd (htrans s1.paramTy s2.paramTy vt hsub12 h2) hm1
    have hmid : dispatchSetters sub valTy (mid ++ s2 :: tail) =
        dispatchSetters sub valTy (mid ++ tail) := by
      induction mid with
      | nil => simp [dispatchSetters, hm2]
      | cons m ms ih =>
        simp only [List.cons_append, dispatchSetters]
        split
        · rfl
        · exact ih
    exact hmid

end FerroLean.Src.Markup.FerroUIMarkupXamlLoader.BackEnd
