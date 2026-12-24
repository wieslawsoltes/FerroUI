/-!
  # FerroLean.Src.FerroUIX11.NativeDialogs
-/

namespace FerroLean.Src.FerroUIX11.NativeDialogs

def gtkResponses : List Int := [-1, -2, -3, -4, -5, -6, -7, -8, -9, -10, -11]

theorem gtk_response_type_negative_interval_disjoint_from_user_ids :
    gtkResponses.length = 11 ∧
    gtkResponses.Nodup ∧
    (gtkResponses.all fun r => decide (-11 ≤ r) && decide (r < 0)) = true := by
  decide

end FerroLean.Src.FerroUIX11.NativeDialogs
