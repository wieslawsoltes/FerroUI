"""What `check_dotnet_boundary.py --check` says of the places in the table of the library."""
import pathlib, re, sys, unittest

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import check_dotnet_boundary as boundary  # noqa: E402
import generate_dotnet_bridge as bridge  # noqa: E402


def table(*names: str, order: int | None = None) -> str:
    """`bound.rs` with these functions; one that begins with `?` comes with a feature."""
    plain = [name.lstrip("?") for name in names]
    entries = "".join((f'    #[cfg(not(feature = "x"))]\n    Bound(absent::{name[1:]} as *const ()),\n    #[cfg(feature = "x")]\n' if name[0] == "?" else "")
                      + f"    Bound(ferroui_capi::x::{name.lstrip('?')} as *const ()),\n" for name in names)
    return f"static TABLE: [Bound; {len(names)}] = [\n{entries}];\nconst ORDER: u64 = {boundary.number_of(plain) if order is None else order};\nconst TAKES: u64 = 5;\n"


def assembly(bound: str, **places: int) -> str:
    """`FerroAbi.g.cs` of an assembly for this table that calls the functions at these places."""
    order = int(re.search(r"ORDER: u64 = (\d+)", bound)[1])
    return f"internal const ulong Fingerprint = {order ^ 5}UL ^ FerroBound.Layout;\n" + "".join(
        f"        internal static int {name}(ulong @this) => IsLinked ? Linked.{name}(@this) : ((delegate* unmanaged[Cdecl]<ulong, int>)s_table[{place}])(@this);\n"
        for name, place in places.items())


class Places(unittest.TestCase):
    def test_each_call_has_the_place_of_its_function(self):
        bound = table("ferro_a", "?ferro_b", "ferro_c")
        self.assertEqual(boundary.misplaced(bound, {"One": assembly(bound, ferro_a=0, ferro_c=2), "Two": assembly(bound, ferro_b=1)}), ([], 3))

    def test_the_first_call_of_another_function_is_named(self):
        bound = table("ferro_a", "ferro_b", "ferro_c")
        wrong, _ = boundary.misplaced(bound, {"One": assembly(bound, ferro_a=0, ferro_b=2, ferro_c=3)})
        self.assertEqual(wrong, ["One: ferro_b is called at the place 2 of bound.rs, where ferro_c is; 2 of 3 calls are wrong"])

    def test_an_assembly_for_another_table_is_refused(self):
        self.assertIn("Fingerprint", boundary.misplaced(table("ferro_b", "ferro_a"), {"One": assembly(table("ferro_a", "ferro_b"))})[0][0])

    def test_the_number_of_the_shared_layouts_is_another_for_another_constant(self):
        rust, csharp = bridge.RUST, bridge.CSHARP_SHARED
        number = bridge.layout([(rust, "pub const FULL: u32 = 0x1fff_ffff;"), (csharp, "const int Room = 16;")])
        self.assertNotEqual(number, bridge.layout([(rust, "pub const FULL: u32 = 0x3fff_ffff;"), (csharp, "const int Room = 16;")]))
        self.assertNotEqual(number, bridge.layout([(rust, "pub const FULL: u32 = 0x1fff_ffff;"), (csharp, "const int Room = 32;")]))
        # What is said about it is no other layout, and neither is what one side has for itself.
        self.assertEqual(number, bridge.layout([(rust, "/// All of them.\npub const FULL: u32 =  0x1fff_ffff;"), (csharp, "const int Room = 16; // places"), (bridge.CSHARP_KINDS, "enum Kind")]))

    def test_the_number_of_a_table_is_that_of_its_order(self):
        self.assertNotEqual(boundary.number_of(["ferro_a", "ferro_b"]), boundary.number_of(["ferro_b", "ferro_a"]))
        self.assertIn("ORDER", boundary.misplaced(table("ferro_a", "ferro_b", order=7), {})[0][0])

    def test_what_a_library_was_built_without_has_the_place_of_the_function(self):
        bound = table("?ferro_a", "ferro_b").replace("absent::ferro_a", "absent::ferro_b")
        self.assertIn("ferro_b stands for ferro_a", boundary.misplaced(bound, {})[0][0])

    def test_a_call_in_another_form_is_not_left_out(self):
        bound = table("ferro_a")
        self.assertIn("1 calls are not in the form", boundary.misplaced(bound, {"One": assembly(bound) + "        static int ferro_a() => s_table[0]();\n"})[0][0])

    def test_a_shift_in_the_files_of_the_repository_is_found(self):
        bound = boundary.BOUND.read_text(encoding="utf-8")
        path = boundary.ROOT / "bindings/dotnet/src/Avalonia.Base/Generated/FerroAbi.g.cs"
        text = path.read_text(encoding="utf-8")
        self.assertEqual(boundary.misplaced(bound, {"Avalonia.Base": text})[0], [])
        # As a merge does it that takes the places of one version from the middle of the file on, and the rest of another.
        half = text.index("internal static int ", len(text) // 4)
        shifted = text[:half] + re.sub(r"s_table\[(\d+)\]", lambda place: f"s_table[{int(place[1]) + 1}]", text[half:])
        wrong, _ = boundary.misplaced(bound, {"Avalonia.Base": shifted})
        self.assertEqual(len(wrong), 1)
        self.assertIn(re.search(r"internal static int (\w+)", text[half:])[1] + " is called at the place", wrong[0])


if __name__ == "__main__":
    unittest.main()
