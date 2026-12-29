#!/usr/bin/env python3
"""Unit tests for the surfaces of the frame gate in scripts/perf/gate.py: what is judged on each of them, that the whole of a frame is judged
before its parts, that a surface is never compared with another one, and that both sides are measured with the same benchmarks."""

from __future__ import annotations

import contextlib
import io
import json
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import gate

M = 1_000_000


def line(bench: str = "gauntlet/16", ui: int = 56 * M, render: int = 300 * M, in_bands: int = 0, rest: int = 2 * M, harness: int = 50_000, **more: object) -> str:
    """The line of a scene as the benchmarks print it."""
    record = {
        "bench": bench, "frames": 240, "rendered": 240, "surface": "metal", "pipelining": "off",
        "ui_ms_per_frame": 3.0, "render_ms_per_frame": 9.0, "wall_ms_per_frame": 9.5,
        "ui_instructions_per_frame": ui, "render_instructions_per_frame": render, "bands_instructions_per_frame": in_bands,
        "rest_instructions_per_frame": rest, "harness_instructions_per_frame": harness, "instructions_per_frame": ui + render + in_bands + rest + harness,
        **more,
    }
    return "GATE " + json.dumps({name: value for name, value in record.items() if value is not None})


def rows_of(base: list[str], candidate: list[str]) -> dict[str, gate.Row]:
    sides = []
    for name, lines in (("base", base), ("candidate", candidate)):
        side = gate.Side(name, Path("."), Path("."), name)
        for output in lines:
            gate.record(side, gate.parse_gate(output), gate.parse_gate_instructions(output), gate.parse_gate_timelines(output))
        sides.append(side)
    return {row.key: row for row in [*gate.compare(*sides, 0.05), *gate.overtime_rows(*sides, 0.05)]}


def regressed(base: str, candidate: str) -> set[str]:
    return {key for key, row in rows_of([base] * 5, [candidate] * 5).items() if row.regressed}


class CountsTests(unittest.TestCase):
    def test_the_whole_comes_first_and_every_part_after_it(self) -> None:
        keys = [metric.key for metric, _ in gate.parse_gate(line())][:5]
        parts = ("instructions", "ui_instructions", "render_instructions", "bands_instructions", "rest_instructions")
        self.assertEqual([f"[metal] gauntlet/16 {part}" for part in parts], keys)

    def test_what_the_benchmark_does_itself_is_not_counted(self) -> None:
        self.assertEqual(set(), regressed(line(harness=50_000), line(harness=90 * M)))
        self.assertEqual(358 * M, dict((metric.key, value) for metric, value in gate.parse_gate(line()))["[metal] gauntlet/16 instructions"])

    def test_a_loss_on_a_thread_nobody_named_is_one(self) -> None:
        self.assertEqual({"[metal] gauntlet/16 instructions", "[metal] gauntlet/16 rest_instructions"}, regressed(line(), line(rest=10 * M)))

    def test_work_that_moves_to_another_thread_is_no_loss_of_the_whole(self) -> None:
        moved = regressed(line(), line(ui=36 * M, render=320 * M))
        self.assertEqual({"[metal] gauntlet/16 render_instructions"}, moved)

    def test_the_whole_shows_what_is_within_the_tolerance_of_no_part(self) -> None:
        # Two hundredths more on every thread.
        found = regressed(line(), line(ui=57_120_000, render=306 * M, rest=2_040_000))
        self.assertIn("[metal] gauntlet/16 instructions", found)

    def test_a_frame_that_was_left_out_is_no_work_saved(self) -> None:
        full, half = line("frames/cards", every_frame=True), line("frames/cards", every_frame=True, rendered=120, render=150 * M, rest=1 * M)
        rows = rows_of([full] * 5, [half] * 5)
        self.assertEqual("ok", rows["[metal] frames/cards instructions"].verdict)
        self.assertEqual("ok", rows["[metal] frames/cards render_instructions"].verdict)
        self.assertTrue(rows["[metal] frames/cards missed pictures"].regressed)

    def test_a_line_from_before_the_surfaces_reads_as_it_did(self) -> None:
        old = line(surface=None, pipelining=None, bands_instructions_per_frame=None, rest_instructions_per_frame=None, harness_instructions_per_frame=None)
        metrics = {metric.key: (metric, value) for metric, value in gate.parse_gate(old)}
        self.assertEqual(358_050_000, metrics["gauntlet/16 instructions"][1])
        self.assertEqual(gate.INSTRUCTIONS_TOLERANCE, metrics["gauntlet/16 instructions"][0].limit)
        self.assertNotIn("gauntlet/16 rest_instructions", metrics)


