# Styles that are fast

How to write styles, themes and controls that the style engine runs fastest, and how to measure and
change the engine without losing what it has. How the engine works is in
[style-engine.md](style-engine.md).

## 1. Writing styles and themes

The engine is fastest where elements can share: elements of a kind with the same rules share one
state, and a change of classes is one edge for all of them. What breaks sharing costs per element.

| Write | Cost | Instead, where it fits |
|---|---|---|
| Selectors of a type, a class, a name, a pseudo-class, a part of a template (`/template/`) | shared: a mask test, decided once for a kind of element | |
| A plain value in a setter (a number, a brush, an enum) | shared: elements read it from the state | |
| `.dark TextBlock`, `Border.card > TextBlock` | one small activator for each element | |
| `:nth-child`, `[Property=value]`, container queries, `:not(...)` and `:is(...)` around those | an activator for each element and rule, read again when the element's rules turn; `[Property=value]` of a property that is neither direct nor inherited keeps its answer until the property changes | a class the control sets itself, where the control knows the state |
| `{Binding}` or a template in a setter | an entry and an effective value for each element, one frame for all of a rule | a plain value, or a binding at the element itself where only it needs one |
| `{DynamicResource}` in a setter | a small entry for each element, looked up again on a change of resources or theme variant | `{StaticResource}` where the value does not change at run time |
| Changing `Setter.Value` after the style is in use | the elements that have the style look at every property | a new style, or a class that turns another rule on |
| A setter of a direct property, a setter with `Target`, two setters of one property in a style | the whole list of the element is applied with a frame for each style | a styled property; one setter |
| More than 128 distinct class names that selectors name | classes past the 128th are tested by number, not by bit | fewer, reused class names |

Animations in styles are rules like the others: they do not cost the element its shared state.

`SetCurrentValue` on a property that a style also gives makes that element take a look when its rules
turn; on a property no style gives (a caret position, a scroll offset), it costs nothing.

Setting a local value over a plain value of a style and clearing it again are both cheap: the value of
the style returns without a look (2.7x faster than with one). The look stays for a property that
inherits, for a binding or a template in the setter, and where a template binding gives the property too.

## 2. Writing controls

- Set pseudo-classes and classes only when they change: setting one that is already there is free, but
  each real change of a class an element's rules ask for is a change of state.
- A control template whose parts bind to the control (`TemplateBinding`) gives each part a frame. A
  style rule that is stronger than such a binding (a trigger, `:pointerover`) is told directly; a rule of
  the same rank is not. Bind a part's property in the template or style it in the theme, not both at the
  same rank.
- In the controls of FerroUI, a class that overrides `on_property_changed` states what it reacts to, and
  a handler of a property that only asks for a measure, an arrangement or a drawing is added with that
  effect (`add_class_effect`). In a program with a binding of another language, a change that has only
  such effects, on an element nobody listens to, is not told at all
  ([style-engine.md](style-engine.md), section 5). One handler without the statement has every change of
  the property told on all elements of its class.
- A listener on one property of an element makes only that property of it heard. One for every property,
  or a transition, makes all of them heard: do not leave one on many elements.
- Handlers of property changes that change classes or styles of the same element while it is told are
  supported, at the cost of the rest of that change being told by a look.
- A class that overrides a member of `StyledElementImpl` does so inside `ferro_overrides!` (or
  `ferro_impl_classes!`): only then is it known which members it overrides. A plain `impl` makes every
  element of the class, and of all classes made from it, count as one that passes changed resources on by
  itself, and a change of a resource goes to each of them.
- A brush, pen, transform, geometry or effect that can change makes each visual that shows it listen to
  it (one token per property; the handler is made once per visual). An immutable brush has nothing to
  listen to: use one for values that never change.

## 3. Measuring

**The benchmark of the engine** runs both engines case by case and gives the instructions for one
element or operation, the time, and what the new engine allocates:

```sh
python3 scripts/perf/style-engine.py --markdown                 # all cases
python3 scripts/perf/style-engine.py --markdown --only 'focus;value: by'   # parts of names
python3 scripts/perf/style-engine.py --check                    # against the counts kept
```

Cases are in `tests/FerroUI.StyleBenchmarks/` (`elements.rs`, `states.rs`, `values.rs`, `selectors.rs`,
`themes.rs`, `start.rs`) and in `src/FerroUI.Base/styling/bench_tests.rs`. A case is a
`Case::new(count, prepare, run)`: only `run` is measured.

**Why an element takes a look**: `FERROUI_STYLE_WHY=1 cargo run -p ferroui-style-benchmarks
--profile fast-release` prints, for the templates of common controls, how many elements went by an
edge and how many by a look, and why.

**Exact instruction counts by function** (Linux, also WSL 2): build the benchmark with line tables and
run one case under callgrind, collecting only the measured operations:

```sh
CARGO_PROFILE_FAST_RELEASE_DEBUG=line-tables-only cargo build --profile fast-release -p ferroui-style-benchmarks
FERROUI_STYLE_ENGINE=new FERROUI_STYLE_BENCH="focus: the next text box" FERROUI_STYLE_BENCH_MS=1 FERROUI_STYLE_BENCH_ROUNDS=3 \
  valgrind --tool=callgrind --toggle-collect='*run_measured*' --callgrind-out-file=new.out \
  target/fast-release/ferroui-style-benchmarks
callgrind_annotate new.out | rustfilt            # self cost by function
callgrind_annotate --inclusive=yes new.out | rustfilt
```

**Through .NET**: `bindings/dotnet/benchmarks/FerroUI.Avalonia.Budgets/run.sh <library> micro --only
'class:'` times the same operations with the call from .NET, and `budgets` counts the calls and bytes.
These are the figures of `FerroUI.DotNet`, and the feature `language-binding` is on there.

Run the counts by function with `FERROUI_STYLE_ENGINE=old` and compare function by function: that shows exactly
where one engine spends more than the other. `rustfilt` (`cargo install rustfilt`) demangles the names.

## 4. Changing the engine

Every change of the engine keeps the values and notifications of the original, or names where it does
not:

1. **Both engines side by side**: `cargo test -p ferroui-base --lib --features language-binding
   styling::differential_tests` (400 histories), and before a pull request
   `FERROUI_STYLE_SEEDS=1..3000` (more). A new difference is a bug, or a deviation (step 4).
2. **Specification vectors**: `styling::spec_tests` replays `formal/style_vectors.txt` and
   `formal/style_handler_vectors.txt` on both engines; a case of the original that matters is added there.
3. **A Lean law** for what the change relies on, in `formal/FerroLean/Src/FerroUIBase/Style*.lean`,
   registered in `formal/FerroLean/Registry/` with the lines it covers, and a source contract in
   `formal/contracts.json` that pins the code; `python3 formal/tools/verify.py`.
4. **A deviation** where the behavior differs on purpose: a row of `docs/porting/DEVIATIONS.md`.
5. **The benchmark** before and after, as a table with a factor column; a case for what the change is
   about, if there is none.
6. **This documentation**: [style-engine.md](style-engine.md), sections 9 and 10.
