#!/usr/bin/env python3
"""The corpus: every job in corpus/jobs.toml, measured against the recorded baseline.

```
scripts/corpus.py --record     # slice the corpus, write corpus/baseline.json
scripts/corpus.py --check-hfw  # standalone gate: compare only HFW's own totals
scripts/corpus.py --check      # benchmark: also compare live reference gaps and bands
scripts/corpus.py --show       # print the baseline without slicing anything
```

Why this exists
---------------
`scripts/oracle.py` answers "do these three slicers agree on this model, now?" and is
what every parity claim in docs/ was measured with. It answers it once, for the models
on the command line, and it forgets the answer. That is how five separate "the engine is
wrong" claims in one session turned out to be the measuring instrument: nothing recorded
what the numbers were before, so nothing could say whether a change had moved them.

This is the same measurement with two properties added: the jobs are fixed and versioned,
and the result is written down. A change that helps shows as a smaller gap; a change that
hurts shows as a drift and exits non-zero.

What it does not do
-------------------
It does not link libslic3r. Each reference slicer is a separate program invoked on a file
and read back through this project's own G-code parser, so no code from either reference
enters this repository's build - see docs/DECISIONS.md, the clean-room entry. The
references are instruments here, not dependencies.
"""

import argparse
import json
import math
import os
import sys
import tempfile

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import oracle  # noqa: E402  the shared G-code parser and the three drivers

HERE = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
BASELINE = os.path.join(HERE, "corpus", "baseline.json")
KINDS = ("wall", "skin", "sparse", "thin")


def jobs(path):
    import tomllib

    with open(path, "rb") as handle:
        return tomllib.load(handle)["job"]


def measure(job, args, work, log):
    """Slice one job on the requested slicers and read the numbers back.

    The settings of the job are handed to every slicer as command-line settings, so a
    job states what all three were asked for rather than what any one of them defaults to.
    """
    job_args = argparse.Namespace(**vars(args))
    job_args.layer_height = job.get("layer_height", 0.2)
    job_args.density = job.get("density", 0.15)
    job_args.walls = job.get("walls", 3)
    job_args.pattern = job.get("pattern", "rectilinear")
    job_args.support = bool(job.get("support", False))
    # The oracle's own switches, which a job does not state: the same defaults its command
    # line carries, so a corpus job and a hand-run oracle job mean the same thing.
    job_args.keep_flow = False
    job_args.plate = len(job["models"]) > 1
    job_args.seams = False
    job_args.width = 0.4
    job_args.top = 5
    job_args.bottom = 4
    models = [os.path.join(HERE, m) for m in job["models"]]
    produced = {}
    hfw = oracle.slice_hfw(job_args, models, work, log)
    if hfw:
        produced["hfw"] = hfw
    if not args.check_hfw:
        for name, driver in (("orca", oracle.slice_orca), ("prusa", oracle.slice_prusa)):
            path = driver(job_args, models, work, log)
            if path:
                produced[name] = path
    out = {}
    for name, path in produced.items():
        # The shared parser, so the corpus and the oracle cannot disagree about what a
        # millimetre of plastic is.
        volumes = oracle.parse_gcode(path)
        named = {kind: round(volumes.get(kind, 0.0), 3) for kind in KINDS}
        out[name] = {
            "mm3": named,
            "total": round(sum(volumes.values()), 3),
            "layers": len(oracle.parse_layers(path)),
            "seconds": round(oracle.parse_time(path) or 0.0, 1),
        }
    return out


def band(job, args):
    """The tolerance this job is held to: its own band, or the corpus default."""
    return float(job.get("band", args.tolerance))


