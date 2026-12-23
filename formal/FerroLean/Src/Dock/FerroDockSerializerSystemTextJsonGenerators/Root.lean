/-!
  # FerroLean.Src.Dock.FerroDockSerializerSystemTextJsonGenerators.Root
-/

namespace FerroLean.Src.Dock.FerroDockSerializerSystemTextJsonGenerators.Root

-- 25. src/Dock/FerroDock.Serializer.SystemTextJson.Generators (`generation_model_builder.rs:L33-113`)
def genModelValidReg (isNamed isAbstract isInterface isDelegate isOpen isAcc : Bool) : Bool :=
  isNamed && !isAbstract && !isInterface && !isDelegate && !isOpen && isAcc

theorem dock_serializer_gen_rejects_open_or_abstract (n a i d o acc : Bool) :
    (o = true → genModelValidReg n a i d o acc = false) ∧
    (a = true → genModelValidReg n a i d o acc = false) := by
  constructor <;> (intro h; subst h; simp [genModelValidReg])

end FerroLean.Src.Dock.FerroDockSerializerSystemTextJsonGenerators.Root
