/-!
  # FerroLean.External.XamlX.XamlX.TypeSystem

  Formal verification of `external/XamlX/src/XamlX/type_system/` and `namespace_info_helper.rs`:
  - `XamlLocalsPool` borrow/dispose conservation & idempotence
  - Canonical XamlX type lattice assignability preorder (`is_assignable_from`,
    `is_directly_assignable_from`, `accepts_null`, `Nullable<T>`)
  - `[Flags]` enum bitwise-OR width preservation vs C# small-int `Int32` widening
  - `NamespaceInfoHelper::try_resolve` (`clr-namespace:`, `using:`, mapped URI)
-/

namespace FerroLean.External.XamlX.XamlX.TypeSystem

def disposeOnce (held : Option Nat) (poolLen : Nat) : Option Nat × Nat :=
  match held with
  | some _ => (none, poolLen + 1)
  | none => (none, poolLen)

theorem pooled_local_dispose_idempotent_and_conserves_count (held : Option Nat) (poolLen : Nat) :
    let (h1, p1) := disposeOnce held poolLen
    disposeOnce h1 p1 = (h1, p1) ∧
    (poolLen > 0 → (disposeOnce (some 1) (poolLen - 1)).2 = poolLen) := by
  cases held <;> simp [disposeOnce] <;> omega

/-- Full state model of `XamlLocalsPool` (`type_system/xaml_locals_pool.rs:10-66`). -/
structure LocalsPool where
  free : List (Nat × Nat)      -- (typeId, localId)
  borrowed : List (Nat × Nat)  -- active (typeId, localId)
  nextId : Nat
  deriving Repr, DecidableEq

def removeFirstType (tid : Nat) : List (Nat × Nat) → Option (Nat × List (Nat × Nat))
  | [] => none
  | (t, lid) :: rest =>
    if t == tid then some (lid, rest)
    else
      match removeFirstType tid rest with
      | none => none
      | some (found, rest') => some (found, (t, lid) :: rest')

