"""The build the benchmarks are measured with: the profile `dist`, in the gate and in the benchmark
programs that are workspaces of their own.

    python3 -m unittest discover -s scripts/perf -p 'test_gate_profile.py'
"""

import importlib
import re
import sys
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(Path(__file__).resolve().parent))

# The benchmark programs outside the workspace of the framework, and whether they unwind (the
# harness of the benchmarks reports a benchmark that fails and goes on).
PROGRAMS = {
    "benchmarks/gui-bench": False,
    "benchmarks/image-virtualization-bench": False,
    "tests/FerroUI.Text.Comparison": True,
    "tests/FerroUI.TreeDataGrid.GpuiComparison": True,
}


def profiles(manifest: Path) -> dict[str, dict[str, str]]:
    """The tables `[profile...]` of a manifest and their values as they are written."""
    tables: dict[str, dict[str, str]] = {}
    table = None
    for line in manifest.read_text(encoding="utf-8").splitlines():
        header = re.fullmatch(r"\[([^\[\]]+)\]\s*", line)
        if header:
            name = header.group(1)
            table = tables.setdefault(name, {}) if name.startswith("profile.") else None
        elif table is not None:
            entry = re.fullmatch(r"([a-z-]+)\s*=\s*(.+?)\s*", line)
            if entry:
                table[entry.group(1)] = entry.group(2)
    return tables


class BenchmarkPrograms(unittest.TestCase):
    def test_release_of_a_program_is_dist_of_the_framework(self):
        framework = profiles(ROOT / "Cargo.toml")
        dist = {name: value for name, value in framework["profile.dist"].items() if name != "inherits"}
        self.assertEqual(dist["lto"], '"fat"')
        for program, unwinds in PROGRAMS.items():
            with self.subTest(program):
                own = profiles(ROOT / program / "Cargo.toml")
                expected = {name: value for name, value in dist.items() if not (unwinds and name == "panic")}
                self.assertEqual(own["profile.release"], expected)

    def test_the_crates_optimised_for_size_are_those_of_dist(self):
        framework = profiles(ROOT / "Cargo.toml")
        for program in PROGRAMS:
            with self.subTest(program):
                own = profiles(ROOT / program / "Cargo.toml")
                packages = [name for name in own if name.startswith("profile.release.package.")]
                self.assertTrue(packages, "no crate has the settings it has in dist")
                for name in packages:
                    crate = name[len("profile.release.package."):]
                    self.assertEqual(own[name], framework.get(f"profile.dist.package.{crate}"), crate)


class GateProfile(unittest.TestCase):
    def setUp(self):
        # `use_profile` changes the commands of the module in place.
        sys.modules.pop("gate", None)
        self.gate = importlib.import_module("gate")
        self.addCleanup(sys.modules.pop, "gate", None)

    def commands(self):
        for suite in self.gate.SUITES.values():
            yield from (command for command in (suite["build"], suite["run"]) if command)
        yield self.gate.FRAMES_TEST
        yield self.gate.CAPI_C_CARGO_FLAGS.split()

    def test_a_verdict_is_one_of_the_build_that_ships(self):
        self.assertEqual(self.gate.DEFAULT_PROFILE, "dist")
        self.assertIn(self.gate.DEFAULT_PROFILE, self.gate.PROFILES)

    def test_every_command_takes_the_profile(self):
        for command in self.commands():
            self.assertIn("--release", command)
        self.gate.use_profile("dist")
        for command in self.commands():
            self.assertNotIn("--release", command)
            self.assertEqual(command[command.index("--profile") + 1], "dist")
        side = self.gate.Side("candidate", Path("tree"), Path("target"), "candidate")
        self.assertEqual(self.gate.capi_c_library(side).parent.name, "dist")

    def test_the_outputs_of_two_profiles_are_kept_apart(self):
        side = self.gate.Side("base", ROOT, Path("target"), "base")
        self.gate.RESUME = Path("kept")

        def kept():
            shared = self.gate.base_cache_folder(Path("scratch"), side, "0123456789")
            return shared, self.gate.kept_output(side, ["capi-c"], {}, Path("capi-c.log"))

        release = kept()
        self.gate.use_profile("dist")
        dist = kept()
        if release[0] is not None:
            self.assertNotEqual(release[0], dist[0])
        self.assertNotEqual(release[1], dist[1])


if __name__ == "__main__":
    unittest.main()
