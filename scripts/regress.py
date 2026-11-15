#!/usr/bin/env python3
"""Regression check of the detection engine on real scans.

    scripts/regress.py            compare the engine's result for every scan in samples/ with
                                  samples/expected.json and report differences (exit 1 if any)
    scripts/regress.py --update   accept the current results as the new expected values

The scans live in samples/good (known to be cropped correctly); scans with problems go in other
folders (samples/cropissues, ...) and move to samples/good once they crop correctly.
Only use --update after looking at the overlays (scripts/regress.py --overlays DIR) and
confirming that the results are right. samples/ is private and not committed.
"""
import argparse, json, os, subprocess, sys, tempfile, glob

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
SAMPLES = os.path.join(ROOT, "samples")
EXPECTED = os.path.join(SAMPLES, "expected.json")
SKIP_DIRS = ("error_output", "test", "external")
EXTS = (".jpg", ".jpeg", ".png", ".tif", ".tiff")
OPTIONS = {"aspect": 1.5, "margin": 0.0}
TOL_POS, TOL_ANGLE = 0.012, 0.35   # normalised centre/size, degrees


def engine():
    # the fresh `cargo build --release` first, then the one packed into the plug-in
    for p in (os.path.join(ROOT, "engine/target/release/autocrop"),
              os.path.join(ROOT, "AutoCrop.lrplugin/bin/mac/autocrop")):
        if os.path.exists(p):
            return p
    sys.exit("engine binary not found: run scripts/build.sh")


def scans():
    """The accepted scans: samples/good if it exists, otherwise the scans directly in samples/."""
    base = os.path.join(SAMPLES, "good")
    if not os.path.isdir(base):
        base = SAMPLES
    out = []
    for dirpath, dirnames, files in os.walk(base):
        dirnames[:] = [d for d in dirnames if not d.lower().startswith(SKIP_DIRS)]
        for f in files:
            if f.lower().endswith(EXTS):
                out.append(os.path.relpath(os.path.join(dirpath, f), SAMPLES))
    return sorted(out)


def run(overlays=None):
    files = scans()
    if not files:
        sys.exit("no scans in samples/")
    with tempfile.TemporaryDirectory() as tmp:
        manifest = os.path.join(tmp, "m.json")
        result = os.path.join(tmp, "r.json")
        json.dump({"options": OPTIONS,
                   "images": [{"id": f, "path": os.path.join(SAMPLES, f)} for f in files]},
                  open(manifest, "w"))
        cmd = [engine(), "detect", "--manifest", manifest, "--out", result]
        if overlays:
            cmd += ["--debug-dir", overlays]
        subprocess.run(cmd, check=True)
        return {r["id"]: r for r in json.load(open(result))["results"]}


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--update", action="store_true")
    ap.add_argument("--overlays", metavar="DIR", help="also write overlay images")
    args = ap.parse_args()
    got = run(args.overlays)
    keys = ("cx", "cy", "w", "h", "angle")
    cur = {k: ({x: round(v[x], 4) for x in keys} | {"ok": True}) if v["ok"] else {"ok": False}
           for k, v in got.items()}
    if args.update:
        json.dump(cur, open(EXPECTED, "w"), indent=1, sort_keys=True)
        print(f"wrote {len(cur)} expected results to {EXPECTED}")
        return 0
    if not os.path.exists(EXPECTED):
        sys.exit("no samples/expected.json yet: check the results, then run with --update")
    exp = json.load(open(EXPECTED))
    bad = 0
    for k in sorted(set(cur) | set(exp)):
        if k not in exp:
            print(f"NEW      {k}"); bad += 1; continue
        if k not in cur:
            print(f"MISSING  {k}"); bad += 1; continue
        a, b = exp[k], cur[k]
        if a["ok"] != b["ok"]:
            print(f"STATUS   {k}: expected ok={a['ok']}, got ok={b['ok']}"); bad += 1; continue
        if not a["ok"]:
            continue
        d = {x: abs(a[x] - b[x]) for x in keys}
        if max(d[x] for x in ("cx", "cy", "w", "h")) > TOL_POS or d["angle"] > TOL_ANGLE:
            diff = " ".join(f"{x} {a[x]:.3f}->{b[x]:.3f}" for x in keys if d[x] > (TOL_ANGLE if x == "angle" else TOL_POS))
            print(f"CHANGED  {k}: {diff}"); bad += 1
    print(f"{len(cur)} scans, {bad} difference(s)")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
