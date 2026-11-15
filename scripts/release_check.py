#!/usr/bin/env python3
"""Checks that the current commit can be released as tag v<version> (changes nothing).

    scripts/release_check.py <version>
"""
import os
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))


def git(*args, check=True):
    r = subprocess.run(["git", *args], cwd=ROOT, capture_output=True, text=True)
    if check and r.returncode != 0:
        sys.exit("git " + " ".join(args) + " failed: " + r.stderr.strip())
    return r


def main():
    if len(sys.argv) != 2 or not sys.argv[1]:
        sys.exit("usage: release_check.py <version>")
    version = sys.argv[1]
    tag = "v" + version
    print(f"Checking release {tag} ...")

    problems = []
    branch = git("rev-parse", "--abbrev-ref", "HEAD").stdout.strip()
    if branch != "main":
        problems.append(f"not on main (on {branch})")

    dirty = git("status", "--porcelain").stdout.strip()
    if dirty:
        problems.append("uncommitted changes, commit them first:\n" + dirty)

    git("fetch", "-q", "origin", "main", "--tags", check=False)
    local = git("rev-parse", "HEAD").stdout.strip()
    remote = git("rev-parse", "origin/main", check=False).stdout.strip()
    if local != remote:
        problems.append("main is not pushed (or origin has newer commits): push first")

    local_tag = git("rev-parse", "-q", "--verify", f"refs/tags/{tag}", check=False)
    remote_tag = git("ls-remote", "--tags", "origin", f"refs/tags/{tag}", check=False).stdout.strip()
    if local_tag.returncode == 0 or remote_tag:
        problems.append(f"tag {tag} already exists: raise the build number in AutoCrop.lrplugin/Info.lua")

    changelog = open(os.path.join(ROOT, "CHANGELOG.md"), encoding="utf-8").read().splitlines()
    if f"## {version}" not in changelog:
        problems.append(f"CHANGELOG.md has no '## {version}' section")

    if problems:
        print("NOT READY:")
        for p in problems:
            print("  - " + p)
        sys.exit(1)
    print(f"ok: {tag} on {local[:7]}")


if __name__ == "__main__":
    main()
