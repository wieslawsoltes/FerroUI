import FerroLean.Bindings.DotNet.AnswerRecords
import FerroLean.Bindings.DotNet.BareHandles
import FerroLean.Bindings.DotNet.CellsInPlace
import FerroLean.Bindings.DotNet.ChangeTakes
import FerroLean.Bindings.DotNet.CommandRing
import FerroLean.Bindings.DotNet.DialogEnds
import FerroLean.Bindings.DotNet.DirectWrite
import FerroLean.Bindings.DotNet.ElementsThatLeft
import FerroLean.Bindings.DotNet.EndedTexts
import FerroLean.Bindings.DotNet.FinalizerOwner
import FerroLean.Bindings.DotNet.FirstElements
import FerroLean.Bindings.DotNet.Followed
import FerroLean.Bindings.DotNet.FramesOfTextures
import FerroLean.Bindings.DotNet.Givers
import FerroLean.Bindings.DotNet.Islands
import FerroLean.Bindings.DotNet.JobsByPriority
import FerroLean.Bindings.DotNet.JoinedTurns
import FerroLean.Bindings.DotNet.TurnsSeen
import FerroLean.Bindings.DotNet.KnownObjects
import FerroLean.Bindings.DotNet.KnownPlaces
import FerroLean.Bindings.DotNet.ListsFollowed
import FerroLean.Bindings.DotNet.ListsLooked
import FerroLean.Bindings.DotNet.MenuHandlers
import FerroLean.Bindings.DotNet.ObjectPlaceResults
import FerroLean.Bindings.DotNet.OneTreeLaws
import FerroLean.Bindings.DotNet.OperationLaws
import FerroLean.Bindings.DotNet.OwnersByTurn
import FerroLean.Bindings.DotNet.PathTexts
import FerroLean.Bindings.DotNet.PeerTables
import FerroLean.Bindings.DotNet.PicturesOfCards
import FerroLean.Bindings.DotNet.RecordNumbers
import FerroLean.Bindings.DotNet.RecordOwner
import FerroLean.Bindings.DotNet.Refusals
import FerroLean.Bindings.DotNet.SecondHalves
import FerroLean.Bindings.DotNet.SeenValues
import FerroLean.Bindings.DotNet.SharedAnswers
import FerroLean.Bindings.DotNet.Shown
import FerroLean.Bindings.DotNet.SlotReading
import FerroLean.Bindings.DotNet.SourceTable
import FerroLean.Bindings.DotNet.TakenObjects
import FerroLean.Bindings.DotNet.TimersAsked
import FerroLean.Bindings.DotNet.ToldWhenHeard
import FerroLean.Bindings.DotNet.TreesInPlace
import FerroLean.Bindings.DotNet.TurnsWait
import FerroLean.Bindings.DotNet.ValuesByPlace
import FerroLean.Bindings.DotNet.ValuesGivenBack
import FerroLean.Bindings.DotNet.WaitingTexts
import FerroLean.Bindings.DotNet.WindowPlatforms
import FerroLean.Src.FerroUIBase.GivenValues
import FerroLean.Src.FerroUIBase.LanguageBinding
import FerroLean.Src.FerroUIPlatformCore.RefusedCalls
import FerroLean.Src.FerroUIBase.StyleEdges
import FerroLean.Src.FerroUIBase.StyleHandlerEquality
import FerroLean.Src.FerroUIBase.StyleSets
import FerroLean.Src.FerroUIBase.StyleSharing
import FerroLean.Src.FerroUIBase.StyleSharingDeviation
import FerroLean.Src.FerroUIPlatformCore.WaitingWords
import FerroLean.Src.FerroUIOpenGL.EglSwitch
import FerroLean.Src.FerroUIOpenGL.ImportedObjects

/-!
  # FerroLean.Bindings.DotNet.BoundaryPlaceForms

  What `BoundaryPlaces` says of an area of the boundary, and the modules with the laws it names.
-/

namespace FerroLean.Bindings.DotNet.BoundaryPlaceForms

/-- A function or a type in a file, below `bindings/dotnet` if the path does not say `src/FerroUI`. -/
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
  /-- The last part of the names `dotnet.<boundary>.<fact>` of the source contracts. -/
  contracts : List String

/-- Whether an area names its code, a test and a source contract. -/
def Places.whole (p : Places) : Bool := !p.code.isEmpty && !p.tests.isEmpty && !p.contracts.isEmpty

theorem whole_has_all_three (p : Places) (whole : p.whole = true) : p.code ≠ [] ∧ p.tests ≠ [] ∧ p.contracts ≠ [] := by
  refine ⟨fun empty => ?_, fun empty => ?_, fun empty => ?_⟩ <;> simp [Places.whole, empty] at whole

def native (file name : String) : CodePlace := ⟨"bindings/dotnet/native/src/" ++ file ++ ".rs", name⟩
def base (file name : String) : CodePlace := ⟨"bindings/dotnet/src/Avalonia.Base/Runtime/" ++ file ++ "Runtime.cs", name⟩
def controls (file name : String) : CodePlace :=
  ⟨"bindings/dotnet/src/Avalonia.Controls/Runtime/" ++ file ++ "Runtime.cs", name⟩
def interop (file name : String) : CodePlace := ⟨"bindings/dotnet/src/FerroUI.Avalonia.Interop/" ++ file ++ ".cs", name⟩

end FerroLean.Bindings.DotNet.BoundaryPlaceForms