def summarise(job, measured, args):
    """One row: the total each slicer deposited, and this engine's gap to their mean."""
    totals = {name: value["total"] for name, value in measured.items()}
    refs = [value for name, value in totals.items() if name != "hfw"]
    mean = sum(refs) / len(refs) if refs else 0.0
    gap = (totals.get("hfw", 0.0) - mean) / mean * 100.0 if mean else float("nan")
    return {
        "job": job["name"],
        "models": job["models"],
        "settings": {
            "layer_height": job.get("layer_height", 0.2),
            "density": job.get("density", 0.15),
            "walls": job.get("walls", 3),
            "pattern": job.get("pattern", "rectilinear"),
            "support": bool(job.get("support", False)),
        },
        "slicers": measured,
        "gap_percent": round(gap, 3),
        "band": band(job, args),
        "references": len(refs),
    }


def run(path, args):
    log = open(os.path.join(args.work, "corpus.log"), "a") if args.work else sys.stderr
    rows = []
    for job in jobs(path):
        missing = [m for m in job["models"] if not os.path.exists(os.path.join(HERE, m))]
        if missing:
            print(f"{job['name']}: missing model {', '.join(missing)}", file=sys.stderr)
            return None
        with tempfile.TemporaryDirectory(prefix=f"hfw-corpus-{job['name']}-") as work:
            measured = measure(job, args, work, log)
        if "hfw" not in measured:
            print(f"{job['name']}: this engine produced no G-code", file=sys.stderr)
            return None
        if args.check_hfw:
            rows.append({"job": job["name"], "slicers": measured})
            continue
        if len(measured) == 1:
            print(f"{job['name']}: neither reference produced G-code", file=sys.stderr)
            return None
        rows.append(summarise(job, measured, args))
        print(f"  {job['name']:<18} hfw {rows[-1]['slicers']['hfw']['total']:>10.1f} mm3  "
              f"gap {rows[-1]['gap_percent']:+6.2f} %  "
              f"({rows[-1]['references']} reference(s))")
    return rows


def show(rows, tolerance):
    """Print the table and return the jobs outside their own band."""
    print()
    print(f"{'job':<18} {'hfw':>10} {'orca':>10} {'prusa':>10} {'gap %':>7} {'layers':>7}")
    for row in rows:
        slicers = row["slicers"]
        print(f"{row['job']:<18} {slicers['hfw']['total']:>10.1f} "
              f"{slicers.get('orca', {}).get('total', 0.0):>10.1f} "
              f"{slicers.get('prusa', {}).get('total', 0.0):>10.1f} "
              f"{row['gap_percent']:>+7.2f} {slicers['hfw']['layers']:>7}")
    over = [row for row in rows
            if abs(row["gap_percent"]) > 100.0 * row.get("band", tolerance)]
    print()
    if over:
        print(f"{len(over)} job(s) beyond their band:")
        for row in over:
            print(f"  {row['job']}: {row['gap_percent']:+.2f} % (band {row.get('band', tolerance) * 100.0:.0f} %)")
    return over


def check(rows, baseline, drift, *, hfw_only):
    """Always check HFW drift; only the live benchmark measures reference drift."""
    by_job = {row["job"]: row for row in baseline}
    missing_jobs = by_job.keys() - {row["job"] for row in rows}
    failures = [f"{name}: missing from the job list" for name in sorted(missing_jobs)]
    print()
    for row in rows:
        was = by_job.get(row["job"])
        if was is None:
            failures.append(f"{row['job']}: not in the baseline (record it)")
            continue
        now_total = row["slicers"]["hfw"]["total"]
        was_total = was["slicers"]["hfw"]["total"]
        if not all(math.isfinite(v) and v > 0 for v in (now_total, was_total)):
            failures.append(f"{row['job']}: invalid HFW total {now_total} or baseline {was_total}")
            continue
        moved = (now_total - was_total) / was_total * 100.0
        state = "ok"
        if abs(moved) > drift * 100.0:
            state = "MOVED"
            failures.append(
                f"{row['job']}: this engine's own total moved {moved:+.2f} % "
                f"({was_total:.1f} -> {now_total:.1f} mm3), tolerance {drift * 100.0:.1f} %"
            )
        summary = f"  {row['job']:<18} hfw {now_total:>10.1f} (was {was_total:>10.1f}, {moved:+6.2f} %)"
        if hfw_only:
            print(f"{summary}  {state}")
            continue
        missing = was["slicers"].keys() - row["slicers"].keys()
        if missing:
            failures.append(f"{row['job']}: missing reference output: {', '.join(sorted(missing))}")
            state = "MISSING"
        gap_moved = row["gap_percent"] - was["gap_percent"]
        if abs(gap_moved) > drift * 100.0:
            state = "DRIFT"
            failures.append(
                f"{row['job']}: the gap to the references moved {gap_moved:+.2f} points "
                f"({was['gap_percent']:+.2f} -> {row['gap_percent']:+.2f} %), "
                f"tolerance {drift * 100.0:.1f}"
            )
        print(f"{summary}  gap {row['gap_percent']:+6.2f} % (was {was['gap_percent']:+6.2f})  {state}")
    return failures


