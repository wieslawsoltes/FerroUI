import FerroLean.Bindings.Avalonia.BoundaryPlaces

/-!
  # FerroLean.Bindings.Avalonia.Lifetimes

  Every kind of memory at the boundary as a small machine: the states it goes through, whether somebody holds it
  there, what moves it on, on which thread, and the code that does. `LifetimeRules` checks the machines,
  `BoundaryPage` draws them.
-/

namespace FerroLean.Bindings.Avalonia.Lifetimes
open FerroLean.Bindings.Avalonia.BoundaryMap FerroLean.Bindings.Avalonia.BoundaryPlaces

inductive Kind where
  | element | netObject | weakHandle | place | source | enumSource | subscription | template | binding | styleFrame | text | bitmap
  | drawing | island | record
  deriving DecidableEq, Repr

inductive Cause where
  /-- Code of the application, or the engine at its request. -/
  | asked
  /-- The collector of .NET, some time after nobody holds it. -/
  | collector
  /-- The UI thread, when it takes its next jobs. -/
  | dispatcher
  /-- In the same call. -/
  | atOnce
  /-- Only when another one of its kind is made. -/
  | nextOne
  deriving DecidableEq, Repr

structure Stage where
  name : String
  held : Bool
  deriving DecidableEq, Repr

/-- The last stage of every life. -/
def gone : Stage := ⟨"freed", false⟩

structure Turn where
  before : Nat
  after : Nat
  cause : Cause
  what : String
  thread : Thread := .ui
  code : Option CodePlace := none

structure Life where
  kind : Kind
  title : String
  holders : String
  bytes : String
  stages : List Stage
  turns : List Turn

private def native (file name : String) : Option CodePlace := some ⟨"bindings/avalonia/native/src/" ++ file ++ ".rs", name⟩
private def base (file name : String) : Option CodePlace :=
  some ⟨"bindings/avalonia/src/Avalonia.Base/Runtime/" ++ file ++ "Runtime.cs", name⟩
private def interop (file name : String) : Option CodePlace := some ⟨"bindings/avalonia/src/FerroUI.Avalonia.Interop/" ++ file ++ ".cs", name⟩

