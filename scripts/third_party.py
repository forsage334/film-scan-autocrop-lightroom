#!/usr/bin/env python3
"""Writes AutoCrop.lrplugin/THIRD_PARTY_LICENSES.txt: the licence texts of the Rust crates
that end up in the engine binary. Run by scripts/build.sh (needs `cargo` and fetched crates)."""
import json, os, subprocess, sys, hashlib

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OUT = os.path.join(ROOT, "AutoCrop.lrplugin", "THIRD_PARTY_LICENSES.txt")

meta = json.loads(subprocess.run(
    ["cargo", "metadata", "--format-version", "1", "--locked"],
    cwd=os.path.join(ROOT, "engine"), capture_output=True, text=True, check=True).stdout)
pk = {p["id"]: p for p in meta["packages"]}
nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
root = next(p["id"] for p in meta["packages"] if p["name"] == "autocrop")

seen, stack = set(), [root]
while stack:
    i = stack.pop()
    if i in seen:
        continue
    seen.add(i)
    for d in nodes[i]["deps"]:
        if any(k.get("kind") in (None, "build") for k in d["dep_kinds"]):
            stack.append(d["pkg"])
seen.discard(root)

by_text, listing = {}, []
for i in sorted(seen, key=lambda i: (pk[i]["name"], pk[i]["version"])):
    p = pk[i]
    d = os.path.dirname(p["manifest_path"])
    files = sorted(f for f in os.listdir(d) if f.upper().startswith(("LICENSE", "LICENCE", "COPYING", "NOTICE", "UNLICENSE")))
    if not files:
        sys.exit(f"no licence file in {p['name']} {p['version']}")
    listing.append(f"{p['name']} {p['version']}  ({p.get('license') or 'see files'})  {p.get('repository') or ''}".rstrip())
    for f in files:
        text = open(os.path.join(d, f), encoding="utf-8", errors="replace").read().strip()
        by_text.setdefault(text, []).append(f"{p['name']} {p['version']}")

out = ["AutoCrop uses the following open-source Rust libraries in its detection engine.",
       "Their licences require that these notices accompany the program.",
       "", "Libraries", "=========", ""] + listing + ["", "Licence texts", "============="]
for text, users in sorted(by_text.items(), key=lambda kv: kv[1][0]):
    out += ["", "-" * 72, "Used by: " + ", ".join(users), "-" * 72, "", text]
open(OUT, "w", encoding="utf-8").write("\n".join(out) + "\n")
print(f"wrote {OUT}: {len(listing)} libraries, {len(by_text)} distinct licence texts")
