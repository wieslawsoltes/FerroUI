/-!
  # FerroLean.Components.FerroBoard.FerroBoardCore.Keys
-/

namespace FerroLean.Components.FerroBoard.FerroBoardCore.Keys

def isCharKey (c : Int) : Prop := 1 ≤ c ∧ c ≤ 0x10FFFF
def isIntKey (c : Int) : Prop := -9999 ≤ c ∧ c ≤ -1
def isCurrency (c : Int) : Prop := -806 ≤ c ∧ c ≤ -801
def isSpaceKey (c : Int) : Prop := c = 32 ∨ c = 12288

theorem key_code_character_internal_disjoint_and_subranges (c : Int) :
    ¬ (isCharKey c ∧ isIntKey c) ∧
    ¬ isCharKey 0 ∧ ¬ isIntKey 0 ∧
    (isCurrency c → isIntKey c) ∧
    (isSpaceKey c → isCharKey c) := by
  unfold isCharKey isIntKey isCurrency isSpaceKey
  omega

end FerroLean.Components.FerroBoard.FerroBoardCore.Keys
