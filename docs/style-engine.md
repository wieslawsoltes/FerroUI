# The style engine

How FerroUI decides what styles give an element, and tells it when that changes: the architecture,
the implementation, how it is held to the behavior of the original, every optimization with what it
measured, where the time goes now, and what comes next. How to write styles and controls that are
fast with it is in [style-performance.md](style-performance.md).

The engine of the original applies each matching style to each element as a frame of its own (a
`StyleInstance` with an activator), and when anything turns it looks at every property of the
element again. FerroUI keeps that engine, and uses it as the judge in the tests; what applications
run is the engine described here.

## 1. The idea

Elements in the same situation get the same rules, the same rules turn on together, and the same
values follow. So the engine computes what the styles give once for each situation and shares it:

- a **rule set** (`StyleSet`): the rules that the styles of an element's lists give an element of its
  kind, in the order of their strength;
- a **state** (`StyleState`): which of those rules are on, and the value each property gets from them
  (its *winner*);
- an **edge** (`Edge`): what changes between two states, in the order the original tells it.

An element holds a reference to its state. When its classes change, it looks up its next state and
goes along the edge between the two: the edge was computed once, for every element that takes it.
An element without values of its own needs no effective value for a property a state gives: it reads
the winner of its state.

## 2. Code

| Part | File |
|---|---|
| Rule lists by element kind, the making of rules, caches | `src/FerroUI.Base/styling/engine/mod.rs` |
| Selectors compiled to conditions over classes | `styling/engine/compile.rs` |
| The same for selectors that are data in a table | `styling/engine/table.rs` |
| Control themes as data, and what makes objects of them | `styling/style_table.rs` |
| Classes as bits, element names as numbers | `styling/engine/names.rs` |
| Rule sets, states, winners, edges | `styling/engine/set.rs` |
| Rules that ask for classes above the element | `styling/engine/above.rs` |
| The state of one element, going from state to state | `src/FerroUI.Base/property_store/style_part.rs` |
| Values a setter looks up by key, kept by the element | `property_store/resource_entry.rs` |
| The same as values of the states (feature `language-binding`) | `styling/engine/found.rs` |
| What a template gives a part: its fixed values and one-way template bindings | `property_store/template_part.rs` |
| A local value that ends over a style | `property_store/value_store.rs` (`clear_value`), `property_store/style_part.rs` (`style_under_local`) |
| What a change of a property has an effect on, applied at once (feature `language-binding`) | `src/FerroUI.Base/language_binding.rs` (`settle`), `ferro_property.rs` (`effects_on_class`) |
| Class tests by bits for activators | `styling/activators/style_class_activator.rs` (`ClassMatch`) |
| The engine of the original (frames, the judge in the tests) | `styling/style_instance.rs`, `styling/style_base.rs` |

## 3. From styles to rules

**Lists and kinds.** The styles an element gets come from lists: its control theme, the theme of its
templated parent, the style hosts above it, its own styles. What a selector reads of an element that
does not change while it is styled (its style key, its name, the name and kind of its templated
parent) are its `Facts`. For each list and each kind of element the engine makes a `RuleList` once
(`part`), kept by the facts that making it read and by which those are: a list that never looked at a
name or at the templated parent serves every element of the kind. It joins the lists of an element
(`join`, cached by the facts and the lists), and keeps the
last lists asked for in `LAST`, found with one comparison, or up to four: the place of a question follows from the address of
a type, which changes with every link and every start, so kinds of elements that have the same place are kept beside each other (`Table`).
More places for the few kinds that find none were counted in three forms (up to 16 comparisons; a mark of one byte for each place, eight looked at at once;
the usual place first and the marks behind it): the small cases of an element that comes took 6 to 16 % more instructions with the first, 4 to 9 % with the
second and 3 to 8 % with the third, and all 147 cases 0.5 to 0.9 % on average. So it stays at four: what a kind without a place costs is one question more, and it is rare.

The facts are worked out once for a question and handed on from list to list. A list says in which forms it has rules (`OfList::ways`: read without
the name and the templated parent, with one of them, with both), and only those are looked for. A list that has to be made can run code of a program,
which may change the name, the templated parent and the style key, so what comes behind it works the facts out anew.

**Lists that say nothing about an element.** A template whose root has styles of its own (`Border.Styles`
for one part) makes a list for each instance of the control. If that list were one of those every part is
asked with, no two instances would share anything. So a short list (at most four styles, so no
application's and no theme's) is left out for an element whose style key none of its styles can be for
(`Styles::speaks_to`, by the class each selector begins with; a style without such a class, with styles
inside or inside another one is never left out). The rules are the same with it and without it: it has
none for the element. What such a list changes later is forgotten for the lists it is in
(`forget_last_of`), and a host that is in no tree tells nobody when it gets styles: nothing below it
has kept who its hosts are (`StyledElement::style_scope`). In a tree it tells where somebody at or below it has asked
for a scope (`may_have_scopes_below`), so a style that comes to a panel nobody asked about concerns nobody. Above an element is its styling parent, from which
it inherits values: for the content of a control that is the presenter in the template and not the control,
its logical parent (`StyledElement::scope_above`). When an element in a tree gets another styling parent, its
scope is asked for anew, and only if it is another one is what those below it keep forgotten
(`StyledElement::styling_parent_changed`).

