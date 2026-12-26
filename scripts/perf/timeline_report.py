#!/usr/bin/env python3
"""Draws the launches of the framework comparison over time, as one HTML file.

Reads the reports of the comparison's harness (`report.json`, written by
`benchmarks/comparison/compare.py run` and by the harness itself) and writes a page that needs no
network: for every screen and start, the frames of each second, the time of every frame (a lane
for each application, on one scale), the CPU time per frame and the memory.

Each report is one round: its launches are the run of that number, and the page shows the median
launch of an application or the launch of a round. A launch the harness marked as disturbed is
left out of the medians.

    python3 scripts/perf/timeline_report.py --out timelines.html round-1/report.json round-2/report.json
    python3 scripts/perf/timeline_report.py --out timelines.html --label base=Main --label candidate=Branch report.json
"""

import argparse
import html
import json
import sys

from pathlib import Path

TEMPLATE = Path(__file__).resolve().with_suffix(".html")
# The palette of the page has eight colors that stay apart for every reader.
MOST_APPLICATIONS = 8


def launch(leg: dict, scenario: dict, run: int) -> dict:
    """What the page needs of one launch: its frames as the time of the first and the gaps after it."""
    frames, samples = leg.get("frame_ms") or [], leg.get("samples") or {}
    return {
        "screen": scenario["scenario"] + "|" + (scenario.get("extras") or ""), "start": leg["start"], "app": leg["subject"], "run": run,
        "fps": leg["fps"], "first": leg.get("first_frame_s"), "p50": leg.get("interval_p50_ms"), "p99": leg.get("interval_p99_ms"),
        "cpu": leg.get("cpu_ms_per_frame"), "ram": leg.get("ram_mb"), "stopped": bool(leg.get("stopped")), "disturbed": bool(leg.get("disturbed")),
        "fps_s": leg["fps_by_second"], "t0": round(frames[0], 1) if frames else 0, "gaps": [round(b - a, 1) for a, b in zip(frames, frames[1:])],
        "t": samples.get("t_ms") or [], "cpu_t": samples.get("cpu_ms_per_frame") or [], "ram_t": samples.get("ram_mb") or [],
    }


def collect(reports: list, labels: dict) -> dict:
    """The data of the page from the reports, a round each."""
    applications, cases, launches, rates = {}, {}, [], []
    for run, report in enumerate(reports, 1):
        for subject in report["subjects"]:
            applications.setdefault(subject["name"], labels.get(subject["name"]) or subject.get("label") or subject["name"])
        rates += [d["refresh_hz"] for d in report.get("display", {}).get("start", {}).get("displays", []) if d.get("main") and d.get("refresh_hz")]
        for scenario in report["scenarios"]:
            for leg in scenario["legs"]:
                entry = launch(leg, scenario, run)
                launches.append(entry)
                extras = scenario.get("extras")
                title = scenario["scenario"].capitalize() + (f" ({extras})" if extras else "")
                cases.setdefault((entry["screen"], entry["start"]), {"screen": entry["screen"], "start": entry["start"], "title": title})
    if not launches:
        raise ValueError("the reports hold no launch")
    used = {entry["app"] for entry in launches}
    shown = [{"name": name, "label": label} for name, label in applications.items() if name in used]
    if len(shown) > MOST_APPLICATIONS:
        raise ValueError(f"{len(shown)} applications; the page tells at most {MOST_APPLICATIONS} apart")
    return {"apps": shown, "cases": list(cases.values()), "launches": launches, "hz": max(set(rates), key=rates.count) if rates else 60}


def render(data: dict, title: str) -> str:
    # `</` would end the script element that holds the data.
    text = json.dumps(data, separators=(",", ":")).replace("</", "<\\/")
    return TEMPLATE.read_text(encoding="utf-8").replace("@TITLE@", html.escape(title)).replace("@DATA@", text)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("reports", nargs="+", type=Path, help="a report.json for each round")
    parser.add_argument("--out", type=Path, required=True, help="the HTML file to write")
    parser.add_argument("--title", default="Frames over time")
    parser.add_argument("--label", action="append", default=[], metavar="NAME=TEXT", help="the name of an application on the page")
    options = parser.parse_args()
    labels = dict(label.split("=", 1) for label in options.label)
    try:
        data = collect([json.loads(path.read_text(encoding="utf-8")) for path in options.reports], labels)
    except ValueError as error:
        print(f"timeline_report: {error}", file=sys.stderr)
        return 1
    options.out.write_text(render(data, options.title), encoding="utf-8")
    print(f"wrote {options.out}: {len(data['launches'])} launches of {len(data['apps'])} applications")
    return 0


if __name__ == "__main__":
    sys.exit(main())