class DeviceTests(unittest.TestCase):
    """What no count confirms: the time of the device, the wall time and the frames that come late. A loss there fails the gate, and so does a machine
    on which it cannot be told."""

    # How a number moves from round to round on a quiet machine, and on a busy one.
    QUIET = (0.0, 0.03, -0.02, 0.01, 0.02, -0.01, 0.0, 0.02, 0.01)
    BUSY = (0.0, 3.0, 0.4, 2.2, -0.3, 1.1, 2.8, 0.2, 1.9)

    @staticmethod
    def rounds(moves: tuple[float, ...], **fields: float) -> list[str]:
        return [line(**{"device_ms_per_frame": 4.0, "device_wait_ms_per_frame": 4.5, **{name: value + move for name, value in fields.items()}}) for move in moves]

    def judged(self, base: list[str], candidate: list[str], most: int = 8) -> tuple[dict[str, gate.Row], int]:
        """The rows after three rounds and as many more as the gate asks for, and how many rounds there were."""
        sides = [gate.Side(name, Path("."), Path("."), name) for name in ("base", "candidate")]
        suite_of: dict[str, str] = {}

        def measure(index: int, *_: object) -> None:
            for side, lines in zip(sides, (base, candidate)):
                found = gate.parse_gate(lines[index])
                gate.record(side, found, gate.parse_gate_instructions(lines[index]), gate.parse_gate_timelines(lines[index]))
                suite_of.update((metric.key, "frames") for metric, _ in found)

        for index in range(3):
            measure(index)
        judge = gate.Judge(*sides, 0.05, suite_of, False, measure, 3)
        with contextlib.redirect_stdout(io.StringIO()):
            rounds = judge.confirm(3, most)
        return {row.key: row for row in judge.rows()}, rounds

    def failed(self, base: list[str], candidate: list[str], most: int = 8) -> dict[str, str]:
        return {key: row.verdict for key, row in self.judged(base, candidate, most)[0].items() if row.regressed}

    def test_the_cycles_of_a_thread_are_judged_and_its_time_follows_the_pace_of_the_processor(self) -> None:
        cycles = {"ui_cycles_per_frame": 20 * M, "render_cycles_per_frame": 90 * M}
        quick = [line(**cycles, ui_ms_per_frame=2.0 + move, render_ms_per_frame=9.0) for move in self.QUIET]
        slow_processor = [line(**cycles, ui_ms_per_frame=2.0 + 4 * abs(move) * 10, render_ms_per_frame=9.0) for move in self.QUIET]
        self.assertEqual({}, self.failed(quick, slow_processor))
        waits_for_memory = [line(**{**cycles, "render_cycles_per_frame": 100 * M + int(move * M)}, ui_ms_per_frame=2.0) for move in self.QUIET]
        self.assertEqual({"[metal] gauntlet/16 render_cycles": "REGRESSED (cycles)"}, self.failed(quick, waits_for_memory))

    def test_a_loss_of_the_device_alone_fails(self) -> None:
        base, slower = self.rounds(self.QUIET, device_ms_per_frame=4.0), self.rounds(self.QUIET, device_ms_per_frame=4.6)
        self.assertEqual({"[metal] gauntlet/16 device_ms_per_frame": "REGRESSED (device)"}, self.failed(base, slower))
        self.assertEqual({}, self.failed(base, base[4:] + base[:4]))
        self.assertEqual({}, self.failed(slower, base), "less is no loss")

    def test_a_loss_is_measured_again_five_times_and_these_rounds_decide(self) -> None:
        base = self.rounds(self.QUIET, device_ms_per_frame=4.0)
        slower = self.rounds(self.QUIET, device_ms_per_frame=4.6)
        self.assertEqual(8, self.judged(base, slower)[1])
        self.assertEqual(3, self.judged(base, base)[1])
        # Three rounds in which something else ran are not the program.
        rows, rounds = self.judged(base, slower[:3] + base[3:])
        self.assertEqual((8, "ok"), (rounds, rows["[metal] gauntlet/16 device_ms_per_frame"].verdict))
        # A gate that may not measure it again has not told.
        self.assertEqual({"[metal] gauntlet/16 device_ms_per_frame": gate.NOT_MEASURED}, self.failed(base, slower, most=5))

    def test_a_machine_that_is_too_busy_to_tell_is_no_pass(self) -> None:
        base, same = self.rounds(self.BUSY, device_ms_per_frame=4.0), self.rounds(self.BUSY[3:] + self.BUSY[:3], device_ms_per_frame=4.0)
        self.assertEqual({"[metal] gauntlet/16 device_ms_per_frame": gate.NOT_MEASURED}, self.failed(base, same))
        # What lies wholly apart is told on any machine.
        twice = self.rounds(self.BUSY, device_ms_per_frame=9.0)
        self.assertEqual({"[metal] gauntlet/16 device_ms_per_frame": "REGRESSED (device)"}, self.failed(base, twice))

    def test_the_wait_is_judged_where_the_device_does_not_say(self) -> None:
        base, slower = ([line(surface="vulkan", device_wait_ms_per_frame=wait + move) for move in self.QUIET] for wait in (4.0, 5.0))
        self.assertIn("[vulkan] gauntlet/16 device_wait_ms_per_frame", self.failed(base, slower))
        self.assertNotIn("[metal] gauntlet/16 device_wait_ms_per_frame", self.judged(*[self.rounds(self.QUIET)] * 2)[0])

    def test_the_wall_time_decides_on_every_surface(self) -> None:
        for more in ({}, {"surface": "none", "pipelining": None}, {"pipelining": "on", "bands": 3}):
            base, slower = ([line(wall_ms_per_frame=wall + move, **more) for move in self.QUIET] for wall in (9.5, 10.5))
            self.assertEqual(["REGRESSED (time)"], list(self.failed(base, slower).values()), more)
            self.assertEqual({}, self.failed(base, base[2:] + base[:2]), more)

    def test_the_render_thread_is_timed_without_the_wait(self) -> None:
        base = [line(device_wait_ms_per_frame=4.0, device_ms_per_frame=3.9, render_ms_per_frame=9.0 + move) for move in self.QUIET]
        slower = [line(device_wait_ms_per_frame=1.0, device_ms_per_frame=0.9, render_ms_per_frame=9.0 + move) for move in self.QUIET]
        self.assertEqual({"[metal] gauntlet/16 render_ms_per_frame": "REGRESSED (time)"}, self.failed(base, slower))

    def test_one_more_render_pass_is_a_loss_of_the_device(self) -> None:
        base = [line(device_commits_per_frame=2.0, device_passes_per_frame=5.0)] * 9
        more = [line(device_commits_per_frame=2.0, device_passes_per_frame=6.0)] * 9
        self.assertEqual({"[metal] gauntlet/16 device_passes": "REGRESSED (device)"}, self.failed(base, more))

    def test_the_frames_that_come_late_at_the_pace_of_a_display(self) -> None:
        def paced(*late: int) -> list[str]:
            return [line(pipelining="adaptive", bands=2, paced=True, late_frames=count, missed_refreshes=count, ui=(56 + count) * M) for count in late]

        in_time = paced(0, 1, 0, 0, 2, 0, 1, 0, 0)
        rows, _ = self.judged(in_time, paced(40, 38, 41, 40, 39, 42, 40, 41, 40))
        self.assertEqual({f"[metal, paced] gauntlet/16 {name}": "REGRESSED (late frames)" for name in gate.PACED_COUNTS}, {key: row.verdict for key, row in rows.items()})
        self.assertEqual({}, self.failed(in_time, paced(1, 2, 0, 1, 1, 2, 0, 1, 1)))
        self.assertEqual({gate.NOT_MEASURED}, set(self.failed(in_time, paced(0, 30, 2, 0, 25, 3, 40, 0, 1)).values()))