**Elements without a rule.** Most elements of a large subtree have none. While a subtree is attached, the
walk (`AttachStylingContext`) has what is above the element whose children are attached: the scope of its
styles and the themes found there, by kind. It also has the last kinds of elements that had neither a theme
nor a rule (`Plain`: the facts of an element with where it was), so the next one like them is done after one
comparison, without a look for its theme. A kind that has a theme by default is none of them, so only an
element with a value for `Theme` is asked for it. What a rule can ask for beside the facts (a class, a state,
a value, a place, an element above) does not make a list empty: the rule is in the list of all elements with
these facts, and they take the way of the others.

What the walk has holds while nothing above changes (`Stamp`): no host begins or stops to have styles, no
style changes, nobody in a tree gets another parent, no resource changes. A handler that runs meanwhile may do
each of these. The walk asks once for each element whether something did, and counts what it saw; the place,
the themes and the kinds are those of a count, and are looked at anew at another one. So the elements the walk
comes to later have what is above them at that moment, as with a look at every host for every element. What is
below an element without styles and resources of its own has what is above that element: the walk goes below it
and comes back with nothing but the element exchanged. An element with another styling parent than the one the
walk comes from looks for itself, and so does what is below it (`engine/attached_tests.rs`).

**Compiling a selector** (`compile.rs`) walks it as `Selector::match_` would, for the facts: the
result is *never*, *always*, or *sometimes* with a condition (`When`) over the classes of the element
and of its templated parent (`/template/` selectors). A class has a number and, for the first 128, a
bit (`names.rs`); a condition is a mask test.

**Control themes that are data.** The markup compiler writes a control theme as a table: setters, and nested styles with
their selectors as steps. The engine reads the steps (`engine/table.rs`) with the walk of `compile.rs` and the same facts, and
has a nested style made an object only when it matches an element of the kind or is open
(`StyleSource::matching`). Most nested styles are for another part of the template, and what a selector asks of the
element itself begins at its last compound, nearly always with a class. A row keeps that place, and an element
compares the class there before anybody walks through the steps (`First`); a build with assertions walks through
them all the same and compares. A step that asks for a property is taken apart as the node of a selector is (`split`,
below): the rest is answered with the list of rules, and the property is asked at each element. When somebody read the nested styles as objects, or changed a selector, the engine asks the objects
from then on. Both ways give the same rules; `docs/xaml-themes.md`, section 2.6, says what is made when.

**Open rules.** A selector that reads more than the facts and the classes (other elements, a position,
a property, a container) is *open*: it is matched at each element, and an activator of the element
turns its rule. The set is shared all the same: the on bits of the open rules are part of the key of a
state. Rules that ask for classes above the element (`.dark TextBlock`, `Border.card > TextBlock`)
have a cheaper activator of their own (`above.rs`, section 6).

Only the nodes that read more are asked at the element (`Split`, `compile.rs`). A selector such as
`TextBox[AcceptsReturn=True]:focus` is a chain of nodes that all have to match. Those that read the
facts are answered with the list of rules, and where one of them never matches the rule is not in the
list. Those that ask for classes are in the condition of the rule beside the open one, as those of any
other rule: a change of a class is a mask test, and no activator of the element listens to its classes.
What is left has an activator, and tells the element when the property or the place changes.

**A rule** (`Rule`) has the entries of its setters:

- *shared* (`EntryKind::Shared`): a plain value, the same at every element. A shared value whose
  property does not inherit, notify, or coerce is *plain*: elements read it from the state without an
  effective value.
- *own* (`EntryKind::Own`): a value each element makes for itself (a binding, a template, a value
  looked up by key). The property is *kept*: it goes through an effective value at the element. The only effective value
  and the only frame of an element are in the block that it has for such things, without one of their own (`Placed`, `Few`).
- *animations* of the style (`Rule::animations`), which run at each element while the rule is on.

**A rule set** sorts its rules by rank (`FramePriority`, the order in which the original inserts
frames) and indexes them by property. It records which properties are kept, which entries elements
make themselves, which rules are open, and whether any rule is animated.

## 4. States and edges

**A state** is the on bits of the rules and, for each property a rule gives, the winner: the strongest
rule that is on and has the property. States are made on demand from a key (the classes of the
element and of its templated parent that the rules test, the bits of the open rules) and cached in
the set. Where the classes of the element alone decide, as in nearly every set, the key is one number.
A state has no copy of a value: the winner is kept once, with the rule or with the resource that was
found, and the state points to it. Two states of a control differ in a few values and share the others.

**An edge** lists the properties whose value or giver changes between two states, each with its old
and new winner and its *place*: where the look of the original would meet it. Two kinds:

- *full* (`Edge::full`): everything that differs, in the order one look at every property tells it;
- *turned* (`Edge::turned`): after a change of classes, the rules that turned, in the order their
  activators are told; a rule with several setters makes the look at every property.

Edges are cached at the state they start from, so going between two states costs a lookup after the
first time. An edge also keeps, per place, the presence bits of the values still to be told
(`untold_old`), which reads during telling need.

## 5. Going from state to state

`ValueStore::go` (`style_part.rs`) takes an element to another state:

