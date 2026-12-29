/-!
  # FerroLean.Src.FerroUIBase.StyleReads

  Lists of rules by what making them read (`styling/engine/compile.rs`, `node`; `styling/engine/mod.rs`, `part`).

  Compiling a selector for an element reads its kind, its name only where the kind matched, and its templated parent only
  where the name did too. A list is found by the facts that making it read and by which those are, and is then the list of
  the element that asks.
-/

namespace FerroLean.Src.FerroUIBase.StyleReads

/-- `Facts`: the kind of an element, the number of its name, and the kind and name of its templated parent. -/
structure Facts where
  kind : Nat
  name : Nat
  parentKind : Nat
  parentName : Nat
deriving DecidableEq

/-- What a selector asks: a kind, a name, and a kind and name of the templated parent. -/
structure Compound where
  kind : Nat
  name : Option Nat
  parent : Option (Nat × Option Nat)

/-- What compiling gives for an element, and what it read besides the kind. -/
structure Compiled where
  holds : Bool
  readName : Bool
  readParent : Bool
deriving DecidableEq

/-- `compile::evaluate`: the name is read where the kind matched, the templated parent where the name did too. -/
def compileFor (c : Compound) (f : Facts) : Compiled :=
  if c.kind ≠ f.kind then ⟨false, false, false⟩
  else
    match c.name with
    | some n =>
      if n ≠ f.name then ⟨false, true, false⟩
      else
        match c.parent with
        | none => ⟨true, true, false⟩
        | some (k, pn) => ⟨k == f.parentKind && pn.all (· == f.parentName), true, true⟩
    | none =>
        match c.parent with
        | none => ⟨true, false, false⟩
        | some (k, pn) => ⟨k == f.parentKind && pn.all (· == f.parentName), false, true⟩

/-- Two elements of a kind that agree in what compiling read of the first compile alike. -/
theorem what_is_not_read_is_the_same (c : Compound) (f g : Facts) (hk : f.kind = g.kind)
    (hn : (compileFor c f).readName = true → f.name = g.name)
    (hp : (compileFor c f).readParent = true → f.parentKind = g.parentKind ∧ f.parentName = g.parentName) :
    compileFor c f = compileFor c g := by
  rcases c with ⟨ck, cn, cp⟩
  rcases f with ⟨fk, fn, fpk, fpn⟩
  rcases g with ⟨gk, gn, gpk, gpn⟩
  simp only at hk
  subst hk
  cases cn with
  | none =>
    cases cp with
    | none => simp [compileFor]
    | some p =>
      rcases p with ⟨k, pn⟩
      by_cases h : ck = fk
      · have := hp (by simp [compileFor, h])
        simp_all [compileFor]
      · simp [compileFor, h]
  | some n =>
    by_cases h : ck = fk
    · subst h
      have hr : (compileFor ⟨ck, some n, cp⟩ ⟨ck, fn, fpk, fpn⟩).readName = true := by
        cases cp with
        | none => by_cases hn' : n = fn <;> simp [compileFor, hn']
        | some p => rcases p with ⟨k, pn⟩; by_cases hn' : n = fn <;> simp [compileFor, hn']
      have hname := hn hr
      simp only at hname
      subst hname
      cases cp with
      | none => simp [compileFor]
      | some p =>
        rcases p with ⟨k, pn⟩
        by_cases hn' : n = fn
        · have := hp (by simp [compileFor, hn'])
          simp_all [compileFor]
        · simp [compileFor, hn']
    · simp [compileFor, h]

/-- `Facts::keeping`: the facts without those that were not read. -/
def keeping (f : Facts) (name parent : Bool) : Facts :=
  ⟨f.kind, if name then f.name else 0, if parent then f.parentKind else 0, if parent then f.parentName else 0⟩

/-- A list made for `f`, found for `g` by the facts it read, is the list of `g`. -/
theorem a_list_found_by_what_it_read_is_the_list (c : Compound) (f g : Facts)
    (h : keeping f (compileFor c f).readName (compileFor c f).readParent
      = keeping g (compileFor c f).readName (compileFor c f).readParent) :
    compileFor c f = compileFor c g := by
  simp only [keeping, Facts.mk.injEq] at h
  obtain ⟨hk, hn, hpk, hpn⟩ := h
  refine what_is_not_read_is_the_same c f g hk (fun r => ?_) (fun r => ⟨?_, ?_⟩)
  · simpa [r] using hn
  · simpa [r] using hpk
  · simpa [r] using hpn

/-- Which facts were read belongs to the key: without it, the list of an element without a name, which read that there is
none, is found for an element with the name a selector asks for. -/
theorem the_facts_alone_are_not_a_key :
    ∃ (c : Compound) (f g : Facts),
      keeping f (compileFor c f).readName (compileFor c f).readParent = keeping g false false
        ∧ compileFor c f ≠ compileFor c g :=
  ⟨⟨1, some 7, none⟩, ⟨1, 0, 0, 0⟩, ⟨1, 7, 0, 0⟩, by decide, by decide⟩

end FerroLean.Src.FerroUIBase.StyleReads