class SurfacesTests(unittest.TestCase):
    def test_two_surfaces_of_a_scene_are_two_scenes(self) -> None:
        outputs = [line(), line(pipelining="on", bands=3), line(surface="none", pipelining=None), line(surface="raster", pipelining=None)]
        keys = {metric.key for output in outputs for metric, _ in gate.parse_gate(output) if metric.key.endswith(" ui_instructions")}
        self.assertEqual({f"{label}gauntlet/16 ui_instructions" for label in ("[metal] ", "[metal, 3 bands] ", "[none] ", "")}, keys)

    def test_a_line_of_another_surface_is_an_error(self) -> None:
        side = gate.Side("base", Path("."), Path("."), "base")
        gate.check_surface(side, line(), gate.SURFACES["metal"])
        gate.check_surface(side, line(surface="raster", pipelining=None), gate.SURFACES["raster"])
        # Benchmarks from before the surfaces draw into a framebuffer whatever they are asked for, and do not say so.
        for asked, answer in (("metal", line(surface=None)), ("none", line(surface="raster", pipelining=None)), ("metal-bands", line()), ("raster", line())):
            with self.assertRaises(gate.GateError):
                gate.check_surface(side, answer, gate.SURFACES[asked])

    def test_the_pointer_alone_is_found_on_every_surface(self) -> None:
        still, moved = line("wall/20", surface="none", pipelining=None), line("wall/20+pointer", surface="none", pipelining=None, ui=57 * M)
        dearer = line("wall/20+pointer", surface="none", pipelining=None, ui=58 * M)
        sides = [gate.Side(name, Path("."), Path("."), name) for name in ("base", "candidate")]
        for side, pointer in zip(sides, (moved, dearer)):
            gate.record(side, gate.parse_gate(still) + gate.parse_gate(pointer))
        rows = {row.key: row for row in gate.pointer_rows(*sides)}
        self.assertTrue(rows["[none] wall/20+pointer alone ui_instructions"].regressed)

    def test_the_surfaces_of_record(self) -> None:
        self.assertEqual(gate.RECORD_SURFACES, gate.measured_surfaces("record", {"skia"}))
        self.assertEqual({"none": None}, gate.measured_surfaces("none", {"skia"}))
        self.assertEqual({"raster": None}, gate.measured_surfaces(None, {"skia", "progpu"}))
        runs = gate.scene_runs(["cards", "sizes_of_an_element", "text"], gate.RECORD_SURFACES)
        self.assertEqual([("none", "cards"), ("none", "sizes_of_an_element"), ("none", "text"), ("metal", "cards"), ("metal", "text"),
                          ("metal-bands", "cards"), ("metal-paced", "cards"), ("raster", "text")], runs)

    def test_only_the_pace_of_a_display_lets_the_clock_choose(self) -> None:
        for name, surface in gate.SURFACES.items():
            if name not in ("raster", "none"):
                self.assertTrue("GATE_PACED" in surface.env or surface.env["PERF_PIPELINING"] in ("on", "off"), name)
        self.assertNotEqual("2", gate.SURFACES["metal-bands"].env["PERF_BANDS"])