1. It checks what a shared edge cannot tell (section 7) and otherwise takes the edge.
2. Where frames of the element itself give properties that change (the bindings of a template to its
   parts), it puts the changes in the order of the original (`in_reference_order`).
3. It tells each change in order (`tell`). A plain property is announced with its old and new value; a
   kept property gets its effective value from the giver at its place (`tell_kept`), and the first value of one is written
   as any other, being its own base value from the beginning (`begin_and_raise`); anything else is
   decided by a look at that property alone (`reevaluate_effective_value`).
4. While it tells, the element is *going* (`Going`): a handler that changes the element's classes or
   styles meanwhile is taken into the rest of the telling (`go_on_the_way`, `was_diverted`), as the
   look of the original would take it in.

**Values a frame of the element also gives.** A part of a template has the bindings of its template
in a frame. Such a frame has a fixed rank against the rules: where it is weaker than the rule that
gives the value, the change is told as without it; where it is stronger, or no rule gives the property
any more, the frame gives the value. Several frames, or a frame of the rule's rank, go to a look at that
property alone. Each change is told at the place where a look would meet its giver, a frame
included (`place_of_frame`), so that what follows a handler goes on from there.

**What comes under an animation.** A button that is let go before its brush is that of the pressed one changes the
value under a transition that runs. The animation goes on over whatever gives that value, a rule, a frame or the
list of a template, so the base value alone is told anew (`EffectiveValueDyn::begin_base`), by the same rules as a
value with nothing over it. A look at the property is left where it may change more: where a local value or one that
code set is under the animation, and for a property that coerces its values. An animation that begins where its
property has no value gives it one that a look finds first (`is_first_animation`): the next change of the rules is
told as any other.

**A template that names a missing resource.** Its expression has nothing to tell when it begins, and gives
its property the default value from the next look at every property on: over the value of a style, and over
an inherited one. The store notes that such an expression came (`note_unasked`, one bit of the element); the
next step to another state asks for it at its place (`take_unasked`), and the bit is cleared. Where a rule
gives the same property a value in that step, both meet at the place of the frame, and the frame is asked
first (`Before`): the value of the rule is never told. An element
without one reads that bit where it has a frame of its own, and nothing otherwise.

**An expression that was ended.** Who has the expression of a setter may end it. The property keeps its
value then and hears nothing more, but a look at every property asks the expression, and finds what it
would give now. No edge says that, so an element with such an expression goes from state to state by looks
(`note_ended`, a second bit beside that one); nobody else asks for the bit but an element that has
effective values of its own.

**What a template gives a part.** Most parts have a few fixed values and a few one-way template bindings
from their template, all at the priority of a template. They are one list of the part (`TemplatePart`):
for each property its value in a box shared with whoever has it (the setter of the style that gave it to
the templated parent, the constant of the template), and which property of the templated parent it
follows. There is one handler at the templated parent for the whole list, no entry, no effective value,
no expression and no observer. The list is read where an effective value of that priority would be read,
and it tells what the entries would tell, in their order: the subscriptions at the templated parent have
the tokens they would have had one by one.

The list is a short form, not a second set of rules. Before anything needs more than it says, it is
written out (`write_out_template`): entries in the frame at the places they would have, expressions that
go on with the subscription and the value that is there, and effective values, without telling anybody.
That is so for a second value of a template for a property of the list, for a look at every property, and
for whoever asks for an entry, a frame or the expression of a property. A property that inherits, is coerced or says that it is about to change, a value that is not
valid, and a binding with a converter, a format or another mode never come into the list.

**A rule over a value of a template.** The rules for a state (pressed, focused) give the parts what the
template gave them for the normal one. Such a rule stands over the value of the list while it is on, as it
does over the entry of a frame. The list has one bit for each of its first 32 values that says so
(`TemplatePart::covered`): the value is not read, it goes on following the templated parent without
telling anybody, and it is told again when the rule goes (`tell_over_template`). A rule over a later value
has the list written out. The place of the values among the rules is that of a frame for the values of a
template. All parts of one step of a template that go an edge have the same order, so the edge keeps the
changes in that order (`Edge::of_template`), and the next part goes it as an element without a template.

**What else has a say in a property of the list.** A local value in a slot of the element covers the value.
An animation, a transition, a value that code sets (`set_current_value`) and a value of a style given by
code need an effective value of the property: that one takes the value of the list without an entry
(`promote_template_value`), and a look at the property meets the list where it would meet the frame of the
template (`Giver::List`). The rest of the list stays as it is, so a hover that starts three transitions
makes three effective values and no entry.

**Transitions.** The transitions of an element run again and again, each for its property. Their entries
stay in the store, in a frame of their own that counts as absent while none of them runs
(`property_store/transitions.rs`): local values keep their slots, and the element goes from state to state as
one without a frame. A run begins with the value of its entry over the base value, and ends with the base
value (`transition_begins`, `transition_ends`); every change of what gives the base value is told when it
comes, so neither asks for it again. A look at the property is left where a value that code set is under the
animation, while the styles of the element change, and where another animation of the property runs.

**Values that end.** Where no rule of the state and no frame gives a property any more, a look would
meet nothing: the value ends without one (`tell_lost_value`), also where the element loses its last rules and has no state
after it.