private theorem remove_first_type_len (tid : Nat) (xs : List (Nat × Nat))
    (lid : Nat) (xs' : List (Nat × Nat))
    (h : removeFirstType tid xs = some (lid, xs')) :
    xs'.length + 1 = xs.length := by
  induction xs generalizing xs' with
  | nil => simp [removeFirstType] at h
  | cons p rest ih =>
    rcases p with ⟨t, id⟩
    unfold removeFirstType at h
    split at h
    · cases h; simp
    · cases hrec : removeFirstType tid rest with
      | none => rw [hrec] at h; cases h
      | some res =>
        rw [hrec] at h
        rcases res with ⟨f, r'⟩
        cases h
        have hl := ih r' hrec
        simp; omega

def LocalsPool.borrow (p : LocalsPool) (tid : Nat) : Nat × LocalsPool :=
  match removeFirstType tid p.free with
  | some (lid, free') =>
    (lid, { p with free := free', borrowed := (tid, lid) :: p.borrowed })
  | none =>
    (p.nextId, { p with borrowed := (tid, p.nextId) :: p.borrowed, nextId := p.nextId + 1 })

def removeFirstLocal (lid : Nat) : List (Nat × Nat) → Option (Nat × List (Nat × Nat))
  | [] => none
  | (t, id) :: rest =>
    if id == lid then some (t, rest)
    else
      match removeFirstLocal lid rest with
      | none => none
      | some (found, rest') => some (found, (t, id) :: rest')

private theorem remove_first_local_len (lid : Nat) (xs : List (Nat × Nat))
    (t : Nat) (xs' : List (Nat × Nat))
    (h : removeFirstLocal lid xs = some (t, xs')) :
    xs'.length + 1 = xs.length := by
  induction xs generalizing xs' with
  | nil => simp [removeFirstLocal] at h
  | cons p rest ih =>
    rcases p with ⟨ty, id⟩
    unfold removeFirstLocal at h
    split at h
    · cases h; simp
    · cases hrec : removeFirstLocal lid rest with
      | none => rw [hrec] at h; cases h
      | some res =>
        rw [hrec] at h
        rcases res with ⟨f, r'⟩
        cases h
        have hl := ih r' hrec
        simp; omega

def LocalsPool.release (p : LocalsPool) (lid : Nat) : LocalsPool :=
  match removeFirstLocal lid p.borrowed with
  | some (tid, borrowed') => { p with free := (tid, lid) :: p.free, borrowed := borrowed' }
  | none => p

theorem locals_pool_borrow_conserves_total (p : LocalsPool) (tid : Nat)
    (hinv : p.free.length + p.borrowed.length = p.nextId) :
    let (_, p') := p.borrow tid
    p'.free.length + p'.borrowed.length = p'.nextId := by
  unfold LocalsPool.borrow
  cases hr : removeFirstType tid p.free with
  | none => simp; omega
  | some res =>
    rcases res with ⟨lid, free'⟩
    have hl := remove_first_type_len tid p.free lid free' hr
    simp; omega

theorem locals_pool_release_conserves_total (p : LocalsPool) (lid : Nat)
    (hinv : p.free.length + p.borrowed.length = p.nextId) :
    let p' := p.release lid
    p'.free.length + p'.borrowed.length = p'.nextId := by
  unfold LocalsPool.release
  cases hr : removeFirstLocal lid p.borrowed with
  | none => exact hinv
  | some res =>
    rcases res with ⟨tid, borrowed'⟩
    have hl := remove_first_local_len lid p.borrowed tid borrowed' hr
    simp; omega

/-- Canonical XamlX type lattice covering value types, `Nullable<T>`, reference classes,
    interfaces, `System.Object`, `{x:Null}`, and `{Unknown}`. -/
inductive XamlTy where
  | object
  | valueType
  | int32
  | nullableInt32
  | string
  | baseClass
  | derivedClass
  | iBase
  | iDerived
  | nullTy
  | unknownTy
  deriving Repr, DecidableEq

def XamlTy.isValueType : XamlTy → Bool
  | .valueType | .int32 | .nullableInt32 => true
  | _ => false

def XamlTy.isNullable : XamlTy → Bool
  | .nullableInt32 => true
  | _ => false

def XamlTy.acceptsNull (t : XamlTy) : Bool :=
  !t.isValueType || t.isNullable

def XamlTy.isAssignableFrom (dst src : XamlTy) : Bool :=
  if dst == .unknownTy || src == .unknownTy then dst == src
  else if src == .nullTy then dst.acceptsNull
  else if dst == src then true
  else match dst, src with
  | .object, .nullTy => true
  | .object, _ => true
  | .valueType, .int32 => true
  | .valueType, .nullableInt32 => true
  | .nullableInt32, .int32 => true
  | .baseClass, .derivedClass => true
  | .iBase, .iDerived => true
  | .iBase, .baseClass => true
  | .iBase, .derivedClass => true
  | .iDerived, .derivedClass => true
  | _, _ => false

def XamlTy.isDirectlyAssignableFrom (dst src : XamlTy) : Bool :=
  if dst.isValueType || src.isValueType then dst == src
  else dst.isAssignableFrom src

theorem xaml_ty_directly_assignable_refl (t : XamlTy) :
    t.isDirectlyAssignableFrom t = true := by
  cases t <;> decide

theorem xaml_ty_directly_assignable_trans (a b c : XamlTy)
    (hab : a.isDirectlyAssignableFrom b = true)
    (hbc : b.isDirectlyAssignableFrom c = true) :
    a.isDirectlyAssignableFrom c = true := by
  cases a <;> cases b <;> cases c <;> simp_all [XamlTy.isDirectlyAssignableFrom, XamlTy.isAssignableFrom, XamlTy.isValueType, XamlTy.acceptsNull, XamlTy.isNullable]

theorem xaml_ty_directly_implies_assignable (dst src : XamlTy)
    (h : dst.isDirectlyAssignableFrom src = true) :
    dst.isAssignableFrom src = true := by
  cases dst <;> cases src <;> simp_all [XamlTy.isDirectlyAssignableFrom, XamlTy.isAssignableFrom, XamlTy.isValueType, XamlTy.acceptsNull, XamlTy.isNullable]

theorem xaml_ty_assignable_from_null_iff_accepts_null (dst : XamlTy) (hne : dst ≠ .unknownTy) :
    dst.isAssignableFrom .nullTy = dst.acceptsNull := by
  cases dst <;> simp_all [XamlTy.isAssignableFrom, XamlTy.acceptsNull, XamlTy.isValueType, XamlTy.isNullable]

theorem xaml_ty_value_assignable_to_nullable_not_directly :
    XamlTy.nullableInt32.isAssignableFrom .int32 = true ∧
    XamlTy.nullableInt32.isDirectlyAssignableFrom .int32 = false := by
  decide

/-- `[Flags]` enum underlying width (`type_system_helpers.rs:326-355`). -/
inductive EnumWidth where
  | byte | sbyte | int16 | uint16 | int32 | uint32 | int64 | uint64
  deriving Repr, DecidableEq

/-- Width-preserving bitwise OR: closed over all `EnumWidth` values for arbitrary `n`-flag folds. -/
def flagsOrPreserving (w1 w2 : EnumWidth) (v1 v2 : Nat) : Option (EnumWidth × Nat) :=
  if w1 == w2 then some (w1, v1 ||| v2) else none

/-- Upstream C# promotion behavior: promotes sub-32-bit widths to `int32`. -/
def flagsOrUpstream (w1 w2 : EnumWidth) (v1 v2 : Nat) : Option (EnumWidth × Nat) :=
  match w1, w2 with
  | .byte, .byte | .sbyte, .sbyte | .int16, .int16 | .uint16, .uint16 =>
    some (.int32, v1 ||| v2)
  | .int32, .int32 => some (.int32, v1 ||| v2)
  | .uint32, .uint32 => some (.uint32, v1 ||| v2)
  | .int64, .int64 => some (.int64, v1 ||| v2)
  | .uint64, .uint64 => some (.uint64, v1 ||| v2)
  | _, _ => none

theorem flags_or_preserving_total_for_uniform_width (w : EnumWidth) (vals : List Nat) (acc : Nat) :
    (vals.foldlM (fun st v => flagsOrPreserving st.1 w st.2 v) (w, acc)).isSome = true := by
  induction vals generalizing acc with
  | nil => rfl
  | cons v vs ih =>
    simp only [List.foldlM_cons, flagsOrPreserving, beq_self_eq_true, ↓reduceIte, bind, Option.bind]
    exact ih (acc ||| v)

/-- Constructive 3-flag witness: upstream C# promotion fails on the 3rd `Byte` flag. -/
theorem flags_or_upstream_three_byte_flags_fails (a b c : Nat) :
    (do
      let ab ← flagsOrUpstream .byte .byte a b
      flagsOrUpstream ab.1 .byte ab.2 c) = none := by
  simp [flagsOrUpstream]

/-- `NamespaceInfoHelper::try_resolve` (`transform/namespace_info_helper.rs:28-72`). -/
inductive XmlnsKind where
  | clrNamespace (ns : List Char) (asm : Option (List Char))
  | usingNs (ns : List Char)
  | mapped (uri : List Char)
  deriving Repr, DecidableEq

def stripPrefixChars : List Char → List Char → Option (List Char)
  | [], ys => some ys
  | _ :: _, [] => none
  | x :: xs, y :: ys => if x == y then stripPrefixChars xs ys else none

def splitOnSemiAsm (cs : List Char) : List Char × Option (List Char) :=
  let rec go (acc : List Char) : List Char → List Char × Option (List Char)
    | [] => (acc.reverse, none)
    | c :: rest =>
      match stripPrefixChars ";assembly=".toList (c :: rest) with
      | some asm => (acc.reverse, some asm)
      | none => go (c :: acc) rest
  go [] cs

def classifyXmlnsChars (uri : List Char) : XmlnsKind :=
  match stripPrefixChars "clr-namespace:".toList uri with
  | some rest =>
    let (ns, asm) := splitOnSemiAsm rest
    .clrNamespace ns asm
  | none =>
    match stripPrefixChars "using:".toList uri with
    | some rest => .usingNs rest
    | none => .mapped uri

theorem classify_xmlns_disjoint_prefixes :
    classifyXmlnsChars "clr-namespace:App.Views;assembly=App".toList =
      .clrNamespace "App.Views".toList (some "App".toList) ∧
    classifyXmlnsChars "using:FerroUI.Controls".toList =
      .usingNs "FerroUI.Controls".toList ∧
    classifyXmlnsChars "https://github.com/ferroui".toList =
      .mapped "https://github.com/ferroui".toList := by
  decide

end FerroLean.External.XamlX.XamlX.TypeSystem
