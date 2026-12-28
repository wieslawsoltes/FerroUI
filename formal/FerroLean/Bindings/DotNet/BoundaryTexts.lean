import FerroLean.Bindings.DotNet.BoundaryMap

/-!
  # FerroLean.Bindings.DotNet.BoundaryTexts

  The words of the page for each boundary: its name, what it is, and what is still open.
-/

namespace FerroLean.Bindings.DotNet.BoundaryTexts
open FerroLean.Bindings.DotNet.BoundaryMap

def title : Area → String
  | .values => "Values" | .objectValues => "Object Values" | .directProperties => "Direct Properties"
  | .sources => "Sources" | .bindings => "Bindings" | .styles => "Styles" | .classes => "Classes" | .markup => "Markup"
  | .tree => "Tree" | .items => "Items" | .selection => "Selection" | .input => "Input"
  | .nativeEvents => "Events of FerroUI" | .layoutOverrides => "Layout Overrides" | .layoutResults => "Layout Results"
  | .drawing => "Drawing" | .media => "Media" | .pixels => "Pixels" | .text => "Text" | .dispatcher => "Dispatcher"
  | .release => "Release" | .peers => "Object of an Element" | .startUp => "Start-Up" | .signals => "Signals"
  | .commandRing => "Ring of Drawings" | .frames => "Frames" | .culture => "Culture" | .popups => "Popups"
  | .changes => "Sets of Changes"

/-- The name of a boundary in the ids of the source contracts. -/
def areaKey (a : Area) : String := (title a).toLower.map (fun c => if c = ' ' || c = '-' then '_' else c)

/-- What GitHub makes of a heading with this title. -/
def anchor (a : Area) : String := (title a).toLower.map (fun c => if c = ' ' then '-' else c)

def about : Area → String
  | .values => "An object of FerroUI has eight slots for values of its own. .NET finds the number of a property among them and reads the value where it is; a value is written there too unless FerroUI hears of its change, and .NET tells the change to its own handlers. All others are written by a call, and the change is told back. What is inherited is read once for all that inherit from the same object."
  | .objectValues => "A value that only .NET has, as a data context, stays in .NET at a place of the object that gave it. FerroUI counts its copies of the place, and says when none is left. Where FerroUI has a property for it with a type .NET does not share, that gets the value in one of four forms: a number, a text, a handle or a list of numbers. The transitions of an element are a list there that follows the one of .NET in one pass, and keeps the object of each that stays."
  | .directProperties => "A direct property has its value in a field of its class. A dictionary in .NET and a property of FerroUI have it a second and a third time."
  | .sources => "An observable or a style of .NET gives a property one value after another at a priority. The store of the object has an entry for them, which takes each value itself and goes with the object. While another value hides it nobody follows the observable or the binding: FerroUI says so, and asks when the other one goes. The value there is then is the answer to that. One value at a priority is one call, and has a number until it is taken back."
  | .bindings => "A binding is an expression of .NET, that of the official package: its mode, fallback, converter and errors concern objects of .NET alone. FerroUI reads its path once for each text, and finds the ancestor or the templated parent it starts at. Its values go into the slot of the property, or into a source of the store. FerroUI follows a resource and a property of the templated parent by itself, and asks for an expression where it has the setter, as in a style. A converter of FerroUI is one call; an answer that is one of the values it got comes back as its place, so that .NET has the same object."
  | .styles => "The styles and themes that .NET loads are objects of FerroUI, which matches them and shares their values between the elements. A style gives its setters once, when it first matches an element, and again after they changed. FerroUI asks .NET for what only it knows: an object a template builds, a resource, whether two objects are equal, and to run an animation. A resource .NET asks for is answered once; .NET reads the answer in the memory of FerroUI as long as nothing changed."
  | .classes => "Each side has the list of the classes of an element. The one of FerroUI takes the numbers of the names after a change."
  | .markup => "FerroUI reads markup and builds its tree of nodes. It asks .NET for the types, and has .NET make the objects and set what is no property of FerroUI."
  | .tree => "FerroUI has the logical and the visual tree. .NET reads who is above an element and who is below it in the memory of the element each time a member is read, and goes through the trees so. It has a list of the children for a panel, and for others where somebody asked for one. Such a list gives its changes to FerroUI, and takes those FerroUI makes. What happens in a tree is told to a class that overrides the member for it, and to an element with a handler."
  | .items => "The items belong to the application. FerroUI decides which are shown, and asks .NET for a container when one comes into view and when one leaves. Those a theme gives a control or a menu are in a list of FerroUI, which one of .NET follows as it does the children of a panel."
  | .selection => "FerroUI has the selection of a control and of a model. .NET asks it, and is told the indexes of what came and what went. FerroUI counts the updates of a control, and tells the end of the outermost one where something in .NET waits for it."
  | .input => "FerroUI routes an event once, and tells the .NET objects on the route that have a handler or an override. All of them see one struct. The handler of a menu is FerroUI's, which asks .NET for the members a class overrides."
  | .nativeEvents => "Events of FerroUI with a .NET handler come through one function, which gets the handler with the call; it is freed with its subscription, or with its object. An event of an element is connected with its first handler, or where a class overrides what it is told by."
  | .layoutOverrides => "FerroUI measures and arranges. It calls .NET only for a class of the application that overrides a member of the layout, which .NET tells once for the class."
  | .layoutResults => "Bounds and sizes are in the element of FerroUI. .NET reads them there, after FerroUI has taken what was written. A change of the bounds is told where somebody hears it."
  | .drawing => "A class that overrides Render draws into the recording of FerroUI while the call runs: each operation is a record, and they go with one call. One that names an object goes at once. A custom operation gets the canvas of the frame."
  | .media => "Brushes, geometries, pens and effects are objects of FerroUI. .NET has a counted handle of each, and sends what they are made of. A visual or a brush of the composition knows its object of .NET weakly, so that there is one of each. A picture an application drew with its own graphics comes by the handle the platform has for it, never by its pixels."
  | .pixels => "The pixels of a bitmap or a rendered frame are in the memory of FerroUI. .NET locks them in a word both sides see, reads or writes them there, and gives them back: until then the renderer and every other thread wait."
  | .text => "FerroUI formats, measures and draws text. .NET describes the characters and the runs, and has the number of what was made."
  | .dispatcher => "A job of .NET stays in .NET. It has a turn in the queue of FerroUI, and runs when that comes. Each priority has a word with the number of its turns, and a job is one more there, without a call; FerroUI gives those that came since a place in its queue when it looks at it. While the next one is a turn again, .NET runs it at once, and says its priority where that is another one."
  | .release => "The thread of the finalizers may not call FerroUI, which belongs to the UI thread. It puts the handles of the elements that are gone down in FerroUI and does not wait. The UI thread takes all of them back in one pass when it makes objects or runs jobs the next time, or with a job of its own."
  | .peers => "Every element of .NET has a .NET object, and a weak handle, but no finalizer: after a collection there is one look over those it may have taken, and what FerroUI has for an object is given back once its memory is gone. Both sides have a record for it, which an element names by a number: the weak handle, what is heard, and what was written. A class of a crate beside the controls gets the next number of a class when its crate is asked for first."
  | .startUp => "The library gives the addresses of its functions, the sizes and offsets of what is shared, and a fingerprint of the functions and of all that both sides know of the shared memory. Code generated for another library does not start, and says which versions both are of."
  | .signals => "A table of numbers that both sides read and write with atomic instructions, with a bit for each that changed."
  | .commandRing => "What a drawing draws waits as records in a buffer and goes with one call. Nothing else waits there."
  | .frames => "A whole tree can be described as records in a buffer of .NET. FerroUI compares it with what is there and changes only the difference."
  | .culture => "The conventions for numbers and dates of .NET are sent once, and again when the user changes them."
  | .popups => "FerroUI opens, places and closes what is shown beside its place in the tree, and tells .NET. Who waits for the end of a dialog hears it once, after what the dialog itself does. A window can have a platform in .NET, which FerroUI asks for its cursor, its decorations, its insets, its input pane and its popups."
  | .changes => "What .NET wrote without a call has an effect on the layout or the drawing. It is noted in the record, and the record in a list, which FerroUI takes before it looks."

