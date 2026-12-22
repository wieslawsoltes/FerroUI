"""What `avalonia_leaves.py` takes for a leaf, and what it does not."""
import collections, unittest, unittest.mock

import avalonia_leaves


def reads_only(**bodies: str) -> bool:
    """Whether the member `asked` only reads, in a class with these members."""
    members = collections.defaultdict(list, {("Sample", name): [body] for name, body in bodies.items()})
    with unittest.mock.patch.object(avalonia_leaves, "members", lambda crate: members):
        return avalonia_leaves.reads_only("ferroui_base", "Sample", "asked")


class Leaves(unittest.TestCase):
    def test_what_only_reads(self):
        for body in ("self.is_open.get()", "self.state.can_copy.get()", "self.get_value(Self::width_property())", "!self.is_open.get() && self.count.get() > 0",
                     "self.owner.borrow().is_some()", "*self.size.borrow()", "self.kind", "self.mode.get() == Mode::Open"):
            self.assertTrue(reads_only(asked=body), body)

    def test_what_may_do_more(self):
        for body in ("self.compute()", "self.layout(1.0)", "self.items.borrow().len()", "let x = self.x.get(); x", "self.x.set(1)", "other.x.get()", "Self::max(self.x.get(), 0.0)",
                     "match self.x.get() { _ => 1 }", "self.get_value(Other::width_property())", "crate::refuse!(State)"):
            self.assertFalse(reads_only(asked=body), body)

    def test_another_member_counts_by_what_it_does(self):
        self.assertTrue(reads_only(asked="self.is_open() && !self.is_busy()", is_open="self.open.get()", is_busy="self.busy.get()"))
        self.assertFalse(reads_only(asked="self.is_open()", is_open="self.measure()"))
        self.assertFalse(reads_only(asked="self.other()", other="self.asked()"))

    def test_the_form_of_a_function(self):
        read = "shim::run(|| { let out = unsafe { shim::out(out) }?; let receiver = shim::object::<::ferroui_controls::MenuBase>(object)?; let result = ::ferroui_controls::MenuBase::is_open(&receiver); out.set(%s); Ok(()) })"
        self.assertEqual(avalonia_leaves.leaf_of(read % "result"), ("ferroui_controls", "MenuBase", "is_open"))
        self.assertIsNone(avalonia_leaves.leaf_of(read % "shim::handle(&result)?"))
        self.assertIsNone(avalonia_leaves.leaf_of((read % "result").replace("(&receiver)", "(&receiver, value)")))

    def test_the_list_has_readers_only(self):
        known = avalonia_leaves.leaves()
        self.assertIn("ferro_input_element_is_focused", known)
        self.assertNotIn("ferro_styled_element_apply_styling", known)
        self.assertFalse([name for name in known if name.endswith(("_new", "_to_string", "_parse"))])


if __name__ == "__main__":
    unittest.main()
