"""Tests of scripts/dotnet_unanswered.py: python3 -m unittest scripts/test_dotnet_unanswered.py"""

import json
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import dotnet_unanswered as unanswered  # noqa: E402

OFFICIAL = """
namespace A
{
    // { a brace in a comment, and one in a text: "{"
    [Some("{", typeof(int[]))]
    public class Shape : Base, IShape<int>
    {
        private readonly List<int> _all = new();
        public static readonly Shape Empty = new Shape(1, 2);
        static Shape() { Register(); }
        public Shape(int one, int two) { _one = one; }
        public string? Name { get; set; }
        public int Size => _all.Count;
        public int Width { get => _width; set => SetAndRaise(WidthProperty, ref _width, value); }
        public int Plain { get { return _plain; } set { _plain = value; } }
        public string? Label { get => Name; set => Name = value; }
        public virtual void OnSeen() { }
        public virtual void OnShown(object by) { Raise(by); }
        public T Find<T>(string name, Func<int, T> make = null) where T : class, new() => make(1);
        public bool TryGet(string name, out int value) { value = 0; return false; }
        public int this[int index] { get { return _all[index]; } set { } }
        public class Part { public int Count() { return 1; } }
        public static bool operator !=(Shape one, Shape two) => !(one == two);
        public static bool operator ==(Shape one, Shape two) { return Equals(one, two); }
        public static Shape Last => null;
        public Shape(string name) : this(1, 2) { }
        protected override void OnKey(object e) { base.OnKey(e); Focus(); }
        public event EventHandler<Args<int>>? Opened;
        public event EventHandler? Never;
        public event EventHandler? Pressed { add => AddHandler(PressedEvent, value); remove => RemoveHandler(PressedEvent, value); }
        private void Open() { Opened?.Invoke(this, new Args<int>(1)); }
    }

    public record struct Place(int X, double Y = 1);
}
"""


def types(text):
    return {one.name: one for one in unanswered.types_of(unanswered.plain(text), text) if isinstance(one, unanswered.Type)}


def verdicts(members, name="Shape", text=None):
    """What is said of the members of a class that is written instead of the official one."""
    text = f"namespace A {{ public partial class {name} {{ {members} }} }}"
    own = types(text)[f"A.{name}"]
    found = {}
    for member in own.members:
        why = unanswered.verdict(member, unanswered.official(types(OFFICIAL), own.name, member), own.text)
        found[member.name] = why and why[0]
    return found