def main():
    parser = argparse.ArgumentParser(description=__doc__,
                                     formatter_class=argparse.RawDescriptionHelpFormatter)
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--record", action="store_true", help="slice and write the baseline")
    mode.add_argument("--check-hfw", action="store_true", help="check HFW totals without running other slicers")
    mode.add_argument("--check", action="store_true", help="compare all slicers to the baseline")
    mode.add_argument("--show", action="store_true", help="print the baseline, slice nothing")
    parser.add_argument("--jobs", default=os.path.join(HERE, "corpus", "jobs.toml"))
    parser.add_argument("--baseline", default=BASELINE)
    parser.add_argument("--hfw", default=os.path.join(HERE, "target", "release", "hfw-cli"))
    parser.add_argument("--orca", default="orca-slicer")
    parser.add_argument("--prusa", default="prusa-slicer")
    parser.add_argument("--profile", default=os.path.join(HERE, "profiles", "voron_klipper.cfg"))
    parser.add_argument("--tolerance", type=float, default=0.10,
                        help="fractional tolerance from the reference mean")
    parser.add_argument("--drift", type=float, default=0.01,
                        help="fractional tolerance against the recorded baseline")
    parser.add_argument("--work", default=None, help="where to keep the slicer logs")
    args = parser.parse_args()

    if args.show:
        with open(args.baseline) as handle:
            rows = json.load(handle)["jobs"]
        show(rows, args.tolerance)
        return 0

    print(f"corpus: {args.jobs}")
    rows = run(args.jobs, args)
    if not rows:
        print("corpus FAIL: could not measure the full job list", file=sys.stderr)
        return 2
    over = [] if args.check_hfw else show(rows, args.tolerance)

    if args.record:
        payload = {
            "recorded_by": "scripts/corpus.py --record",
            "hfw": args.hfw,
            "profile": os.path.basename(args.profile),
            "tolerance": args.tolerance,
            "jobs": rows,
        }
        with open(args.baseline, "w") as handle:
            json.dump(payload, handle, indent=1, sort_keys=True)
            handle.write("\n")
        print(f"wrote {args.baseline}")
        if over:
            print(f"note: {len(over)} job(s) are beyond the tolerance and are recorded as they are")
        return 0

    with open(args.baseline) as handle:
        baseline = json.load(handle)["jobs"]
    failures = check(rows, baseline, args.drift, hfw_only=args.check_hfw)
    failures += [f"{row['job']}: {row['gap_percent']:+.2f} % is beyond the "
                 f"{row['band'] * 100.0:.0f} % tolerance" for row in over]
    print()
    if failures:
        for failure in failures:
            print(f"corpus FAIL: {failure}")
        return 1
    print("corpus PASS: HFW totals within recorded drift tolerance" if args.check_hfw
          else "corpus PASS: every job is where it was recorded")
    return 0


if __name__ == "__main__":
    sys.exit(main())