**Local values over a style.** A value set on the element itself lies in a slot of the element, over
what the state gives. When it is cleared, the value of the style returns without a look:
`clear_value` asks the state for the winner of that one property (`style_under_local`), takes the slot
away, and tells one change, from the local value to the winner's, with the priority of the winner
(`Under::Style`); two equal values are no change. That is what a look would find: with the slot gone,
only the state and the frames of the element can give the property, and the state has its winner at
hand. So there is no answer, and the look is made, where one of them says less than that: for a
property that inherits (its holders are counted) or is kept (the element made the value), where a frame
of the element gives the property too, and while the element gets its styles or goes from one state to
another.

**The first state in one step.** An element that asks for the rules another one like it asked for gets
them without the walk over the styles above it (`engine::known`): a table of the last answers has the
list of rules by what the element is (its class, its name, the classes of its template parent), its
themes and the styles above it. `RuleList::give` says at once what the list means for the element: no
rule is for its kind, none of the open ones could match below the elements that are above it, or a set.
Where it has no rules yet, the set, its state and what the state gives come in one step
(`apply_known_styles`, `ValueStore::begin_with`), without a styling pass and with the state from its own
classes and from what the activators of its open rules say. That is the answer of the pass where no rule
asks for a class of the templated parent or has animations. An element with styles of its own, with
frames, or with rules already takes the pass.

An element that is attached alone, as most children are, looks for the hosts with styles above it only
where the number of the scope does not answer for them.

What stands for the styles above an element differs between the two builds. A build for another language
has the numbers of the lists in the record of what is above the element. A program in Rust has the number
of the scope, which is given once for each chain of hosts with styles. Two scopes in which the same lists
speak to an element of a class have one answer: the first question in another scope compares the lists
(`known_by_lists`) and listens to those that had nothing for the class, so that a style that comes to one
of them ends the answer. A test holds the one step against the pass over random histories in both builds,
and a build with assertions compares the state each time.

**A setter is asked once.** A change says which setter of the new state gives the property its value, and
at which place among the rules it is told. A setter with a value of the element's own (a binding, a
template, a reference to a resource) is asked at that place, because asking it begins its source. What it
gave there is what is told (`Given`), without a second search for the same setter, as long as nothing
gave the element another state or a frame meanwhile.

Most of those setters give a new element its first value: nobody else has one for the property. Then the
setter is asked and its value told in one step (`tell_first`). The place of the entry follows from the
rule and the place of the setter in it, so no entry is searched for either (`StyleSet::own_entry`). The entry
of a source or a template takes one look at the entries that are there (`framed_rule_entry`): for the same one, for the
frame that the other sources of the rule have, and for its place among them. Making it runs nothing. The source begins,
and the template is built, when the entry is asked for its value, setter by setter.

Changes whose value comes from the state alone need nothing of the element, and are told one after the
other in the order of the edge, together with the first values. The general order, with a place for each
change, begins at the first one that needs more: a frame of the element, a binding that gives nothing yet,
or a value that was there before.

A source may give a value and end while it is asked. The value is told, and then the weaker one after it,
as where the frame of the style loses its only entry. The entry is not found again when the rule turns.

**A way that is known.** Which state an element comes to when its classes change, or when an activator of
one of its rules says something else, depends on its state, on the classes the rules ask for and on what
the activators say. A state remembers the ways elements took from it, up to 16, each with its edge
(`StyleState::turn`, `remember_turn`; the law is `StyleWays.lean`). The next element looks up neither the
state nor the edge. A rule that asks for the templated parent or has animations keeps the way of a look,
and so does an element with a frame of a style. Frames of the element (a binding, a value of a template)
and current values are asked about the edge at hand (`is_left_to_rules`): where no frame gives a property
that changes, and no current value would be changed by a look, the element goes as one that has nothing but
its rules. The first state and the last one, in one step, ask the same.

**Lists that change.** What is made of a list of styles is looked for when the list changes. A list that
nothing was made of since its last change has nothing to look for (`Known::touched`), so several styles that
come one after the other cost one search, and a style that comes to a list nobody asked, none. The table of
the last answers has for each list the places it is at (`Last::note`): what goes is found by them and not by
asking every place. All else there is of a list has one place in one table (`OfList`: its rules for each kind of element, the
joined lists it is in, the themes based on it, and the sets that know others by it), so it is found and taken out at once.

**The presence bits only grow where they can.** An element that comes to a state with all the properties
of the one before adds the bits of the new state to its own. They are made anew only where a property
loses its value.

**Changes nobody hears.** A change that is told goes to every class of the element and to every handler
of the property, and most of them look at the property only to find that it does not concern them. With
a binding of another language present, a change whose whole effect is known is not told at all
(`language_binding::settle`, asked by `FerroObject::raise_property_changed`): the element is measured,
arranged or drawn again as the property says, and that is all.

- *What is known.* For a property and a class of elements, the effects are the bits `MEASURE`,
  `ARRANGE` and `RENDER` that its handlers stated. They are known only where every handler of the
  property states its effect (`add_class_effect`), every class of the element has no handler of changes
  or states that it does not react to the property (`binding_reactions`; a test holds the statement
  against the handler), and the property neither inherits nor notifies. A class that reacts for some
  elements only states a question, one for all classes of an element: whether the size of a control is
  heard, for its bounds. A property keeps
  the answer for up to 32 classes (`settled_on_class`), and drops them when a handler comes, goes or
  states its effect.