class StartTests(unittest.TestCase):
    """The second start in a folder is held against that of the base, the fifth against the second of its own side: a loss that comes with every start
    has no end, and is one although the base has it."""

    @staticmethod
    def start(second: int, fifth: int, kept: int = 1_840_000, kept_by_the_fifth: int = 1_840_000) -> str:
        counts = {"first_frame_instructions": second, "startup_instructions": second + 900 * M}
        of_the_fifth = {"fifth_first_frame_instructions": fifth, "fifth_startup_instructions": fifth + 900 * M}
        return "GATE " + json.dumps({"bench": "startup/controls, second start", "surface": "metal", "pipelining": "off", **counts, "kept_bytes": kept,
                                     "fifth_kept_bytes": kept_by_the_fifth, **of_the_fifth})

    def rows(self, base: list[str], candidate: list[str]) -> dict[str, gate.Row]:
        sides = [gate.Side(name, Path("."), Path("."), name) for name in ("base", "candidate")]
        for side, lines in zip(sides, (base, candidate)):
            for output in lines:
                gate.record(side, gate.parse_gate(output), gate.parse_gate_instructions(output))
        measured = gate.Judge(*sides, 0.05, {}, False, lambda *_: None)
        return {row.key: row for row in measured.rows()}

    def test_starts_that_cost_more_each_time_fail_also_when_the_base_does_the_same(self) -> None:
        growing = [self.start(787 * M + move, 1_207 * M + move, 3_680_000, 9_200_000) for move in (0, 2 * M, M)]
        rows = self.rows(growing, growing)
        for name in ("first_frame_instructions", "startup_instructions", "kept_bytes"):
            row = rows[f"[metal] startup/controls, second start: fifth start over the second, {name}"]
            self.assertEqual("REGRESSED (more with every start)", row.verdict)
            self.assertEqual(f"[metal] startup/controls, second start {name}", row.of[1])
        self.assertEqual("ok", rows["[metal] startup/controls, second start first_frame_instructions"].verdict)

    def test_starts_that_cost_the_same_pass(self) -> None:
        still = [self.start(600 * M + move, 600 * M - move) for move in (0, 2 * M, M)]
        self.assertEqual([], [key for key, row in self.rows(still, still).items() if row.regressed])

    def test_a_second_start_that_costs_more_than_that_of_the_base_fails(self) -> None:
        rows = self.rows([self.start(600 * M, 600 * M)] * 3, [self.start(700 * M, 700 * M)] * 3)
        self.assertTrue(rows["[metal] startup/controls, second start first_frame_instructions"].regressed)
        self.assertFalse(rows["[metal] startup/controls, second start: fifth start over the second, first_frame_instructions"].regressed)

    def test_only_a_device_has_something_to_keep(self) -> None:
        self.assertEqual([("none", "text"), ("metal", "starts_again_of_tiles"), ("metal", "text")],
                         gate.scene_runs(["starts_again_of_tiles", "text"], {"none": None, "metal": None}))

    def test_every_run_has_an_empty_folder_for_its_pipelines(self) -> None:
        folders = []
        for _ in range(2):
            with gate.empty_shader_folder({"HOME": "/nowhere"}) as env:
                folder = Path(env[gate.SHADER_FOLDER])
                self.assertEqual([], list(folder.iterdir()))
                (folder / "kept").write_text("pipelines")
                folders.append(folder)
            self.assertFalse(folder.exists())
        self.assertNotEqual(*folders)
        with gate.empty_shader_folder({gate.SHADER_FOLDER: "/chosen"}) as env:
            self.assertEqual("/chosen", env[gate.SHADER_FOLDER])


