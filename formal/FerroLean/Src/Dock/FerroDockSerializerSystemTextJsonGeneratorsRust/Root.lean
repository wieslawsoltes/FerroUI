/-!
  # FerroLean.Src.Dock.FerroDockSerializerSystemTextJsonGeneratorsRust.Root
-/

namespace FerroLean.Src.Dock.FerroDockSerializerSystemTextJsonGeneratorsRust.Root

-- 26. src/Dock/FerroDock.Serializer.SystemTextJson.Generators.Rust (`generic_metadata.rs:L12-82`)
def angleBracketAllowed (segIdx lastIdx : Nat) : Bool := segIdx == lastIdx

theorem dock_serializer_gen_rust_only_last_segment (i last : Nat) :
    angleBracketAllowed i last = true ↔ i = last := by
  unfold angleBracketAllowed; simp

-- 27. src/Dock/FerroDock.Serializer.SystemTextJson.ReactiveUI (`model_registration.rs:L131-166`)
def rxuiStandardCount : Nat := 14

end FerroLean.Src.Dock.FerroDockSerializerSystemTextJsonGeneratorsRust.Root
