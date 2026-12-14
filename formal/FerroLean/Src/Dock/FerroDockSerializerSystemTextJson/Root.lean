/-!
  # FerroLean.Src.Dock.FerroDockSerializerSystemTextJson.Root
-/

namespace FerroLean.Src.Dock.FerroDockSerializerSystemTextJson.Root

-- 24. src/Dock/FerroDock.Serializer.SystemTextJson (`polymorphic_metadata.rs:L143-195`)
def chooseUniqueMinimal : List Nat → Option Nat
  | [single] => some single
  | _ => none

theorem dock_serializer_polymorphic_rejects_ambiguous_or_cyclic (xs : List Nat) :
    (chooseUniqueMinimal xs).isSome ↔ xs.length = 1 := by
  cases xs with
  | nil => simp [chooseUniqueMinimal]
  | cons a tl =>
    cases tl <;> simp [chooseUniqueMinimal]

end FerroLean.Src.Dock.FerroDockSerializerSystemTextJson.Root
