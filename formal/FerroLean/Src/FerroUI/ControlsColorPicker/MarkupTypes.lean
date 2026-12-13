/-!
  # FerroLean.Src.FerroUI.ControlsColorPicker.MarkupTypes
-/

namespace FerroLean.ControlsColorPicker.MarkupTypes

def mainConvs : List String :=
  ["ColorToDisplayNameConverter", "ColorToHexConverter", "ContrastBrushConverter",
   "DoNothingForNullConverter", "ToBrushConverter"]
def primConvs : List String :=
  ["AccentColorConverter", "ColorModelToStringConverter"]

theorem color_picker_markup_seven_converters_partitioned :
    mainConvs.length = 5 ∧ primConvs.length = 2 ∧
    (mainConvs ++ primConvs).length = 7 ∧ (mainConvs ++ primConvs).Nodup := by
  decide

end FerroLean.ControlsColorPicker.MarkupTypes