class SameBenchmarksTests(unittest.TestCase):
    def test_the_scenes_of_the_candidate_are_copied_when_the_base_has_others(self) -> None:
        with tempfile.TemporaryDirectory() as folder, contextlib.redirect_stdout(io.StringIO()):
            root, base = Path(folder) / "root", Path(folder) / "base"
            for tree in (root, base):
                (tree / "Cargo.toml").parent.mkdir(parents=True, exist_ok=True)
                (tree / "Cargo.toml").write_text(f'members = [\n    "{gate.GATE_SAMPLE.as_posix()}",\n    "{gate.FRAMES_CRATE.as_posix()}",\n]\n')
                for crate in (gate.GATE_SAMPLE, gate.FRAMES_CRATE):
                    (tree / crate / "tests").mkdir(parents=True)
                    (tree / crate / "Cargo.toml").write_text("[package]\n")
                    (tree / crate / "tests" / "scenes.rs").write_text("// the same\n")
            self.assertEqual([], gate.copy_benchmarks(root, base, ["gauntlet", "frames"], False, None))
            (root / gate.FRAMES_CRATE / "tests" / "counting").mkdir()
            (root / gate.FRAMES_CRATE / "tests" / "counting" / "mod.rs").write_text("// new\n")
            # The frame gate counts with a module of the frame benchmarks, so it brings them along.
            self.assertEqual([gate.FRAMES_CRATE.as_posix()], gate.copy_benchmarks(root, base, ["gauntlet"], False, None))
            self.assertTrue((base / gate.FRAMES_CRATE / "tests" / "counting" / "mod.rs").is_file())
            self.assertEqual([], gate.copy_benchmarks(root, base, ["gauntlet"], False, None))

    def test_the_profile_reaches_every_scene(self) -> None:
        before = {suite: list(command) for suite, command in gate.SCENE_SUITES.items()}
        suites = {suite: {part: list(command) for part, command in parts.items()} for suite, parts in gate.SUITES.items()}
        try:
            gate.use_profile("dist")
            for suite, command in gate.SCENE_SUITES.items():
                self.assertNotIn("--release", command, suite)
                self.assertIn("dist", command, suite)
        finally:
            gate.PROFILE_FOLDER = "release"
            for suite, command in before.items():
                gate.SCENE_SUITES[suite][:] = command
            for suite, parts in suites.items():
                gate.SUITES[suite].update(parts)


