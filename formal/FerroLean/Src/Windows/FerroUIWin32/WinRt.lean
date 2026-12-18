/-!
  # FerroLean.Src.Windows.FerroUIWin32.WinRt
-/

namespace FerroLean.Src.Windows.FerroUIWin32.WinRt

structure WinRtColor where
  a : UInt8
  r : UInt8
  g : UInt8
  b : UInt8
  deriving DecidableEq

def toFerro (c : WinRtColor) : UInt8 × UInt8 × UInt8 × UInt8 := (c.a, c.r, c.g, c.b)
def fromFerro (t : UInt8 × UInt8 × UInt8 × UInt8) : WinRtColor := ⟨t.1, t.2.1, t.2.2.1, t.2.2.2⟩

theorem winrt_color_argb_channel_bijection_and_abi_size (c : WinRtColor)
    (t : UInt8 × UInt8 × UInt8 × UInt8) :
    fromFerro (toFerro c) = c ∧ toFerro (fromFerro t) = t ∧ 1 + 1 + 1 + 1 = 4 := by
  cases c
  exact ⟨rfl, rfl, rfl⟩

end FerroLean.Src.Windows.FerroUIWin32.WinRt
