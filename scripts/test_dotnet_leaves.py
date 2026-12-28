"""What `dotnet_leaves.py` takes for a leaf, and what it does not."""
import collections, json, re, unittest, unittest.mock

import dotnet_leaves


def reads_only(**bodies: str) -> bool:
    """Whether the member `asked` only reads, in a class with these members."""
    members = collections.defaultdict(list, {("Sample", name): [body] for name, body in bodies.items()})
    with unittest.mock.patch.object(dotnet_leaves, "members", lambda crate: members):
        return dotnet_leaves.reads_only("ferroui_base", "Sample", "asked")


def reckons(source: str) -> str:
    """What `asked` of the value `Sample` reaches that is no reckoning, in a source with these functions."""
    of_types, of_files = collections.defaultdict(list), collections.defaultdict(list)
    for one in dotnet_leaves.functions(source, "sample.rs"):
        (of_types[one.owner, one.name] if one.owner else of_files[one.file, one.name]).append(one)
    with unittest.mock.patch.object(dotnet_leaves, "values", lambda crate: (of_types, of_files, {"Sample", "Other"})):
        return dotnet_leaves.reckons("ferroui_base", "Sample", "asked")


def reached(name: str, **sources: str) -> dict:
    """What a leaf reaches that it may not, in a library with these sources."""
    all_of = {file: dotnet_leaves.functions(source + " fn leaf() {}", file) for file, source in sources.items()}
    function = next(one for of_file in all_of.values() for one in of_file if one.name == name)
    taken = {file: {} for file in sources} | {"first": {"other": "second", "Held": "second"}}
    return dotnet_leaves.reached(function, all_of, taken, dotnet_leaves.with_objects(sources, all_of, taken))