def today : List Life := [
  { kind := .element, title := "Element of FerroUI", holders := "its .NET object by a counted handle, its parent", bytes := "1,024 in FerroUI"
    stages := [⟨"held by its .NET object", true⟩, ⟨"in the tree as well", true⟩, ⟨"handle in the queue", false⟩, gone]
    turns := [⟨0, 1, .asked, "added to a parent", .ui, native "managed" "ferro_avalonia_visual_insert"⟩,
      ⟨1, 0, .asked, "removed", .ui, native "managed" "ferro_avalonia_visual_remove"⟩,
      ⟨0, 2, .collector, "its memory is gone, and the finalizer of its owner queues the handle", .any, base "AvaloniaObject" "NativeElement"⟩,
      ⟨2, 3, .dispatcher, "64 are released with a call", .ui, interop "FerroFrameAndDispatcher" "DrainPendingReleases"⟩] },
  { kind := .netObject, title := ".NET object of an element", holders := "the application, the .NET lists of its parent", bytes := "336 in .NET"
    stages := [⟨"referred to", true⟩, ⟨"nobody refers to it", false⟩, gone]
    turns := [⟨0, 1, .asked, "the last reference goes", .ui, base "StylingAndVisual" "OnVisualChildrenChanged"⟩,
      ⟨1, 2, .collector, "collected; FerroUI keeps only a weak handle", .any, base "AvaloniaObject" "InitializeNativeHandle"⟩] },
  { kind := .weakHandle, title := "Weak handle", holders := "FerroUI, the forms of objects its object kept", bytes := "8 in the runtime, for ever"
    stages := [⟨"stands for the object", true⟩, ⟨"stands for nothing; forms may name it", false⟩, ⟨"freed", false⟩]
    turns := [⟨0, 1, .asked, "the object is released", .any, interop "FerroWeak" "Release"⟩,
      ⟨1, 2, .atOnce, "waits for the next object, and is never given back", .any, interop "FerroWeak" "For"⟩] },
  { kind := .record, title := "Record of an element", holders := "the element, by its number; the list of changes may name it", bytes := "64 in FerroUI, for ever"
    stages := [⟨"of an element", true⟩, ⟨"empty, until another element has the handle", false⟩, gone]
    turns := [⟨0, 1, .asked, "the .NET object is released", .ui, native "records" "take_record"⟩,
      ⟨1, 2, .atOnce, "waits for the next element, and is never given back", .ui, native "records" "give_record"⟩] },
  { kind := .place, title := "Place of an object that is a value", holders := "the copies of its form in FerroUI", bytes := "16 in .NET, 24 in FerroUI"
    stages := [⟨"copies in FerroUI", true⟩, ⟨"form in the list", false⟩, gone]
    turns := [⟨0, 0, .asked, "copied, or a copy dropped", .ui, native "managed_object" "ManagedObject"⟩,
      ⟨0, 1, .asked, "the last copy goes", .ui, native "managed_object" "free"⟩,
      ⟨1, 2, .dispatcher, "the list is taken", .ui, interop "FerroHeld" "TakeAll"⟩] },
  { kind := .source, title := "Source of values", holders := "the store of its object", bytes := "not counted"
    stages := [⟨"in the store", true⟩, ⟨"store or object dropped it", false⟩, gone]
    turns := [⟨0, 1, .asked, "ended, or its object is gone", .ui, native "store" "ferro_avalonia_store_end"⟩,
      ⟨1, 2, .atOnce, "freed; its number waits for the next sweep", .ui, native "store" "is_gone"⟩] },
  { kind := .enumSource, title := "Source of values of an enumeration", holders := "the table of the sources", bytes := "not counted"
    stages := [⟨"in the table", true⟩, ⟨"its object is gone, or nobody can end it", false⟩, gone]
    turns := [⟨0, 2, .asked, "ended", .ui, native "store" "ferro_avalonia_store_end"⟩,
      ⟨0, 1, .collector, "the .NET side is collected", .any, base "AvaloniaObject" "ValueSource"⟩,
      ⟨1, 2, .nextOne, "swept when the table is full", .ui, native "store" "is_over"⟩] },
  { kind := .subscription, title := "Handler of an event of FerroUI", holders := "a static table of .NET", bytes := "16 in .NET"
    stages := [⟨"in the table", true⟩, ⟨"taken out, its number reserved", false⟩, gone]
    turns := [⟨0, 1, .asked, "disposed", .any, interop "FerroFrameAndDispatcher" "Unsubscribe"⟩,
      ⟨1, 2, .dispatcher, "FerroUI forgets it, the number is free", .ui, interop "FerroFrameAndDispatcher" "CompleteUnsubscribeOnUi"⟩] },
  { kind := .template, title := "Template of .NET", holders := "the .NET object; FerroUI has a number, controls a weak handle", bytes := "8 of its handle for ever"
    stages := [⟨"used", true⟩, ⟨"job waits", false⟩, gone]
    turns := [⟨0, 1, .collector, "the finalizer posts a job", .any, interop "FerroElementBridge" "Template"⟩,
      ⟨1, 2, .dispatcher, "forgotten; a control that still has it builds nothing", .ui, interop "FerroWeak" "Forget"⟩] },
  { kind := .binding, title := "Binding expression", holders := "its target", bytes := "not counted"
    stages := [⟨"runs", true⟩, ⟨"nobody refers to it", false⟩, ⟨"job waits", false⟩, gone]
    turns := [⟨0, 3, .asked, "disposed", .ui, base "BindingExpression" "Dispose"⟩,
      ⟨0, 1, .asked, "the target drops it", .ui, none⟩,
      ⟨1, 2, .collector, "the finalizer posts a job", .any, base "BindingExpression" "FerroBindingExpression"⟩,
      ⟨2, 3, .dispatcher, "released", .ui, native "managed_binding" "ferro_avalonia_binding_release"⟩] },
  { kind := .styleFrame, title := "Values of a style at an element", holders := "the element, or all elements that share them", bytes := "nothing in .NET, not counted in FerroUI"
    stages := [⟨"attached", true⟩, ⟨"detached", false⟩, gone]
    turns := [⟨0, 1, .asked, "the element leaves the tree, or the style goes", .ui, some ⟨"src/FerroUI.Base/property_store/value_store.rs", "remove_frames_where"⟩⟩,
      ⟨1, 2, .atOnce, "freed with the last element that has them", .ui, some ⟨"src/FerroUI.Base/property_store/value_store.rs", "remove_frames_where"⟩⟩] },
  { kind := .text, title := "Formatted text", holders := "its .NET object", bytes := "not counted"
    stages := [⟨"held", true⟩, ⟨"given back to its thread", false⟩, gone]
    turns := [⟨0, 1, .collector, "the finalizer gives the handle back", .any, interop "FerroBound" "FerroOwned"⟩,
      ⟨1, 2, .dispatcher, "released", .ui, some ⟨"src/FerroUI.CApi.Base/opaque.rs", "give_back"⟩⟩] },
  { kind := .bitmap, title := "Bitmap", holders := "its .NET object, the drawings that show it", bytes := "4 for each pixel in FerroUI"
    stages := [⟨"held", true⟩, ⟨"handle in the queue", false⟩, gone]
    turns := [⟨0, 1, .asked, "disposed", .any, base "Bitmap" "Dispose"⟩,
      ⟨0, 1, .collector, "or the finalizer queues the handle", .any, base "Bitmap" "Handle"⟩,
      ⟨1, 2, .dispatcher, "released; drawings keep the pixels they show", .ui, interop "FerroFrameAndDispatcher" "DrainPendingReleases"⟩] },
  { kind := .drawing, title := "Context of a drawing", holders := "the call of Render", bytes := "not counted"
    stages := [⟨"the call runs", true⟩, ⟨"the call is over", false⟩, gone]
    turns := [⟨0, 1, .asked, "Render returns or throws", .ui, native "custom_draw" "run_managed_render"⟩,
      ⟨1, 2, .atOnce, "the guard takes the token back", .ui, native "custom_draw" "DrawFrameGuard"⟩] } ]

