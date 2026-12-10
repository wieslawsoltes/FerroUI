/-!
  # FerroLean.Core.Types

  Shared formal foundations for FerroUI core verification:
  - `BindingPriority` (`src/FerroUI.Base/data/binding_priority.rs`)
  - `FrameType` & `FramePriority` (`src/FerroUI.Base/property_store/frame_priority.rs`)
  - Exact extended-rational / IEEE-like scalar model `FVal` (NaN, +Inf, Finite)
    supporting exact proofs of `value_equals`, `MinMax`, `MeasureHold`, and `Grid` star math
  - Law metadata structure for automated kernel auditing & catalog generation
-/

namespace FerroLean

/-- Metadata entry tying a Lean theorem name directly to its Rust source anchor. -/
structure LawEntry where
  theoremName : String
  subsystem   : String
  sourceFile  : String
  sourceLines : String
  summary     : String
  deriving Repr, DecidableEq

/-- Exact mirror of `ferroui_base::data::BindingPriority` (`#[repr(i32)]`).
    Lower numeric rank means strictly higher precedence. -/
inductive BindingPriority where
  | animation    -- -1
  | localValue   -- 0
  | styleTrigger -- 1
  | template     -- 2
  | style        -- 3
  | inherited    -- 4
  | unset        -- i32::MAX (2147483647)
  deriving Repr, DecidableEq, Inhabited

namespace BindingPriority

/-- Exact Rust `#[repr(i32)]` discriminant from `src/FerroUI.Base/data/binding_priority.rs`. -/
def toI32 : BindingPriority → Int
  | .animation    => -1
  | .localValue   => 0
  | .styleTrigger => 1
  | .template     => 2
  | .style        => 3
  | .inherited    => 4
  | .unset        => 2147483647

/-- Compact total-order rank `0..6` strictly order-isomorphic to `toI32`. -/
def rank : BindingPriority → Nat
  | .animation    => 0
  | .localValue   => 1
  | .styleTrigger => 2
  | .template     => 3
  | .style        => 4
  | .inherited    => 5
  | .unset        => 6

instance : LE BindingPriority where
  le a b := a.rank ≤ b.rank

instance : LT BindingPriority where
  lt a b := a.rank < b.rank

instance (a b : BindingPriority) : Decidable (a ≤ b) :=
  inferInstanceAs (Decidable (a.rank ≤ b.rank))

instance (a b : BindingPriority) : Decidable (a < b) :=
  inferInstanceAs (Decidable (a.rank < b.rank))

def isFrameAllowed : BindingPriority → Bool
  | .animation | .styleTrigger | .template | .style => true
  | _ => false

theorem toI32_injective (a b : BindingPriority) (h : a.toI32 = b.toI32) : a = b := by
  cases a <;> cases b <;> simp [toI32] at h <;> rfl

theorem rank_injective (a b : BindingPriority) (h : a.rank = b.rank) : a = b := by
  cases a <;> cases b <;> simp [rank] at h <;> rfl

theorem order_iso_toI32 (a b : BindingPriority) : a ≤ b ↔ a.toI32 ≤ b.toI32 := by
  cases a <;> cases b <;> decide

theorem strict_order_iso_toI32 (a b : BindingPriority) : a < b ↔ a.toI32 < b.toI32 := by
  cases a <;> cases b <;> decide

theorem le_refl (a : BindingPriority) : a ≤ a := Nat.le_refl _

theorem le_trans {a b c : BindingPriority} (h1 : a ≤ b) (h2 : b ≤ c) : a ≤ c :=
  Nat.le_trans h1 h2

theorem le_antisymm {a b : BindingPriority} (h1 : a ≤ b) (h2 : b ≤ a) : a = b :=
  rank_injective a b (Nat.le_antisymm h1 h2)

theorem le_total (a b : BindingPriority) : a ≤ b ∨ b ≤ a :=
  Nat.le_total a.rank b.rank