class Leaves(unittest.TestCase):
    def test_what_only_reads(self):
        for body in ("self.is_open.get()", "self.state.can_copy.get()", "self.get_value(Self::width_property())", "!self.is_open.get() && self.count.get() > 0",
                     "self.owner.borrow().is_some()", "*self.size.borrow()", "self.kind", "self.mode.get() == Mode::Open"):
            self.assertTrue(reads_only(asked=body), body)

    def test_what_may_do_more(self):
        for body in ("self.compute()", "self.layout(1.0)", "self.items.borrow().len()", "let x = self.x.get(); x", "self.x.set(1)", "other.x.get()", "Self::max(self.x.get(), 0.0)",
                     "match self.x.get() { _ => 1 }", "self.get_value(Other::width_property())", "crate::refuse!(State)", "self.variant == self.other", "self.key.get() != self.other"):
            self.assertFalse(reads_only(asked=body), body)

    def test_another_member_counts_by_what_it_does(self):
        self.assertTrue(reads_only(asked="self.is_open() && !self.is_busy()", is_open="self.open.get()", is_busy="self.busy.get()"))
        self.assertFalse(reads_only(asked="self.is_open()", is_open="self.measure()"))
        self.assertFalse(reads_only(asked="self.other()", other="self.asked()"))

    def test_the_form_of_a_function(self):
        read = "shim::run(|| { let out = unsafe { shim::out(out) }?; let receiver = shim::object::<::ferroui_controls::MenuBase>(object)?; let result = ::ferroui_controls::MenuBase::is_open(&receiver); out.set(%s); Ok(()) })"
        self.assertEqual(dotnet_leaves.leaf_of(read % "result"), ("ferroui_controls", "MenuBase", "is_open"))
        self.assertIsNone(dotnet_leaves.leaf_of(read % "shim::handle(&result)?"))
        self.assertIsNone(dotnet_leaves.leaf_of((read % "result").replace("(&receiver)", "(&receiver, value)")))

    def test_what_reckons(self):
        for body in ("self.x.max(1.0) + self.y", "Self::half(self.x)", "half(self.x)", "Other::new(self.x).y()", "if self.x > 0.0 { self.x.sqrt() } else { 0.0 }"):
            self.assertEqual(reckons("impl Sample { fn asked(&self) -> f64 { %s } fn half(x: f64) -> f64 { x / 2.0 } } fn half(x: f64) -> f64 { x / 2.0 }"
                                     " impl Other { fn new(x: f64) -> Self { Self(x) } fn y(self) -> f64 { self.0 } }" % body), "", body)

    def test_what_is_more_than_reckoning(self):
        for body in ("COUNT.with(|count| count.get())", "TABLE.lock().len()", "NEXT.fetch_add(1)", "Dispatcher::current().run_jobs()", "(self.function)(self.x)", "other(self.x)", "far(self.x)",
                     "format!(\"{}\", self.x).len()", "static NEXT: Cell<i32> = Cell::new(1); NEXT.get()", "if self.x < 0.0 { refuse!(Range, 0.0, \"negative\") } else { self.x }"):
            self.assertNotEqual(reckons("impl Sample { fn asked(&self) -> f64 { %s } } fn far(x: f64) -> f64 { HANDLERS.with(|all| all.len()) }" % body), "", body)

    def test_a_function_without_an_answer_is_none(self):
        # It takes a number and runs all that waits for a frame.
        self.assertIsNone(dotnet_leaves.asked_of("shim::run(|| { ::ferroui_base::Clock::tick(shim::index(count)?); Ok(()) })"))
        self.assertIsNone(dotnet_leaves.asked_of("shim::run(|| { let out = unsafe { shim::out(out) }?; out.set(::ferroui_base::Clock::of(&*shim::object::<::ferroui_base::Visual>(this)?)); Ok(()) })"))
        self.assertEqual(dotnet_leaves.asked_of("shim::run(|| { let out = unsafe { shim::out(out) }?; let result = ::ferroui_base::Color::blend(shim::value(a)?, b); out.set(result); Ok(()) })"),
                         ("ferroui_base", "Color", "blend"))

    def test_the_way_to_what_calls_dotnet(self):
        leaf = "pub extern fn asked(object: &Item) -> i32 { let _leaf = leaf(); %s }"
        self.assertEqual(reached("asked", first=leaf % "object.borrow().len() as i32"), {})
        self.assertEqual(reached("asked", first=leaf % "other(object)", second="fn other(object: &Item) -> i32 { third(object) } fn third(object: &Item) -> i32 { callbacks().map_or(0, |calls| 1) }"),
                         {"callbacks": "asked > other > third"})
        self.assertEqual(reached("asked", first=leaf % "for_call(CALLS.get()).map_or(0, |calls| (calls.count)(1))"), {"for_call": "asked", "a function it was given": "asked"})
        self.assertEqual(reached("asked", first=leaf % "object.items().count()"), {".items": "asked"})
        self.assertEqual(reached("asked", first=leaf % "(0..Row::rows(object)).len() as i32"), {"Row::rows": "asked"})
        self.assertEqual(reached("asked", first=leaf % "object.items()", second="impl Item { fn items(&self) -> i32 { changes::take() } }"), {"changes::take": "asked > items"})

    def test_a_name_that_is_passed_on_is_followed(self):
        leaf = "pub extern fn asked(object: &Item) -> i32 { let _leaf = leaf(); %s }"
        for passes in ("object.get().map_or(0, other)", "object.iter().map(other).last()", "third(object, other)"):
            self.assertEqual(reached("asked", first=(leaf % passes) + " fn third(object: &Item) -> i32 { 0 }", second="fn other(object: &Item) -> i32 { callbacks().map_or(0, |calls| 1) }"),
                             {"callbacks": "asked > other"}, passes)
        # What a function has itself is no function.
        for passes in ("let other = 1; third(object, other)", "object.iter().map(|other| third(object, other)).last()"):
            self.assertEqual(reached("asked", first=(leaf % passes) + " fn third(object: &Item, at: i32) -> i32 { at }", second="fn other(object: &Item) -> i32 { changes::take() }"), {}, passes)

    def test_what_dotnet_may_have_to_compare(self):
        leaf = "pub extern fn asked(object: &Item) -> i32 { let _leaf = leaf(); %s }"
        what = "what may be compared by .NET: "
        for compares in ("a == b", "*a != *b", "ALL.with(|all| all.borrow().contains(a))", "a.eq(b)", "ALL.with(|all| all.borrow().iter().position(|one| one == a))"):
            source = (leaf % "find(object.get(), object.get())") + f" static ALL: RefCell<Vec<ThemeVariant>> = RefCell::new(vec![]); fn find(a: &ThemeVariant, b: &ThemeVariant) -> i32 {{ {compares} }}"
            self.assertEqual(reached("asked", first=source), {what + compares: "asked > find"}, compares)
        # By what a type has in it, a static and what a function returns, also those of another source.
        second = "pub struct Held { key: Option<ResourceKey> } pub(crate) fn other(at: i32) -> Option<Held> { None }"
        for have in ("let a: Option<&Held> = None; a == object.get()", "other(1) == object.get()"):
            self.assertEqual(list(reached("asked", first=leaf % have, second=second)), [f"{what}let _leaf = leaf(); {have}"], have)
        # A type that has .NET compare it, and numbers.
        of_net = "struct Key { hash: i32 } impl PartialEq for Key { fn eq(&self, other: &Self) -> bool { for_call(CALLS.get()).is_some() } } fn find(a: &Key, b: &Key) -> bool { a == b }"
        self.assertEqual(reached("asked", first=(leaf % "i32::from(find(object.get(), object.get()))") + of_net), {what + "a == b": "asked > find"})
        for compares in ("object.count.get() == 1", "let a: Option<&ThemeVariant> = object.get(); i32::from(a.is_some())", "object.get().map_or(0, |a: &ThemeVariant| i32::from(a.count <= 1 && a.count >= 0))"):
            self.assertEqual(reached("asked", first=leaf % compares), {}, compares)

    def test_a_table_is_asked_for_a_call_only(self):
        self.assertEqual(dotnet_leaves.unread({"first": dotnet_leaves.functions("fn a() { for_call(CALLS.get()); }", "first")}), [])
        self.assertEqual(len(dotnet_leaves.unread({"first": dotnet_leaves.functions("fn a() { CALLS.get(); } fn b() { CALLBACKS.with(Cell::get); }", "first")})), 2)

    def test_what_stands_in_a_source_and_is_none(self):
        found = dotnet_leaves.functions('impl Sample { /* fn no() { */ fn one(&self) { let x = "}"; } } mod tests { fn no() {} } // fn no() {}\nfn two() { if a { b } }')
        self.assertEqual([(one.owner, one.name) for one in found], [("Sample", "one"), ("", "two")])

    def test_the_leaves_of_the_binding_call_nobody(self):
        self.assertEqual(dotnet_leaves.wrong(), [])

    def test_what_is_marked_is_a_leaf(self):
        # The generated files .NET calls through have the mark where the source has it, and nowhere else.
        known = set(json.loads(dotnet_leaves.FILE.read_text())["leaves"]) | {f"ferro_{name}" for name in json.loads(dotnet_leaves.BRIDGE.read_text())["leaves"]}
        marked = re.compile(r"SuppressGCTransition\]\s+internal static extern \S+ (\w+)\(|EntryPoint = \"(\w+)\"\)\]\s+\[SuppressGCTransition\]")
        for path in sorted((dotnet_leaves.ROOT / "bindings/dotnet/src").glob("*/Generated/Ferro*.g.cs")):
            with self.subTest(path.parent.parent.name + "/" + path.name):
                self.assertEqual(sorted({one[1] or one[2] for one in marked.finditer(path.read_text())} - known), [])

    def test_the_list_has_readers_only(self):
        known = dotnet_leaves.leaves()
        for name in ("ferro_input_element_is_focused", "ferro_avalonia_back_ease_in_out_ease", "ferro_avalonia_pointer_id", "ferro_avalonia_tree_find"):
            self.assertIn(name, known)
        for name in ("ferro_styled_element_apply_styling", "ferro_avalonia_ferro_headless_platform_force_render_timer_tick", "ferro_avalonia_provider_owner",
                     "ferro_platform_manager_set_designer_scaling_factor"):
            self.assertNotIn(name, known)
        self.assertFalse([name for name in known if name.endswith(("_to_string", "_parse", "_raise", "_show", "_invalidate"))])


if __name__ == "__main__":
    unittest.main()