- *What is asked for each element.* Whether somebody listens to that property of it (`Marks`: two
  marks for a property, one of 64 for the lower part of its number and one of 32 for the upper part;
  they may name a property nobody hears, never miss one that is heard), whether it has transitions, and
  whether the binding has to be told (`Hooks::hears`). One yes, and the change is told as ever.
- *Why it is right.* What the handlers would find is the same for all elements of a class, so asking
  them once is enough; whatever can differ from one element to the next is asked each time. The test
  `a_change_nobody_hears_has_its_effects_without_being_raised` (`language_binding_tests.rs`) compares
  both ways, and the laws in `formal/FerroLean/Src/FerroUIBase/LanguageBinding.lean` say that an answer
  has the effect of every handler and that a listener is never missed. Without the feature
  `language-binding`, as in a program in Rust, every change is told.

**Current values.** A value set by `SetCurrentValue` is replaced by a look only through a giver of its
property. The entry it was set over does not replace it, and neither does a weaker one: the element asks
of each frame and each rule that is on what the look would ask (`is_changed_by_a_look`), and takes the
shared edge where none of them changes the value (`looks_change_current_values`). A value that took over
from a current one stays as well, while its entry is the strongest that a look finds. The end of a look does not coerce the default over a
current value either (a deviation: the original does, and a dragged slider jumps back).

## 6. Per-element parts

What an element keeps besides its state is its `StyleExtra`: the entries it made for its own setters,
the activators of its open rules, a listener of its templated parent's classes, the triggers of
animated rules, and the values it looked up by key. A value that was found, and is the same for every
theme variant where it was found, is not looked up again when the element is attached to a tree again.

- **Activators of open rules** tell the element when their rule turns (`RuleTurned`); the element then
  computes its next state with the bits of all its activators.
- **Classes above the element** (`above.rs`): one activator for each element and rule, which looks at
  the elements above that could match; each element above listens to its classes once for all the
  activators below it, and tells them in the order they began to listen. Stopping is constant time:
  each activator keeps its place in the list, which is shortened when half is empty. Where many
  elements below one share a rule, the element above is asked once for all of them, as long as its
  classes stay what they were while they are told.
- **Class tests** of activators compare bits (`ClassMatch`, shared by a selector): one mask test instead
  of comparing names, with the name comparison kept where a class is named twice. The match keeps what
  the engine compiles of its names (`ClassNumbers`), and a selector gives the engine its element name
  once: the number of a class and a given name last for the life of the thread. A selector that names no class has
  no match at all (`class_match`). The numbers are found by the text of the name read as four words, and compared
  with them (`names.rs`); the few of more than 32 bytes are in a sorted list.
- **Looks of combined activators** (`and`, `or`, `not`, and those of container queries): a look at
  the element's state looks at each input once and takes its answer from those looks; an evaluation
  after it would read every input a second time and find the same.
