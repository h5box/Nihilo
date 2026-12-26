#!/usr/bin/env python3
"""Says which tests a push needs, as a matrix for ci.yml.

    parts.py <branch> <commit of the main line>

`main` and the main line, where branches are merged, get everything. Any other branch gets one machine and
on it only the crates and packages that it touched itself; whom else it breaks, the merge finds.
"""
import json
import pathlib
import subprocess
import sys

EVERYTHING = ("main", "claude/trusting-ride-beymu0")

# What runs side by side, each part on a machine of its own. "" is the program, whose tests
# are the longest and stand apart.
PARTS = {
    "language, board and decompiler": ["ir", "lang", "check", "geom", "fab", "decompile"],
    "heat, attacks and production test": ["physics", "lab"],
    # A new crate comes here by itself.
    "case and bodies": ["mech"],
}
# Test programs of the program: `chain` plays whole devices from source to factory.
CHAIN = ["chain", "import", "operator", "templates"]
# Tests of half an hour, which are ignored elsewhere: a motor calibrated by the tool and the firmware of its maker, and a
# whole arm beside MuJoCo.
LONG = {"foreign firmware": "moteus", "whole arm": "arm6"}
# Test programs of the simulator with the most to do, about half of its time: the drivers and libraries of whole chips.
CHIPS = ["drivers", "models", "krc", "machine_bus", "stm32_library"]
# Libraries and a firmware by others, built and played as they are. ci.yml fetches them for this part only.
FETCHED = ["esp_idf", "odrive", "pico", "tinyusb"]
PACKAGES = "packages"
# Machines that share the devices of the registry, the longest of all.
SHARES = 3

TEST = "cargo test --locked --no-fail-fast"
# What a test that passes has said: ci.yml looks whether it had what it compares with.
SAY = " -- --show-output"


def crates():
    """Short names of all crates in the workspace."""
    return sorted(p.parent.name.removeprefix("nihilo").removeprefix("-") for p in pathlib.Path("crates").glob("*/Cargo.toml"))


def programs(crate="nihilo"):
    """Test programs of a crate, by default of the program."""
    return sorted(p.stem for p in pathlib.Path("crates", crate, "tests").glob("*.rs"))


def named(some):
    return " ".join(f"-p nihilo-{c}" for c in some)


def of_program(tests, more="", crate="nihilo"):
    return f"{TEST} -p {crate}{more} " + " ".join(f"--test {t}" for t in tests) + SAY


def everything():
    known = [c for c in crates() if c]
    placed = {c for part in PARTS.values() for c in part} | {"native"}
    parts = {k: list(v) for k, v in PARTS.items()}
    parts["case and bodies"] += [c for c in known if c not in placed]
    include = [{"part": name, "run": f"{TEST} {named(members)}{SAY}"} for name, members in parts.items()]
    native = programs("nihilo-native")
    quick, chips = [t for t in native if t not in CHIPS + FETCHED], [t for t in native if t in CHIPS]
    doc = f"{TEST} -p nihilo-native --doc{SAY}"
    include.append({"part": "simulator", "run": both([of_program(quick, " --lib --bins", "nihilo-native"), doc])})
    include.append({"part": "simulator, chips", "run": of_program(chips, crate="nihilo-native")})
    include.append({"part": "libraries by others", "run": of_program(FETCHED, crate="nihilo-native")})
    chain = [t for t in programs() if t in CHAIN]
    rest = [t for t in programs() if t not in CHAIN + [LONG["foreign firmware"], PACKAGES]]
    include.append({"part": "whole chain", "run": of_program(chain)})
    for name, test in LONG.items():
        include.append({"part": name, "run": f"{TEST} --release -p nihilo --test {test}{SAY} --include-ignored"})
    # Boards that the router once did not finish: a quarter of an hour, ignored elsewhere too.
    include.append({"part": "hard boards", "run": f"{TEST} --release -p nihilo-fab --test hard{SAY} --include-ignored"})
    include.append({"part": "program", "run": both([of_program(rest, " --lib --bins"), f"{TEST} -p nihilo --doc{SAY}"])})
    if PACKAGES in programs():
        for i, some in enumerate(shares(), 1):
            include.append({"part": f"packages {i}", "run": f"NIHILO_PACKAGES={','.join(some)} {of_program([PACKAGES])}"})
    return include