/-- What is still open, beside the rules that are broken. -/
def stillOpen : Area → String
  | .values => "In a program compiled ahead of time the override of OnPropertyChanged is not found, and a class that has a second member of the name throws. Find may ask the flag for rare values in place of the pointer to the block, compare before it looks at the filter, and answer IsSet, IsAnimating, the priority and the base value for what is in a slot; clearing a property without its bit needs no call."
  | .tree => "The children of a panel are a list of .NET beside the one of FerroUI, with a reference for each: 8 bytes. Elements that are added one at a time cross once each."
  | .bindings => "A number goes through the expression in a box, which the collector takes."
  | .selection => "Selecting an item nobody in .NET hears of is one call. Where somebody does, or has asked for the list of the selected items, .NET is called back, reads what it needs and searches that list for what left it."
  | .styles => "The laws and the vectors are about the engine in Rust; that .NET gives it the same styles is tested, not proven."
  | .commandRing => "The bytes are copied before they are drawn, so that a brush that asks .NET can add new ones."
  | .drawing => "An operation with the handle of an object is a call of its own, because the object may change after it; text is always one. The records are not measured."
  | .layoutOverrides => "A second measure with the same size still calls .NET; the size may be compared first."
  | .items => "Four calls of .NET for a row that comes into view; one with all rows is not designed. The budgets count 22 calls and 9 calls of .NET for a row that takes another item (22 December 2026), and the model has a part of them."
  | _ => ""

set_option maxRecDepth 8000 in
/-- Every boundary is described under a title of its own, so that each link of the index has one place to go. -/
theorem every_boundary_is_described :
    today.all (fun b => about b.area != "") = true ∧ (today.map (fun b => title b.area)).Nodup := by decide

end FerroLean.Bindings.DotNet.BoundaryTexts