class TheOperations(unittest.TestCase):
    def test_they_are_drawn_into_nothing_and_into_a_framebuffer(self) -> None:
        record = gate.RECORD_SURFACES
        self.assertEqual({"none": None, "raster": None}, gate.surfaces_of("operations", record))
        self.assertEqual({"raster": None}, gate.surfaces_of("operations", {"raster": None}))
        self.assertEqual({"none": None}, gate.surfaces_of("operations", {"metal": None}))
        self.assertIs(record, gate.surfaces_of("frames", record))

    def test_what_a_count_follows_is_told_for_each_surface(self) -> None:
        def side(on_nothing: int) -> gate.Side:
            lines = []
            for surface, larger in (("none", on_nothing), ("raster", 9_100_000)):
                for size, render in ((1000, 100_000 if surface == "none" else 9_000_000), (4000, larger)):
                    record = {"bench": f"operations/a menu, open[{size}]", "operation": "a menu, open", "size": size, "follows": "change"}
                    lines.append("GATE " + json.dumps({**record, "ui_instructions": 50_000, "render_instructions": render, "surface": surface}))
            measured = gate.Side("candidate", Path("."), Path("."), "candidate")
            gate.record(measured, gate.parse_gate("\n".join(lines)))
            return measured

        rows = {row.key: row for row in gate.follow_rows(side(101_000), side(300_000))}
        loss = rows["[none] follows/a menu, open[1000..4000] render_instructions"]
        self.assertEqual("REGRESSED (follows the size)", loss.verdict)
        self.assertEqual(tuple(f"[none] operations/a menu, open[{size}] render_instructions" for size in (1000, 4000)), loss.of)
        self.assertEqual("ok", rows["follows/a menu, open[1000..4000] render_instructions"].verdict)


if __name__ == "__main__":
    unittest.main()