class Unanswered(unittest.TestCase):
    def test_types_and_members_are_found(self):
        found = types(OFFICIAL)
        self.assertEqual(sorted(found), ["A.Place", "A.Shape", "A.Shape.Part"])
        self.assertEqual(found["A.Shape"].bases, ["Base", "IShape"])
        self.assertEqual([member.name for member in found["A.Shape"].members],
                         ["_all", "Empty", "Shape", "Name", "Size", "Width", "Plain", "Label", "OnSeen", "OnShown", "Find", "TryGet", "this", "operator!=", "operator==", "Last", "Shape", "OnKey", "Opened", "Never", "Pressed", "Open"])
        self.assertEqual(next(member for member in found["A.Shape"].members if member.name == "Find").parameters, ("name", "make"))
        self.assertEqual([(member.name, member.does) for member in found["A.Place"].members], [("X", {"get": ";", "set": ";"}), ("Y", {"get": ";", "set": ";"})])

    def test_a_namespace_may_have_no_braces(self):
        self.assertEqual(list(types("using System; namespace A.B; class One { void M() { } } class Two { }")), ["A.B.One", "A.B.Two"])

    def test_the_base_class_is_first_in_any_order_of_the_parts(self):
        with tempfile.TemporaryDirectory() as folder:
            generated, by_hand = Path(folder, "a.g.cs"), Path(folder, "b.cs")
            generated.write_text("namespace A { public partial class Shape : Base, IShape { } }", encoding="utf-8")
            by_hand.write_text("namespace A { partial class Shape : INamed { } }", encoding="utf-8")
            self.assertEqual(["Base", "IShape", "INamed"], unanswered.read([generated, by_hand])["A.Shape"].bases)
            self.assertEqual("Base", unanswered.read([by_hand, generated])["A.Shape"].bases[0])

    def test_a_body_that_gives_a_default_answers_nothing_where_the_official_one_does_something(self):
        self.assertEqual(verdicts("public void OnShown(object by) { } public T Find<T>(string name, Func<int, T> make) { return default!; } public int Size { get => default!; }"),
                         {"OnShown": "nothing", "Find": "nothing", "Size": "nothing"})
        self.assertEqual(verdicts("public Shape(int one, int two) { } public static readonly Shape Empty = default!;"), {"Shape": "nothing", "Empty": "nothing"})
        self.assertEqual(verdicts("public void OnSeen() { } public bool TryGet(string name, out int value) { value = default!; return default!; } public void OnShown(object by) { Call(by); }"),
                         {"OnSeen": None, "TryGet": None, "OnShown": None})

    def test_a_constructor_that_gives_nothing_to_another_answers_nothing(self):
        self.assertEqual(verdicts("public Shape(string name) { }"), {"Shape": "nothing"})
        self.assertEqual(verdicts("public Shape(string name) : base() { }"), {"Shape": "nothing"})
        self.assertEqual(verdicts("public Shape(string name) : base(name) { }"), {"Shape": None})

    def test_an_override_is_what_it_calls(self):
        for above, expected in (("{ }", "base"), ("=> Call(e);", None)):
            own = types(f"namespace A {{ public class Base {{ protected virtual void OnKey(object e) {above} }} public class Shape : Base {{ protected override void OnKey(object e) {{ base.OnKey(e); }} }} }}")
            why = unanswered.verdict(own["A.Shape"].members[0], unanswered.official(types(OFFICIAL), "A.Shape", own["A.Shape"].members[0]), "", lambda member: own["A.Base"].members[0])
            self.assertEqual(why and why[0], expected)

    def test_a_member_that_only_throws_is_refused(self):
        self.assertEqual(verdicts('public void OnShown(object by) => throw new Fault("one; {two}"); public int Size { get { throw new Fault(); } } public Shape(string name) { throw new Fault(); }'),
                         {"OnShown": "refused", "Size": "refused", "Shape": "refused"})
        self.assertEqual(verdicts("public void OnShown(object by) { if (by is null) throw new Fault(); Call(by); }"), {"OnShown": None})

    def test_a_default_that_is_right_answers(self):
        self.assertEqual(verdicts("public static Shape Last { get => default!; }"), {"Last": None})

    def test_what_a_tool_of_the_build_writes_does_something(self):
        self.assertEqual(verdicts("public int Hidden() { return default!; }"), {"Hidden": "nothing"})

    def test_without_an_official_source_every_default_counts(self):
        own = types("namespace A { public class Skia { public Skia() { } public int One() { return default!; } public int Two() => Call(); public int[] Three { get; set; } public int Four() { throw new Fault(); } } }")["A.Skia"]
        why = {member.name: unanswered.verdict(member, [], own.text, alone=True) for member in own.members}
        self.assertEqual({name: one and one[0] for name, one in why.items()}, {"Skia": "nothing", "One": "nothing", "Two": None, "Three": "kept", "Four": "refused"})
        self.assertIsNone(unanswered.verdict(own.members[0], [], own.text))

    def test_a_property_in_places_only(self):
        self.assertEqual(verdicts("public string? Name { get; set; } public int Width { get; set; } public int Plain { get; set; }"), {"Name": None, "Width": "kept", "Plain": None})
        self.assertEqual(verdicts("public string? Label { get; set; }"), {"Label": "kept"})
        self.assertEqual(verdicts("public int Width { get; set; } private void Give() => Call(Width);")["Width"], None)
        self.assertEqual(verdicts('public int Width { get; set; } public override string ToString() => $"{Width}";')["Width"], "kept")
        self.assertEqual(verdicts("public int Size { get; } public Shape() { }")["Size"], "unset")
        self.assertEqual(verdicts("public int Size { get; } public Shape(int size) { Size = size; }")["Size"], None)
        self.assertEqual(verdicts("public int Size { get; } public string? Name { get; } public Shape(int size) { (Size, Name) = (size, null); }"), {"Size": None, "Name": None, "Shape": None})

    def test_an_event_is_raised_by_its_class(self):
        self.assertEqual(verdicts("public event EventHandler<Args<int>>? Opened; public event EventHandler? Never; public event EventHandler? Pressed;"),
                         {"Opened": "silent", "Never": None, "Pressed": "silent"})
        self.assertEqual(verdicts("public event EventHandler<Args<int>>? Opened; private void Open(object e) => Opened?.Invoke(this, e);")["Opened"], None)
        self.assertEqual(verdicts("public event EventHandler<Args<int>>? Opened; private void Open(object e) { var all = Opened; other.Opened += Open; }")["Opened"], None)
        self.assertEqual(verdicts("public event EventHandler<Args<int>>? Opened; private void Open(object e) { other.Opened += Open; Opened += Open; }")["Opened"], "silent")
        self.assertEqual(verdicts("public event EventHandler<Args<int>>? Opened { add { } remove { } }"), {"Opened": "silent"})
        self.assertEqual(verdicts("public event EventHandler<Args<int>>? Opened { add => All.Add(value); remove => All.Remove(value); }"), {"Opened": None})

    def test_a_name_is_called_of_an_object_or_alone(self):
        text = """class One { public virtual void OnShown(int by) { } public int Size { get; } protected override void OnGone() { base.OnGone(); }
            void All() { OnSeen(); one?.Shown (2); return Width; Post(OnMade); var size = other . Height + 1; if (is_there) Say<int>(3); } }"""
        found = unanswered.called(unanswered.plain(text))
        self.assertLessEqual({"OnSeen", "Shown", "Width", "OnMade", "Height"}, found)
        self.assertFalse({"OnShown", "Size", "OnGone", "All", "One"} & found)

    def test_a_class_of_an_application_overrides_what_is_virtual(self):
        own = types("namespace A { public class One { public virtual void M() { } public void N() { } protected abstract int P { get; } } public sealed class Two { public virtual void M() { } } }")
        self.assertEqual([(one.name, member.name) for one in own.values() for member in one.members if unanswered.is_open(one, member)], [("A.One", "M"), ("A.One", "P")])

    def test_every_recorded_reason_is_a_sentence(self):
        for pattern, reason in json.loads(unanswered.RECORD.read_text(encoding="utf-8"))["right"].items():
            self.assertGreater(len(reason.split()), 4, pattern)


if __name__ == "__main__":
    unittest.main()
