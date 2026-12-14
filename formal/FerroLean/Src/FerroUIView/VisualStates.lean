/-!
  # FerroLean.Src.FerroUIView.VisualStates
-/

namespace FerroLean.Src.FerroUIView.VisualStates

def NATIVE_TICK_NS : Nat := 100

theorem visual_states_native_tick_floor_100ns_and_rule_count (dur states routes : Nat) :
    0 < max dur NATIVE_TICK_NS ∧ NATIVE_TICK_NS ≤ max dur NATIVE_TICK_NS ∧
    (List.range (states + routes)).length = states + routes := by
  unfold NATIVE_TICK_NS
  exact ⟨by omega, by omega, List.length_range _⟩

end FerroLean.Src.FerroUIView.VisualStates
