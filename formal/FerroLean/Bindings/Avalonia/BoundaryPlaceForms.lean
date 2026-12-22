import FerroLean.Bindings.Avalonia.AnswerRecords
import FerroLean.Bindings.Avalonia.BareHandles
import FerroLean.Bindings.Avalonia.CellsInPlace
import FerroLean.Bindings.Avalonia.ChangeTakes
import FerroLean.Bindings.Avalonia.CommandRing
import FerroLean.Bindings.Avalonia.DialogEnds
import FerroLean.Bindings.Avalonia.DirectWrite
import FerroLean.Bindings.Avalonia.ElementsThatLeft
import FerroLean.Bindings.Avalonia.EndedTexts
import FerroLean.Bindings.Avalonia.FinalizerOwner
import FerroLean.Bindings.Avalonia.FirstElements
import FerroLean.Bindings.Avalonia.Followed
import FerroLean.Bindings.Avalonia.FramesOfTextures
import FerroLean.Bindings.Avalonia.Givers
import FerroLean.Bindings.Avalonia.Islands
import FerroLean.Bindings.Avalonia.JobsByPriority
import FerroLean.Bindings.Avalonia.JoinedTurns
import FerroLean.Bindings.Avalonia.KnownObjects
import FerroLean.Bindings.Avalonia.KnownPlaces
import FerroLean.Bindings.Avalonia.ListsFollowed
import FerroLean.Bindings.Avalonia.ListsLooked
import FerroLean.Bindings.Avalonia.MenuHandlers
import FerroLean.Bindings.Avalonia.ObjectPlaceResults
import FerroLean.Bindings.Avalonia.OneTreeLaws
import FerroLean.Bindings.Avalonia.OperationLaws
import FerroLean.Bindings.Avalonia.PathTexts
import FerroLean.Bindings.Avalonia.PeerTables
import FerroLean.Bindings.Avalonia.PicturesOfCards
import FerroLean.Bindings.Avalonia.RecordNumbers
import FerroLean.Bindings.Avalonia.RecordOwner
import FerroLean.Bindings.Avalonia.Refusals
import FerroLean.Bindings.Avalonia.SecondHalves
import FerroLean.Bindings.Avalonia.SeenValues
import FerroLean.Bindings.Avalonia.SharedAnswers
import FerroLean.Bindings.Avalonia.Shown
import FerroLean.Bindings.Avalonia.SlotReading
import FerroLean.Bindings.Avalonia.SourceTable
import FerroLean.Bindings.Avalonia.TakenObjects
import FerroLean.Bindings.Avalonia.TimersAsked
import FerroLean.Bindings.Avalonia.ToldWhenHeard
import FerroLean.Bindings.Avalonia.TreesInPlace
import FerroLean.Bindings.Avalonia.TurnsWait
import FerroLean.Bindings.Avalonia.ValuesByPlace
import FerroLean.Bindings.Avalonia.ValuesGivenBack
import FerroLean.Bindings.Avalonia.WaitingTexts
import FerroLean.Bindings.Avalonia.WindowPlatforms
import FerroLean.Src.FerroUIBase.GivenValues
import FerroLean.Src.FerroUIBase.LanguageBinding
import FerroLean.Src.FerroUIBase.RefusedCalls
import FerroLean.Src.FerroUIBase.StyleEdges
import FerroLean.Src.FerroUIBase.StyleHandlerEquality
import FerroLean.Src.FerroUIBase.StyleSets
import FerroLean.Src.FerroUIBase.StyleSharing
import FerroLean.Src.FerroUIBase.StyleSharingDeviation
import FerroLean.Src.FerroUIOpenGL.EglSwitch
import FerroLean.Src.FerroUIOpenGL.ImportedObjects

/-!
  # FerroLean.Bindings.Avalonia.BoundaryPlaceForms

  What `BoundaryPlaces` says of an area of the boundary, and the modules with the laws it names.
-/

namespace FerroLean.Bindings.Avalonia.BoundaryPlaceForms

/-- A function or a type in a file, below `bindings/avalonia` if the path does not say `src/FerroUI`. -/
structure CodePlace where
  file : String
  name : String
  deriving DecidableEq, Repr

structure Places where
  code : List CodePlace
  tests : List String
  /-- Laws about the form or the protocol. -/
  laws : List Lean.Name := []
  /-- Laws about the cost. -/
  costs : List Lean.Name := []
  /-- The last part of the names `avalonia.<boundary>.<fact>` of the source contracts. -/
  contracts : List String

/-- Whether an area names its code, a test and a source contract. -/
def Places.whole (p : Places) : Bool := !p.code.isEmpty && !p.tests.isEmpty && !p.contracts.isEmpty

theorem whole_has_all_three (p : Places) (whole : p.whole = true) : p.code ≠ [] ∧ p.tests ≠ [] ∧ p.contracts ≠ [] := by
  refine ⟨fun empty => ?_, fun empty => ?_, fun empty => ?_⟩ <;> simp [Places.whole, empty] at whole

def native (file name : String) : CodePlace := ⟨"bindings/avalonia/native/src/" ++ file ++ ".rs", name⟩
def base (file name : String) : CodePlace := ⟨"bindings/avalonia/src/Avalonia.Base/Runtime/" ++ file ++ "Runtime.cs", name⟩
def controls (file name : String) : CodePlace :=
  ⟨"bindings/avalonia/src/Avalonia.Controls/Runtime/" ++ file ++ "Runtime.cs", name⟩
def interop (file name : String) : CodePlace := ⟨"bindings/avalonia/src/FerroUI.Avalonia.Interop/" ++ file ++ ".cs", name⟩

end FerroLean.Bindings.Avalonia.BoundaryPlaceForms
