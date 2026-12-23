import Lake
open Lake DSL

package seven_guis where
  leanOptions := #[
    ⟨`autoImplicit, false⟩,
    ⟨`relaxedAutoImplicit, false⟩,
    ⟨`warningAsError, true⟩,
    ⟨`warn.sorry, true⟩
  ]

require ferroui from "../../../../bindings/lean4/full"

@[default_target]
lean_lib SevenGuis

lean_exe counter where
  root := `MainCounter

lean_exe temperature where
  root := `MainTemperature

lean_exe flight_booker where
  root := `MainFlightBooker

lean_exe timer where
  root := `MainTimer

lean_exe crud where
  root := `MainCrud

lean_exe circle_drawer where
  root := `MainCircleDrawer

lean_exe cells where
  root := `MainCells

lean_exe verify_all where
  root := `SevenGuis.VerifyAll

lean_exe capture_all where
  root := `SevenGuis.CaptureAll