- **Property tests** of activators (`[Property=value]`) compare the value the store lends
  (`FerroObject::with_value_untyped`, the codec's `with_value`) instead of a boxed copy: no allocation
  for each test.
- **What an activator says is kept** (`IStyleActivator::kept`). The next state of an element depends on what the
  activators of its open rules say. One that is told of every change of what it depends on, and has heard of
  none since it was asked, says the same again and is not asked: a property test of a styled property that
  does not inherit, with a value to compare with, and `and`, `or` and `not` of such tests. The others are asked
  each time (classes above the element, places among children, container queries, tests of direct and of
  inherited properties), as what they depend on may be there before they are told. All are asked while a change
  of a property is told that some selector asks about (`is_tested_property_told`), since the activator may be the last to
  hear of it, and after a change of metadata (`Runs::asked_at`), since nobody is told of another default value.
  A debug build asks each time and compares; the law is `StyleKept.lean`.
- **Changes of one class** (`ClassChange`): the classes tell their listeners which class was added or
  removed, with its bit where the element's rules ask for classes. A class activator, or an activator of
  classes above, whose names do not have the class keeps its answer without a look; a part whose rules
  do not ask for that class of its templated parent and have none open keeps its state. Both serve the
  original's engine as well, which runs everything through class activators.
- **Values looked up by key** (`ResourceEntry`): the element resolves a `DynamicResource` setter itself,
  with the lookup and the conversion of the expression it replaces, and keeps where the value was
  found, as the expression does. The element tells its store when its resources or theme variant
  change (`style_resources_changed`); no expression and no handler per setter. The setters hear it in the
  order in which they began to give their values, as expressions that begin to listen then
  (`ResourceEntry::began`; with a language binding a setter keeps the place of its first value). An element that inherits
  its theme variant is told of another one where it has such a value (`style_hears_resources`).
- **Values looked up by key, shared** (`engine/found.rs`, feature `language-binding`): elements with the
  same rules that find the same resources have the state of a set with those resources, where such a
  setter is a value like any other, without an entry or an effective value of the element. A change of
  the resources or of the theme variant is an edge between two such states. A state remembers what
  elements at a place found for a theme variant, until a resource changes, so that most look up nothing.
  A setter is looked up when it gives its property the value for the first time: what a stronger rule covers
  is not asked for, so nothing is made for it (`who_is_covered_is_not_asked`).
  A place is the element itself, where it may have resources, and the record of the hosts above it
  (`shared_lookups::Place`), so elements that are moved, made or removed change nothing for the others.
  A change is told in the order in which the setters first gave the element a value. That is the order of a
  look for an element whose classes did not turn since and that has no value over one of the setters; the
  others have the state of a set that knows the order (`History`), one for all that came the same way. The
  way another element found (`StyleState::turn`) is only noted where no setter gives its first value on it
  (`keeps_order`), so the first turn of an element may go the longer way, and the next ones do not. Rules
  that give one property a resource and a binding are not shared: which of them gives the value is known by
  the element alone.
- **What a setter found is kept as an expression keeps it**, in both forms above. An expression that gives
  its element a value keeps what it found until the element is told of a change of resources; one that
  gives nothing holds nothing, and looks when it is asked again. So:
  - when the rules of an element change, a setter that gave the value keeps it (`StyleState::kept_from`,
    `StyleExtra::with_found`), and one that gave none loses its place in the order and is asked anew
    (`without_told`). A rule that is taken away is off first, and the resources are told after;
  - an entry whose rule is off gives no value when a resource changes, though it stays in the store;
  - a value set over that of a rule (`set_current_value`) stays when another resource or rule changes, as
    long as the rule under it gives the same value (`give_instead`, `keep_givers`); the value under an
    animation counts as given;
  - where a look at every property follows, the look says when each setter gives its value; the order is
    not foretold (`reached`, `by_looks`), as a handler may have led the element to another state by then.
- **What happened to one element alone** is not shared. An element keeps its found values by itself from then
  on, for as long as it has rules (`keep_found_alone`), where somebody asks for the expression of a setter
  that names a resource, as who has it may update or end it, and where a value is set over that of a style
  (`set_current_value`) for a property that one of the rules of the element, on or off, gives a resource
  (`is_set_over`, and `has_set_over` where such rules come later): a look may give the property the value
  of a weaker setter then, which hears its resource from that moment.
- **The classes of the templated parent** (`ParentClasses`) are those of the control the rules came with. A
  part that is given to another control asks the former one for the rules it had, until they are applied
  anew, and the new one for those that come.
- **Animations of rules** (`RuleAnimations`): a trigger per animated rule, told whether the rule is on
  when the element gets its rules and when the rule turns. Where several are told together, those of
  styles that always hold come first, in the order of the document, then the others from the strongest
  rule to the weakest: which of two animations of one property gives the value, and from which value
  the other one starts, goes by that order. Animations that end with their rules end from the strongest
  to the weakest.

## 7. When a look is still made

`go_by_looks` does what the original does, a look at every property, where:

- the element has a frame of a style: a list of styles that rules cannot express (`OneByOne`, below);
- a setter was given another value since the set was made (a *stale* set);
- a current value or explicitly coerced value would change by a look (section 5).

A list is applied with frames, one for each style, where a style:

- has a setter of a direct property, a setter with a `Target`, or a setter of the classes property;
- has two setters for one property (the error is that of the frame);
- has a value that is not available when its rule is made;
- is inside a container query;
- or where code of a style changed a list while the rules were made.

An element below more than five style hosts is not applied with frames; its lists are only not kept in
`LAST`, and are found through the joined lists instead.

## 8. Held to the original

- **Both engines side by side** (`styling/differential_tests.rs`): random trees, styles and histories,
  with handlers that change the element while it is told; every told change (value, priority, order),
  what handlers read, and every value after each step are compared. 400 histories run with the tests;
  `FERROUI_STYLE_SEEDS=1..3000` runs more. Of 3,000, four differ in the order of notifications (never in
  values): one subject that feeds two setters is subscribed in another order, and two rules turned by one
  change of classes are told in another order. They are open.
- **The two ways to values looked up by key** (the same tests, `Resources::ByElement` and
  `Resources::Shared`, feature `language-binding`): the same random histories with resources that are added,
  removed and changed at every level of the tree. 400 histories run with the tests. Of 3,000, sixteen
  differ, nearly all where a value was set over that of the strongest of several rules (`set_current_value`)
  and the engine of the original takes a weaker rule at the next look. They are open. A history whose
  value never settles, in any engine, ends after 1,000 told changes of one step.
- **The list of a template against its entries** (the same tests, `Templates::Entries` and
  `Templates::List`): the same random histories on parts whose template gives them values and template
  bindings, once as entries and expressions, once as the list. An entry before the list that follows the
  same property of the templated parent is told in its turn: the list is written out as entries then.
  Of 1,200 histories none differs. `FERROUI_STYLE_TEMPLATES=entries` or `list`
  with a `FERROUI_STYLE_SEED` runs one of the two.
- **Specification vectors** (`formal/style_vectors.txt`, `formal/style_handler_vectors.txt`, run by
  `styling/spec_tests.rs`): cases written down from the original, replayed on both engines.
- **Lean laws**: `formal/FerroLean/Src/FerroUIBase/Style*.lean` (the sets, states, edges, telling, the
  order of batches and places, handlers, current values, rules that ask for classes above, values looked
  up by key, animations of rules, changes of one class, lists by what making them read, the list of what a
  template gives a part, transitions that stay), registered with the lines they cover and pinned by source contracts
  (`formal/contracts.json`); `python3 formal/tools/verify.py`.
- **Deviations** are rows of `docs/porting/DEVIATIONS.md` (sections Styling and Property system).

## 9. Optimizations and what they measured

Instructions for one element or operation, the engine of the original against this one, in the same
build (`scripts/perf/style-engine.py`, 190 cases on real controls of three themes).

| Optimization | Case | Original | Now | Factor |
|---|---|---:|---:|---|
| Shared states and edges | select the next item of a list | 81,914 | 34,773 | 2.4x faster |
| Shared states and edges | pointer over a button | 64,351 | 43,217 | 1.5x faster |
| Shared states and edges | 100 rules of one type, attach | 326,505 | 4,803 | 68x faster |
| Animated styles as rules | a style with an animation | 49,731 | 25,833 | 1.9x faster |
| Class above: one activator, one listener | descendant of a class, 50 levels | 98,800 | 51,984 | 1.9x faster |
| Class above, has-rules without activators | descendant of a class, 10 levels | 28,034 | 18,251 | 1.5x faster |
| Class bits in activators; current values kept | focus the next text box (before the next row) | 83,176 | 79,767 | 1.04x faster |
| Listeners told which class changed: this engine before and after (the original's engine gains 12%, 82,815 to 72,937) | focus the next text box | 79,818 | 76,797 | 1.04x faster |
| Property values lent to selectors, not boxed (both engines) | focus the next text box | 71,072 | 66,512 | 1.1x faster |
| Property values lent to selectors, not boxed (both engines) | a property selector, changed | 5,690 | 4,138 | 1.4x faster |
| One invalidation handler per visual, a token per brush (both engines) | pointer over a button | 55,794 | 36,874 | 1.5x faster |
| One invalidation handler per visual, a token per brush (both engines) | select the next item | 76,063 | 30,071 | 2.5x faster |
| One invalidation handler per visual, a token per brush (both engines) | focus the next text box | 64,228 | 60,103 | 1.1x faster |
| Combined activators look at each input once: this engine before and after | focus the next text box | 60,103 | 55,776 | 1.08x faster |
| The order of a template part's changes without allocations: this engine before and after | select the next item | 30,142 | 27,388 | 1.1x faster |
| Values that end, and values told where they stand, without a look: this engine before and after | select the next item | 27,389 | 26,040 | 1.05x faster |
| Selectors keep the numbers of their classes and give their name once: this engine before and after | the first window, Fluent | 24,733,636 | 24,124,810 | 1.03x faster |
| Lists of rules kept by what making them read: this engine before and after | the first window, Fluent | 24,124,810 | 23,914,079 | 1.01x faster |
| What an activator says kept until it hears of a change: this engine before and after | focus the next text box | 38,328 | 34,840 | 1.1x faster |
| Values looked up by key kept by the element | four values looked up by key | 26,555 | 22,045 | 1.2x faster |
| Values looked up by key kept by the element | one changed under 1,000 elements | 3,562 | 2,972 | 1.2x faster |
| Rules resolved once per styling | nth-child, attach | 20,526 | 14,748 | 1.4x faster |
| Theme setters without the place of the declaration | the first window, Fluent: this engine before and after (the original's engine gains as much) | 28,010,208 | 24,828,588 | 1.13x faster |

**Outside the engine.** A style change sets values, and what a value change costs counts as much:

- A visual subscribes to the invalidation of the brushes, pens, transforms, geometries and effects of
  its render-affecting properties. It puts one handler, made once, in the list of the media object and
  keeps the token; a change of brush moves a token, with no closure, disposable or subscription made and
  freed for each value (`Visual::follow_value`, `media::invalidation_list`). The
  new engine on its own, before and after: pointer over 43,202 to 36,874, select 34,785 to 30,071,
  focus 66,512 to 60,103 instructions; allocations of pointer over 28 to 16 blocks.
- A property selector compares the value the store lends (section 6).
- A change nobody hears has its effects at once, and a cleared local value returns to the style without a
  look (section 5). The class of an element is found in its list by comparing text, without making a
  text to compare with (`Classes::take`). Measured through .NET, where the call and the class name are
  part of the time (`bindings/dotnet/benchmarks/FerroUI.Avalonia.Budgets`, 22 December 2026,
  nanoseconds for one element, before and after):

  | Operation | Before | After | Factor |
  |---|---:|---:|---|
  | a class that turns three values on or off | 242 | 206 | 1.17x faster |
  | a class removed | 250 | 228 | 1.10x faster |
  | a class added | 234 | 210 | 1.11x faster |
  | a local value over a style | 54 | 40 | 1.35x faster |
  | a local value cleared | 107 | 40 | 2.7x faster |

- Compiled markup made a box for each value it cast to an untyped one and took the value out at once
  (`ValueTypes::untyped_contents` gives it without the box), built the stack of parents for every
  deferred value though few ask for it, and made the namespaces of a document again for each of its
  contexts. Without that a first window takes, before and after: Fluent 23,990,395 to 22,694,175
  instructions (1.06x faster), Simple 13,806,864 to 13,239,707 (1.04x), WinUI 30,372,777 to
  28,777,609 (1.06x). The original's engine gains as much.

Smaller steps, each measured: a value frame holds a single entry without a vector (both engines), the
presence bits of an edge kept once, one presence build per state change, checks of animations and
activators by flags of the set, constant-time stopping of activators above, the look skipped where a
single frame's rank decides.

**All cases, 24 December 2026, at `cdacf9cb7b`.** Of 186 cases 149 are faster than with the engine of the original, 26 the same and 11 slower, by instructions; by time 157, 17 and 10 of 184. In the
morning of that day it was 128, 33 and 25. What came between (not measured one by one): one step from an element to the ready state of its rules, which only
builds with the language binding had, a setter that finds its property without a search and tells a first value in one step, and a frame of a rule that lists no entries. By instructions:

| Case | Original | Now | Factor |
|---|---:|---:|---|
| 10,000 rules of one type, attach | 28,517,469 | 2,406 | 11,853x faster |
| 100 rules of one type, attach | 289,036 | 1,852 | 156x faster |
| Descendant at 50 levels, no match | 15,125 | 4,295 | 3.5x faster |
| Two values by a type, attach | 5,891 | 1,781 | 3.3x faster |
| Two values by a type, taken away | 5,370 | 1,631 | 3.3x faster |
| Select 1,000 items | 37,742 | 11,365 | 3.3x faster |
| Select the next item of a list | 68,936 | 25,129 | 2.7x faster |
| An element no rule matches | 928 | 402 | 2.3x faster |
| A value by a brush | 3,645 | 1,705 | 2.1x faster |
| Descendant of a class, 50 levels | 74,948 | 40,110 | 1.9x faster |
| Pointer over an item of a list | 42,431 | 25,285 | 1.7x faster |
| A style with an animation | 36,943 | 21,805 | 1.7x faster |
| Pointer over a button | 50,107 | 31,708 | 1.6x faster |
| A value by a template, by a binding | 5,328, 6,234 | 3,765, 4,969 | 1.4x, 1.3x faster |
| Press a button | 50,882 | 41,623 | 1.2x faster |
| Focus the next text box | 55,845 | 49,016 | 1.1x faster |
| The first window, Fluent | 18,108,272 | 18,935,010 | 0.96x |
| The first window, WinUI | 23,308,561 | 24,665,073 | 0.95x slower |
| A popup, opened and closed | 22,092 | 26,629 | 0.83x slower |
| A text box taken away | 123,072 | 154,696 | 0.80x slower |
| A local value over a style | 552 | 763 | 0.72x slower |
| A class nobody asks for, on an element without a rule | 1,256 | 2,184 | 0.58x slower |

**Still slower than the original**, all of them: a class nobody asks for on an element without a rule (0.58x, 928 instructions more) and on one with rules (0.95x), a local value over a style (0.72x), a
text box taken away (0.80x) and pages of WinUI and Simple taken away (0.83x, 0.93x), a popup (0.83x), a theme of 1,000 rules at the start (0.94x), the first window of WinUI (0.95x), and a style added to or taken
from a panel beside (10 instead of 9 instructions, 22 instead of 8).

## 10. Where the time goes, and what comes next

Measured with exact instruction counts (`callgrind`, section 3 of
[style-performance.md](style-performance.md)), focusing the next text box:

| Share | What |
|---:|---|
| 32% | the parts of the template restyled one by one when the control's classes change |
| 22% | looks at single properties in the parts (now partly told by rank, section 5) |
| 10% | the activators of an element read again for each change (most keep what they say since, section 6) |
| 17% | making values and telling them |

Across operations, by the module of the code (callgrind, the new engine; the generic Rust operations are
the reference counts, cell borrows, hash lookups and copies that all modules make):

| Share | Focus | Pointer over | Select next | Attach a page | First window |
|---|---:|---:|---:|---:|---:|
| Style engine | 9% | 12% | 10% | 1% | 3% |
| Selectors, activators, classes | 9% | 1% | 1% | 1% | 2% |
| Property store | 6% | 8% | 8% | 8% | 4% |
| Property change notification | 3% | 3% | 4% | 7% | 5% |
| Bindings, templates, values looked up by key | 0% | 1% | 0% | 5% | 8% |
| Allocation | 9% | 9% | 10% | 17% | 22% |
| Generic Rust operations | 29% | 34% | 33% | 25% | 27% |
| Lines inlined into the above | 33% | 31% | 30% | 30% | 27% |

The engine itself is a small part of every operation now. The largest cost of the system is how
objects and values are held: an allocation for each value, entry and frame, reference counts, cell
borrows and hash lookups, spread over all modules.

What comes next, each keeping the same values and notifications:

1. **One state machine per template**: the control computes one edge for all the parts of its template.
   Measured before it was begun: it would save finding the state of each part, 2 to 5% of an operation,
   while telling the values takes 41 to 61% and stays. It waits behind the items below.
2. **Change routes per class**: what a change of a property does at a class (invalidation, handlers,
   inheritance, transitions) as one precomputed route instead of a walk through each class.
3. **Themes and templates built ahead of time** for the first window: the parts of a template, their
   states and bindings prepared once per template and theme, and each instance made from that image. On
   a first window the engine makes every rule list for the first time: 15% of its instructions go to
   making them (about 7,600 for each list joined), most of it compiling selectors for each kind of
   element; the original's engine has no such step and matches each element instead.
4. **Values in tables of the element**: the values of an element in one compact table allocated once,
   small values inline, instead of an object with a reference count for each value.