def shares():
    """Every directory of the registry in one of the shares, with about as many devices in each."""
    out = [[0, []] for _ in range(SHARES)]
    dirs = [d for d in pathlib.Path("registry").iterdir() if d.is_dir()]
    devices = {d.name: 1 + sum(1 for _ in d.rglob("nihilo.toml")) + sum(1 for _ in d.rglob("wrong/*.nhl")) for d in dirs}
    for name in sorted(devices, key=lambda n: (-devices[n], n)):
        least = min(out, key=lambda o: o[0])
        least[0] += devices[name]
        # A package may be the directory itself.
        least[1] += [f"{name}/"] + ([name] if pathlib.Path("registry", name, "package.nhl").is_file() else [])
    return [names for _, names in out]


def both(commands):
    """All of them, also after one that fails."""
    return "bad=0; " + "; ".join(f"{{ {c}; }} || bad=1" for c in commands) + "; exit $bad"


def touched(files):
    """Commands that test what these files belong to."""
    if any(f.startswith(".github/") for f in files):
        return None
    known, own, tests, packages = crates(), set(), set(), set()
    for f in files:
        above = f.split("/")
        if above[0] == "crates" and len(above) > 2:
            own.add(above[1].removeprefix("nihilo").removeprefix("-"))
            if above[1:3] == ["nihilo", "tests"]:
                tests.add(pathlib.Path(above[3]).stem)
        elif above[0] == "registry" and len(above) > 2:
            path = "/".join(above[1:3] if len(above) > 3 else above[1:2])
            # A package that is gone has no tests.
            if pathlib.Path("registry", path).is_dir():
                packages.add(path)
    commands = []
    if some := sorted((own - {""}) & set(known)):
        commands.append(f"{TEST} {named(some)}{SAY}")
    if "" in own:
        quick = [t for t in programs() if t in tests or t not in CHAIN + [PACKAGES, "view"]]
        commands.append(of_program(quick, " --lib --bins"))
    # Unless it runs with all of them above.
    if packages and PACKAGES in programs() and not ("" in own and PACKAGES in tests):
        commands.append(f"NIHILO_PACKAGES={','.join(sorted(packages))} {of_program([PACKAGES])}")
    # Models are tried on a bench, too, whoever may own it.
    if packages and "native" not in own and any(f.startswith("registry/") and f.endswith((".c", ".h")) for f in files):
        commands.append(f"{TEST} -p nihilo-native --test models --test bench_packages{SAY}")
    # The one that reads all packages and all examples of the documents.
    if "lang" not in own and (packages or any(f.startswith(("docs/", "examples/")) for f in files)):
        commands.append(f"{TEST} -p nihilo-lang --test guide{SAY}")
    return commands


def changed(line):
    """Files that differ since this branch left the other one, None if they have nothing in common."""
    base = subprocess.run(["git", "merge-base", line, "HEAD"], capture_output=True, text=True)
    if base.returncode != 0:
        return None
    diff = ["git", "diff", "--name-only", base.stdout.strip(), "HEAD"]
    return subprocess.run(diff, capture_output=True, text=True, check=True).stdout.split("\n")[:-1]


def main(branch, main_line):
    include = everything()
    if branch not in EVERYTHING:
        # What a branch has from the main line is tested there.
        files = changed(main_line)
        commands = None if files is None else touched(files)
        if commands is not None:
            include = [{"part": "what it touched", "run": both(commands)}] if commands else []
    print(json.dumps({"include": include}))


if __name__ == "__main__":
    main(*sys.argv[1:])