theorem animation_is_min (a : BindingPriority) : BindingPriority.animation ≤ a := by
  cases a <;> decide

theorem unset_is_max (a : BindingPriority) : a ≤ BindingPriority.unset := by
  cases a <;> decide

end BindingPriority

/-- Exact mirror of `ferroui_base::property_store::FrameType` (`frame_priority.rs`). -/
inductive FrameType where
  | style                -- 0
  | templatedParentTheme -- 1
  | theme                -- 2
  deriving Repr, DecidableEq, Inhabited

namespace FrameType

def toNat : FrameType → Nat
  | .style                => 0
  | .templatedParentTheme => 1
  | .theme                => 2

def ofNat? : Nat → Option FrameType
  | 0 => some .style
  | 1 => some .templatedParentTheme
  | 2 => some .theme
  | _ => none

theorem ofNat_toNat (t : FrameType) : ofNat? t.toNat = some t := by
  cases t <;> rfl

end FrameType

/-- Exact mirror of `FramePriority::new` (`src/FerroUI.Base/property_store/frame_priority.rs`):
    `p = if prio > 0 { prio } else { prio + 1 }; (p * 3 + type_) as i8`. -/
def framePriorityEncode (p : BindingPriority) (t : FrameType) : Int :=
  let raw := p.toI32
  let adj := if raw > 0 then raw else raw + 1
  adj * 3 + Int.ofNat t.toNat

/-- Exact mirror of `FramePriority::to_binding_priority` (maps `0..2 -> Animation`,
    `3..5 -> StyleTrigger`, `6..8 -> Template`, `9..11 -> Style`). -/
def framePriorityDecodePriority (fp : Int) : BindingPriority :=
  if fp < 3 then .animation
  else if fp < 6 then .styleTrigger
  else if fp < 9 then .template
  else .style

def framePriorityDecodeType (fp : Int) : FrameType :=
  match (fp % 3) with
  | 0 => .style
  | 1 => .templatedParentTheme
  | _ => .theme

/-- On the valid frame domain `{Animation, StyleTrigger, Template, Style}`, `framePriorityEncode`
    maps strictly into `[0, 11]`. -/
theorem framePriority_valid_range (p : BindingPriority) (t : FrameType)
    (hp : p.isFrameAllowed = true) :
    0 ≤ framePriorityEncode p t ∧ framePriorityEncode p t ≤ 11 := by
  cases p <;> cases t <;> simp [BindingPriority.isFrameAllowed] at hp <;> decide

/-- Exact round-trip bijection on the valid frame domain (`priority` and `FrameType`). -/
theorem framePriority_roundtrip (p : BindingPriority) (t : FrameType)
    (hp : p.isFrameAllowed = true) :
    framePriorityDecodePriority (framePriorityEncode p t) = p ∧
    framePriorityDecodeType (framePriorityEncode p t) = t := by
  cases p <;> cases t <;> simp [BindingPriority.isFrameAllowed] at hp <;> decide

/-- `framePriorityEncode` is strictly monotone in `(priority, frameType)` lexicographically
    on the valid frame domain. -/
theorem framePriority_lex_order (p1 p2 : BindingPriority) (t1 t2 : FrameType)
    (h1 : p1.isFrameAllowed = true) (h2 : p2.isFrameAllowed = true) :
    framePriorityEncode p1 t1 < framePriorityEncode p2 t2 ↔
      (p1 < p2 ∨ (p1 = p2 ∧ t1.toNat < t2.toNat)) := by
  cases p1 <;> cases p2 <;> cases t1 <;> cases t2 <;>
    simp [BindingPriority.isFrameAllowed] at h1 h2 <;> decide

/-- Counterexample documenting why `Inherited` is outside the valid frame domain:
    `framePriorityDecodePriority (framePriorityEncode .inherited .style)` collapses to `.style`. -/
theorem framePriority_inherited_collapses_to_style :
    framePriorityEncode .inherited .style = 12 ∧
    framePriorityDecodePriority (framePriorityEncode .inherited .style) = .style := by
  decide