/-- What the plan changes: islands, and weak handles that are counted. -/
def planned : List Life := [
  { kind := .island, title := "Island: the .NET objects of a connected tree", holders := "the application; a shown window", bytes := "58 for an element in .NET"
    stages := [⟨"referred to", true⟩, ⟨"nobody refers to any member", false⟩, ⟨"one number in the queue", false⟩, gone]
    turns := [⟨0, 0, .asked, "a part leaves with an island of its own", .ui, none⟩,
      ⟨0, 1, .asked, "the last reference goes", .ui, none⟩,
      ⟨1, 2, .collector, "one finalizer", .any, none⟩, ⟨2, 3, .dispatcher, "all its elements are released", .ui, none⟩] },
  { kind := .weakHandle, title := "Weak handle of an island", holders := "FerroUI, the forms of objects its members kept", bytes := "8 in the runtime"
    stages := [⟨"stands for the island", true⟩, ⟨"forms are left", true⟩, ⟨"no form is left", false⟩, gone]
    turns := [⟨0, 1, .dispatcher, "the island is released", .ui, none⟩, ⟨1, 2, .asked, "the last form is used up", .ui, none⟩,
      ⟨2, 3, .dispatcher, "freed", .ui, none⟩] } ]

/-- Every life begins held, and its turns lead from one of its stages to another. -/
theorem lives_begin_held :
    (today ++ planned).all (fun l => (l.stages.head?.map (·.held)).getD false &&
      l.turns.all (fun t => t.before < l.stages.length && t.after < l.stages.length)) = true := by decide

end FerroLean.Bindings.Avalonia.Lifetimes
