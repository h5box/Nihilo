#!/usr/bin/env python3
"""What clang made for the tests stays from one run of CI to the next, and nothing that the run did not use.

    kept.py begin <cache>
    kept.py end <cache>

Nearly all the time of a test that plays a device goes into compiling the simulator, which most changes leave as it is. Its objects
lie in NIHILO_CACHE under the hash of everything that went into them, so that one of last week is as good as one of today. Without
`end` they would grow for ever: it throws away whatever nobody asked for since `begin`, and what a program computed, which is named
after that very program and of no use to the next one.
"""
import os
import pathlib
import shutil
import sys
import time

# A file counts as used when somebody has touched it since `begin`; `nihilo` touches what is older than a day.
LONG_AGO = 2 * 24 * 3600


def inside(top):
    return [top, *(p for p in top.rglob("*") if not p.is_symlink())] if top.is_dir() else [top]


def is_of_a_program(top):
    """Results lie one directory deeper, in one that has the hash of the program for a name."""
    return top.is_dir() and any(p.is_dir() and len(p.name) == 64 and set(p.name) <= set("0123456789abcdef") for p in top.iterdir())


def begin(cache):
    cache.mkdir(parents=True, exist_ok=True)
    then = time.time() - LONG_AGO
    count = 0
    for top in cache.iterdir():
        for p in inside(top):
            os.utime(p, (then, then))
        count += 1
    # Whatever is younger than this has been used.
    (cache / "began").touch()
    print(f"{count} things from earlier runs")


def end(cache):
    began = (cache / "began").stat().st_mtime
    kept, gone, size = 0, 0, 0
    for top in sorted(cache.iterdir()):
        files = inside(top)
        if top.name == "began" or is_of_a_program(top) or max(p.stat().st_mtime for p in files) < began:
            shutil.rmtree(top) if top.is_dir() else top.unlink()
            gone += 1
            continue
        kept += 1
        size += sum(p.stat().st_size for p in files if p.is_file())
    print(f"{kept} things for the next run, {size / 1e6:.0f} MB; {gone} thrown away")


if __name__ == "__main__":
    {"begin": begin, "end": end}[sys.argv[1]](pathlib.Path(sys.argv[2]))