/-- Exact integer-scaled scalar with IEEE-754 special values (`NaN`, `+Inf`, `Finite n`),
    where `Finite n` models exact fixed-point or integer pixel units (e.g. `1/1024 px`).
    Enables kernel-verified proofs without floating-point approximation axioms. -/
inductive FVal where
  | nan
  | posInf
  | fin (v : Int)
  deriving Repr, DecidableEq, Inhabited

namespace FVal

def isNaN : FVal → Bool
  | .nan => true
  | _    => false

def isFinite : FVal → Bool
  | .fin _ => true
  | _      => false

def isNonNeg : FVal → Bool
  | .fin v  => decide (0 ≤ v)
  | .posInf => true
  | .nan    => false

/-- Exact mirror of `ferroui_base::ferro_property::value_equals` (`NaN == NaN`). -/
def valueEquals (a b : FVal) : Bool :=
  match a, b with
  | .nan, .nan       => true
  | .posInf, .posInf => true
  | .fin x, .fin y   => decide (x = y)
  | _, _             => false

theorem valueEquals_refl (a : FVal) : valueEquals a a = true := by
  cases a <;> simp [valueEquals]

theorem valueEquals_symm (a b : FVal) : valueEquals a b = valueEquals b a := by
  cases a <;> cases b <;> simp [valueEquals]
  rename_i x y
  by_cases h : x = y
  · subst h; simp
  · have hne : y ≠ x := Ne.symm h
    simp [h, hne]

theorem valueEquals_trans (a b c : FVal)
    (h1 : valueEquals a b = true) (h2 : valueEquals b c = true) :
    valueEquals a c = true := by
  cases a <;> cases b <;> cases c <;> simp [valueEquals] at h1 h2 ⊢
  exact Eq.trans h1 h2

theorem valueEquals_iff_eq (a b : FVal) : valueEquals a b = true ↔ a = b := by
  cases a <;> cases b <;> simp [valueEquals]

/-- Non-NaN ordering (`a ≤ b`): `fin x ≤ fin y ↔ x ≤ y`, `fin _ ≤ posInf`, `posInf ≤ posInf`. -/
def le (a b : FVal) : Bool :=
  match a, b with
  | .fin x, .fin y => decide (x ≤ y)
  | .fin _, .posInf => true
  | .posInf, .posInf => true
  | _, _ => false

def lt (a b : FVal) : Bool :=
  match a, b with
  | .fin x, .fin y => decide (x < y)
  | .fin _, .posInf => true
  | _, _ => false

def gt (a b : FVal) : Bool := lt b a

/-- IEEE-like `min` matching `math_utilities::min` (propagates `NaN`). -/
def minF (a b : FVal) : FVal :=
  match a, b with
  | .nan, _ | _, .nan => .nan
  | .posInf, x | x, .posInf => x
  | .fin x, .fin y => .fin (if x ≤ y then x else y)

def maxF (a b : FVal) : FVal :=
  match a, b with
  | .nan, _ | _, .nan => .nan
  | .posInf, _ | _, .posInf => .posInf
  | .fin x, .fin y => .fin (if x ≥ y then x else y)

/-- Addition on non-NaN extended values. -/
def addF (a b : FVal) : FVal :=
  match a, b with
  | .nan, _ | _, .nan => .nan
  | .posInf, _ | _, .posInf => .posInf
  | .fin x, .fin y => .fin (x + y)

/-- Subtraction of a finite margin from a possibly-infinite available dimension. -/
def subFin (a : FVal) (m : Int) : FVal :=
  match a with
  | .nan    => .nan
  | .posInf => .posInf
  | .fin x  => .fin (x - m)

/-- Clamp `< 0` to `0` (used by `Size::deflate`). -/
def clampNonNeg : FVal → FVal
  | .nan    => .nan
  | .posInf => .posInf
  | .fin x  => .fin (if x < 0 then 0 else x)

end FVal

end FerroLean
