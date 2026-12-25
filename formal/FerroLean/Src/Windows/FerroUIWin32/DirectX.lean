/-!
  # FerroLean.Src.Windows.FerroUIWin32.DirectX
-/

namespace FerroLean.Src.Windows.FerroUIWin32.DirectX

def d3dLevels : List Nat := [0x1000, 0x9100, 0x9200, 0x9300, 0xA000, 0xA100, 0xB000, 0xB100, 0xC000, 0xC100, 0xC200]
def d3dBindFlags : List Nat := [1, 2, 4, 8, 16, 32, 64, 128, 256, 512]

theorem d3d_feature_levels_strict_order_and_bind_flags_disjoint :
    (d3dLevels.all fun x => (x &&& 0xFF) == 0) = true ∧
    d3dLevels.Pairwise (· < ·) ∧
    (d3dBindFlags.all fun a => d3dBindFlags.all fun b => !(a != b) || (a &&& b) == 0) = true := by
  decide

/-- DXGI swapchain color space selector (`0` = SDR sRGB, `10` = scRGB 16F, `12` = HDR10 PQ). -/
def negotiateDxgiColorSpace (hdrActive forceSdr isXbox preferHdr10 : Bool) : Nat :=
  if hdrActive && !forceSdr then
    if isXbox || preferHdr10 then 12 else 10
  else
    0

/-- WDDM `ALLOW_TEARING` is enabled only when requested, supported, and not on Xbox PresentX. -/
def negotiateDxgiAllowTearing (enableVrr supported isXbox : Bool) : Bool :=
  enableVrr && supported && !isXbox

/-- **Windows & Xbox HDR Swapchain Negotiation Law (`direct_x/hdr_swapchain.rs`)**:
    `ForceSdr` or inactive HDR always negotiates SDR (`0`), Xbox HDR always negotiates HDR10 PQ (`12`)
    with WDDM tearing disabled, and Windows Desktop HDR negotiates scRGB (`10`) by default. -/
theorem dxgi_hdr_swapchain_negotiation_sound
    (hdrActive isXbox preferHdr10 enableVrr supported : Bool) :
    negotiateDxgiColorSpace hdrActive true isXbox preferHdr10 = 0 ∧
    negotiateDxgiColorSpace false false isXbox preferHdr10 = 0 ∧
    negotiateDxgiColorSpace true false true preferHdr10 = 12 ∧
    negotiateDxgiColorSpace true false false false = 10 ∧
    negotiateDxgiAllowTearing enableVrr supported true = false := by
  refine ⟨?_, ?_, ?_, rfl, ?_⟩
  · cases hdrActive <;> cases isXbox <;> cases preferHdr10 <;> rfl
  · cases isXbox <;> cases preferHdr10 <;> rfl
  · cases preferHdr10 <;> rfl
  · cases enableVrr <;> cases supported <;> rfl

end FerroLean.Src.Windows.FerroUIWin32.DirectX
