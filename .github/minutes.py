#!/usr/bin/env python3
"""How long the tests take, read from the logs of runs of CI, as minutes.json for parts.py:

    python3 .github/minutes.py <number of a run> ... > /tmp/minutes.json && mv /tmp/minutes.json .github/minutes.json

Name some of the last runs of the main line that went through. Of the test programs it says what is usual, the middle of them. Of whole devices it
keeps the longest, also from what it knew before: what a run has to do for them hangs on what has changed, and one that has to do all of it is the one that takes long.
Only whether the machines are done at about the same time hangs on these numbers. It asks GitHub through `gh`."""
import datetime
import json
import re
import statistics
import subprocess
import sys

import parts

LINE = re.compile(r"^\ufeff?(\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d)\.(\d+)Z ?(.*)$")
RUNNING = re.compile(r"^\s+Running (?:unittests )?(\S+) \(|^\s+(Doc-tests) ")
PASSED = re.compile(r"^test (\w+) \.\.\. ok$")
BUILT = re.compile(r"^\s+Finished .* target\(s\) in (?:(\d+)m )?([\d.]+)s$")
DEVICE = re.compile(r"^(\d+) s  ([\w./-]+)$")
DONE = re.compile(r"^test result: .* finished in ([\d.]+)s$")


def lines(log):
    """What was said, with its time in seconds."""
    for line in log.split("\n"):
        if found := LINE.match(line.rstrip("\r")):
            at = datetime.datetime.fromisoformat(found[1] + "+00:00").timestamp() + float("0." + found[2])
            yield at, re.sub(r"\x1b\[[0-9;]*m", "", found[3])


def read(log):
    """Minutes of the test programs in the order in which they ran, of building them, of single tests and of the devices of packages."""
    ran, built, single, devices, name = [], 0.0, {}, {}, None
    begun = 0.0
    for at, said in lines(log):
        if found := RUNNING.match(said):
            # Unit tests and examples in the documents run together.
            name, begun = re.sub(r"^tests/|\.rs$", "", found[1]) if (found[1] or "").startswith("tests/") else parts.REST, at
        elif found := DONE.match(said):
            # Its own clock: what ran beside another program is told when it is done.
            ran.append((name, float(found[1]) / 60))
        elif found := PASSED.match(said):
            single[found[1]] = (at - begun) / 60
        elif found := BUILT.match(said):
            built += int(found[1] or 0) + float(found[2]) / 60
        elif found := DEVICE.match(said):
            devices[found[2]] = int(found[1])
    return ran, built, single, devices


def longest(*tables):
    return {n: max(t.get(n, 0) for t in tables) for n in sorted({n for t in tables for n in t})}


def gathered(logs, crates_of, before):
    """The table from the logs of several runs: each a list of a part and its log. `crates_of` says whose tests a part holds,
    `before` is the table until now."""
    tests, builds, templates, packages, fixed = {}, {}, {}, {}, {}
    for run in logs:
        here = {}
        for part, log in run:
            ran, built, single, devices = read(log)
            crates, seen = crates_of(part), {}
            builds.setdefault(part, []).append(built)
            if not crates:
                fixed.setdefault(part, []).append(sum(minutes for _, minutes in ran))
            for name, minutes in ran:
                # Programs of the same name come in the order of their crates.
                owners = [c for c in crates if name == parts.REST or name in parts.programs(c)]
                if not owners:
                    continue
                count = seen[name] = seen.get(name, -1) + 1
                crate = owners[min(count, len(owners) - 1)] if name != parts.REST else owners[0]
                here.setdefault(crate, {}).setdefault(name, 0.0)
                # Every machine for packages runs a share of this one.
                here[crate][name] = max(here[crate][name], minutes) if name == parts.PACKAGES else here[crate][name] + minutes
            if part.startswith("templates"):
                for name, minutes in single.items():
                    templates[name] = max(templates.get(name, 0), minutes)
            for name, seconds in devices.items():
                packages[name] = max(packages.get(name, 0), seconds)
        for crate, some in here.items():
            for name, minutes in some.items():
                tests.setdefault(crate, {}).setdefault(name, []).append(minutes)
    usual = {c: {n: round(statistics.median(m), 1) for n, m in sorted(t.items()) if statistics.median(m) >= 0.5} for c, t in sorted(tests.items())}
    return {
        "tests": {c: t for c, t in usual.items() if t},
        "build": {p: round(statistics.median(m), 1) for p, m in sorted(builds.items())},
        "parts": {p: round(statistics.median(m), 1) for p, m in sorted(fixed.items()) if not p.startswith("templates")},
        "templates": longest(before["templates"], {n: round(m, 1) for n, m in templates.items()}),
        "packages": longest(before["packages"], packages),
    }


def main(runs):
    def ask(path):
        return subprocess.run(["gh", "api", f"repos/{{owner}}/{{repo}}/actions/{path}"], capture_output=True, text=True, check=True).stdout

    known = {p["part"]: p["crates"] for p in parts.everything()}
    logs = []
    for run in runs:
        jobs = json.loads(ask(f"runs/{run}/jobs?per_page=100"))["jobs"]
        logs.append([(j["name"], ask(f"jobs/{j['id']}/logs")) for j in jobs if j["name"] in known])
    print(json.dumps(gathered(logs, lambda part: known[part], parts.KNOWN), indent=1))


if __name__ == "__main__":
    main(sys.argv[1:])
