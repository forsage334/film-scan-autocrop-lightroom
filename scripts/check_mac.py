#!/usr/bin/env python3
"""Checks a macOS engine without a Mac: is it made for both kinds of Mac, does it start on macOS 11,
does it need nothing but the system library, and is its signature right? Apple silicon refuses to run
a program whose signature is missing or no longer fits the file.

    scripts/check_mac.py <engine>
"""
import hashlib
import struct
import sys

CPUS = {0x01000007: "Intel", 0x0100000C: "Apple silicon"}
NEWEST = (11, 0)   # the engine must not ask for a newer macOS than this
SYSTEM = ["/usr/lib/libSystem.B.dylib"]


def halves(data):
    if data[:4] != b"\xca\xfe\xba\xbe":
        sys.exit("not a program for both kinds of Mac")
    for i in range(struct.unpack(">I", data[4:8])[0]):
        cpu, _, start, size, _ = struct.unpack(">5I", data[8 + 20 * i:28 + 20 * i])
        yield CPUS.get(cpu, hex(cpu)), data[start:start + size]


def signature_fits(prog, start):
    """The signature holds a SHA-256 for every page of the program."""
    if struct.unpack(">I", prog[start:start + 4])[0] != 0xFADE0CC0:
        return False
    for i in range(struct.unpack(">I", prog[start + 8:start + 12])[0]):
        kind, at = struct.unpack(">2I", prog[start + 12 + 8 * i:start + 20 + 8 * i])
        if kind == 0:
            d = prog[start + at:]
            hashes, _, _, count, limit = struct.unpack(">5I", d[16:36])
            size, page = d[36], 1 << d[39]
            return limit == start and count == -(-limit // page) and all(
                hashlib.sha256(prog[k * page:min((k + 1) * page, limit)]).digest()[:size]
                == d[hashes + k * size:hashes + (k + 1) * size] for k in range(count))
    return False


def look(prog):
    libs, needs, signed, at = [], None, False, 32
    for _ in range(struct.unpack("<I", prog[16:20])[0]):
        cmd, size = struct.unpack("<2I", prog[at:at + 8])
        part = prog[at:at + size]
        if cmd in (0xC, 0x80000018, 0x8000001F):    # libraries
            libs.append(part[struct.unpack("<I", part[8:12])[0]:].split(b"\0")[0].decode())
        elif cmd in (0x24, 0x32):                   # minimum macOS, old and new form
            v = struct.unpack("<I", part[8:12] if cmd == 0x24 else part[12:16])[0]
            needs = (v >> 16, v >> 8 & 255)
        elif cmd == 0x1D:
            signed = signature_fits(prog, struct.unpack("<I", part[8:12])[0])
        at += size
    return libs, needs, signed


def main():
    if len(sys.argv) != 2:
        sys.exit("usage: check_mac.py <engine>")
    found, problems = [], []
    for cpu, prog in halves(open(sys.argv[1], "rb").read()):
        libs, needs, signed = look(prog)
        found.append(cpu)
        print(f"{cpu}: needs macOS {'.'.join(map(str, needs or ('?',)))}, libraries {', '.join(libs)}, "
              f"signature {'fits' if signed else 'does not fit'}")
        if needs is None or needs > NEWEST:
            problems.append(f"{cpu}: asks for a newer macOS than {NEWEST[0]}.{NEWEST[1]}")
        if libs != SYSTEM:
            problems.append(f"{cpu}: needs other libraries than the system library")
        if not signed:
            problems.append(f"{cpu}: the signature is missing or does not fit")
    if sorted(found) != sorted(CPUS.values()):
        problems.append("must be made for Intel and Apple silicon, is for " + ", ".join(found))
    if problems:
        sys.exit("\n".join(problems))
    print("ok")


if __name__ == "__main__":
    main()
