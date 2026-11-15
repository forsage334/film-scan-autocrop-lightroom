#!/usr/bin/env python3
"""Prints the plug-in version (major.minor.revision.build) from AutoCrop.lrplugin/Info.lua."""
import os
import re
import sys

INFO = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "AutoCrop.lrplugin", "Info.lua")


def version():
    text = open(INFO, encoding="utf-8").read()
    m = re.search(r"VERSION\s*=\s*\{([^}]*)\}", text)
    if not m:
        sys.exit("no VERSION in " + INFO)
    parts = []
    for key in ("major", "minor", "revision", "build"):
        n = re.search(key + r"\s*=\s*(\d+)", m.group(1))
        if not n:
            sys.exit("VERSION has no " + key)
        parts.append(n.group(1))
    return ".".join(parts)


if __name__ == "__main__":
    print(version())
