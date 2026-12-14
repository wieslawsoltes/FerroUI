/-!
  # FerroLean.Src.Behaviors.FerroUIXamlInteractions.MarkupTypes
-/

namespace FerroLean.Src.Behaviors.FerroUIXamlInteractions.MarkupTypes

def interactionHandles : List String :=
  ["ActionTask", "AsyncDataTransferRef", "ClipboardRef", "StorageFileRef",
   "StorageFolderRef", "StorageItemRef", "StorageProviderRef"]

def wrapProv (p : Nat) : Nat := p
def convOptProv (p : Nat) : Option (Option Nat) := some (some (wrapProv p))

theorem interactions_storage_provider_cast_coherence (p : Nat) :
    interactionHandles.length = 7 ∧ interactionHandles.Nodup ∧
    convOptProv p = some (some (wrapProv p)) := by
  exact ⟨by decide, by decide, rfl⟩

end FerroLean.Src.Behaviors.FerroUIXamlInteractions.MarkupTypes
