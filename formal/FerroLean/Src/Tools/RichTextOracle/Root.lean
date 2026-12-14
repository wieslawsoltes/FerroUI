/-!
  # FerroLean.Src.Tools.RichTextOracle.Root
-/

namespace FerroLean.Src.Tools.RichTextOracle.Root

-- 30. src/tools/RichTextOracle (`probes.rs:L118-235`)
theorem richtext_oracle_tom_vtable_slots_ordered :
    let iUnknown := 3
    let iDispatch := iUnknown + 4
    let textSelection := 68
    let getGravity := textSelection + 9
    let setGravity := getGravity + 1
    let getUrl := setGravity + 6
    let setUrl := getUrl + 1
    iUnknown < iDispatch ∧ iDispatch < textSelection ∧
    textSelection < getGravity ∧ getGravity < setGravity ∧
    setGravity < getUrl ∧ getUrl < setUrl ∧ setUrl = 85 := by
  decide

end FerroLean.Src.Tools.RichTextOracle.Root
