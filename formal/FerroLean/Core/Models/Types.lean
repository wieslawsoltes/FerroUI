import FerroLean.Core.Models.GeometryAndTransforms

/-!
  # FerroLean.Core.Models.Types
-/

namespace FerroLean.Core.Models.Types
open FerroLean.Core.Models.GeometryAndTransforms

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

theorem le_refl (a : BindingPriority) : a ≤ a := Nat.le_refl _

theorem le_trans {a b c : BindingPriority} (h1 : a ≤ b) (h2 : b ≤ c) : a ≤ c :=
  Nat.le_trans h1 h2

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

end FrameType


/-- Exact mirror of `FramePriority::new` (`src/FerroUI.Base/property_store/frame_priority.rs`):
    `p = if prio > 0 { prio } else { prio + 1 }; (p * 3 + type_) as i8`. -/
def framePriorityEncode (p : BindingPriority) (t : FrameType) : Int :=
  let raw := p.toI32
  let adj := if raw > 0 then raw else raw + 1
  adj * 3 + Int.ofNat t.toNat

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

def isNonNeg : FVal → Bool
  | .fin v  => decide (0 ≤ v)
  | .posInf => true
  | .nan    => false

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

def isFinite : FVal → Bool
  | .fin _ => true
  | _      => false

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

def addF (a b : FVal) : FVal :=
  match a, b with
  | .nan, _ | _, .nan => .nan
  | .posInf, _ | _, .posInf => .posInf
  | .fin x, .fin y => .fin (x + y)

def subFin (a : FVal) (m : Int) : FVal :=
  match a with
  | .nan    => .nan
  | .posInf => .posInf
  | .fin x  => .fin (x - m)

def clampNonNeg : FVal → FVal
  | .nan    => .nan
  | .posInf => .posInf
  | .fin x  => .fin (if x < 0 then 0 else x)

end FVal

end FerroLean.Core.Models.Types
