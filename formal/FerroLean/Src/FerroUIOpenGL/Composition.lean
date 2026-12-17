/-!
  # FerroLean.Src.FerroUIOpenGL.Composition
-/

namespace FerroLean.Src.FerroUIOpenGL.Composition

def beginDraw (k : Nat) : Option Nat := if k = 0 then some 0 else none
def discardDraw (_k : Nat) : Nat := 0
def presentDraw (_k : Nat) : Nat := 1
def compositorUpdate (k : Nat) : Option Nat := if k = 1 then some 0 else none

theorem external_image_keyed_mutex_two_key_cycle_closed :
    (beginDraw 0).map discardDraw = some 0 ∧
    ((beginDraw 0).map presentDraw >>= compositorUpdate) = some 0 := by
  decide

end FerroLean.Src.FerroUIOpenGL.Composition
