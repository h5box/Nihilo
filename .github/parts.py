#!/usr/bin/env python3
"""Says which tests a push needs, as a matrix for ci.yml.

    parts.py <branch> <commit of the main line>

`main` and the main line, where branches are merged, get everything. Any other branch gets one machine and
on it only the crates and packages that it touched itself; whom else it breaks, the merge finds.
"""
import json
import pathlib
import re
import shlex
import subprocess
import sys

EVERYTHING = ("main", "claude/trusting-ride-beymu0")

# What runs side by side, each part on a machine of its own. GitHub lends twenty at a time and a board that is judged there
# holds one for hours: so there are few parts, and all take about as long as each other.
# "" is the program, whose tests are the longest and stand apart, like those of the simulator. A new crate comes to the last one by itself.
ATTACKS, BOARDS, LANGUAGE = ["lab"], ["decompile", "fab"], ["ir", "lang", "check", "geom", "physics", "mech"]
# Test programs of the program that play whole devices from source to factory; whoever changes the program runs them last.
TEMPLATES = "templates"
CHAIN = ["chain", "import", "operator", TEMPLATES]
# By a program that is optimised: a motor calibrated by the tool and the firmware of its maker, which takes half an hour and
# is ignored elsewhere,
FOREIGN = "moteus"
# every example checked, and the blind ones played,
EXAMPLES = "examples"
# and a whole arm beside MuJoCo, which is ignored elsewhere; its other tests run with the rest of the program as well.
ARM = "arm6"
# Test program of the simulator that plays every case of every chip: each machine gets some of the chips.
DRIVERS = "drivers"
# Libraries and a firmware by others, built and played as they are. ci.yml fetches them for this part only.
FETCHED = ["am32", "at32m41x_library", "at32m41x_motor", "esp_idf", "odrive", "pico", "tinyusb", "vesc"]
PACKAGES = "packages"
# The one of its tests that each machine does for its own packages; the others are done once, for all.
DEVICES = "devices_do_what_their_datasheets_say"
# Whole devices from source to factory, and the device beside each package: hours if they are played from nothing. What such a test wants to
# know is whether the device still passes; so what lies under the text of the crates that worked it out, and under all that was said to a simulation, stays from one run to the
# next. One talk of seven is asked again and compared (S053), and every night all of it is worked out from nothing.
AGAIN = 'NIHILO_CACHE="$NIHILO_COMPILED/results" NIHILO_CACHE_MB=1500 NIHILO_ANSWERS=check=7'
# Looks at what is compiled again and what is not, so it cannot share NIHILO_COMPILED with anybody.
ALONE = "firmware_build"
# Measure the device against the clock: nothing else is at work meanwhile.
CLOCK = ["dev", "live"]
# Machines for the simulator, for boards, for attacks, for the program without and with packages of the registry, and for the templates.
SIMULATOR, BOARD, ATTACKERS, PROGRAM, SHARES, FACTORIES = 2, 2, 2, 4, 2, 4
# Unit tests, and the examples in the documents, among the names of test programs.
REST = "--lib"
# What minutes.py has read from the logs of CI: minutes of the test programs that take longer than half a one, minutes until they are built, minutes of parts that
# are always the same, minutes of the templates and seconds of the devices of the packages, both if all is played from nothing. Only whether the machines are done at
# about the same time hangs on it.
KNOWN = json.loads(pathlib.Path(__file__).with_name("minutes.json").read_text())
# Of a machine until it can build, and of a test program of which nothing is known.
SETUP, SHORT = 2.0, 0.1

TEST = "cargo test --locked --no-fail-fast"
OWN = "env -u NIHILO_COMPILED"
# What a test that passes has said: ci.yml looks whether it had what it compares with.
SAY = " -- --show-output"


def crates():
    """Short names of all crates in the workspace."""
    return sorted(p.parent.name.removeprefix("nihilo").removeprefix("-") for p in pathlib.Path("crates").glob("*/Cargo.toml"))


def programs(crate=""):
    """Test programs of a crate, by default of the program."""
    return sorted(p.stem for p in pathlib.Path("crates", package(crate), "tests").glob("*.rs"))


def named(some):
    return " ".join(f"-p nihilo-{c}" for c in some)


def of_program(tests, more="", crate="nihilo"):
    return f"{TEST} -p {crate}{more} " + " ".join(f"--test {t}" for t in tests) + SAY


def shared(costs, machines):
    """The names of `costs` in as many lists as there are machines, which take about as long as each other; the longest come first."""
    out = [[0, []] for _ in range(machines)]
    for name in sorted(costs, key=lambda n: (-costs[n], n)):
        least = min(out, key=lambda o: o[0])
        least[0] += costs[name]
        least[1].append(name)
    return [names for _, names in out]


def package(crate):
    return f"nihilo-{crate}".removesuffix("-")


def usual(crates, names):
    """Minutes of test programs, several of the same name together."""
    known = [KNOWN["tests"].get(c, {}) for c in crates]
    return {n: max(SHORT, sum(k.get(n, 0) for k in known)) for n in names}


def chosen(crates, names):
    """Commands for some test programs of these crates."""
    if PACKAGES in names and crates == [""]:
        # Each machine does the devices of its own packages.
        others = [n for n in names if n != PACKAGES]
        return (chosen(crates, others) if others else []) + [f"{of_program([PACKAGES])} --skip {DEVICES}"]
    return with_all(crates, names)


def with_all(crates, names):
    """Always with all of the crates, or cargo builds what they need once more in another way."""
    which = " ".join(f"-p {package(c)}" for c in crates)
    tests = " ".join(["--lib --bins"] * (REST in names) + [f"--test {n}" for n in names if n != REST])
    return [f"{TEST} {which} {tests}{SAY}"] * bool(tests) + [f"{TEST} {which} --doc{SAY}"] * (REST in names)


def beside(crates, names, costs, more=()):
    """A program of tests begins while the longest tests of others are still at work, see beside.py. The long ones come first, and those that take less than
    half a minute together."""
    small = [n for n in names if costs[n] < 0.5 and n not in CLOCK]
    large = sorted((n for n in names if n not in small), key=lambda n: (n not in CLOCK, -costs[n], n))
    items = [("alone: " if n in CLOCK else "") + c for n in large for c in chosen(crates, [n])]
    # Whatever more there is, packages from nothing, may be the longest of all: it begins after those that want to be alone.
    clock = sum(n in CLOCK for n in large)
    items[clock:clock] = more
    items += chosen(crates, small) if small else []
    which = " ".join(f"-p {package(c)}" for c in crates)
    first = " ".join(["--lib --bins"] * (REST in names) + [f"--test {n}" for n in sorted(names) if n != REST] + [f"--test {PACKAGES}"] * bool(more))
    return f"{TEST} {which} --no-run {first} && python3 .github/beside.py " + " ".join(shlex.quote(i) for i in items)


def chips(machines):
    """The chips of the test of the drivers, in turn."""
    text = pathlib.Path(f"crates/nihilo-native/tests/{DRIVERS}.rs").read_text()
    names = re.findall(r'^    Chip \{\n        name: "([^"]+)",$', text, re.MULTILINE)
    # Nobody else would notice a chip that nobody plays.
    assert len(names) == text.count("name: \""), "drivers.rs names its chips in another way now"
    return [names[i::machines] for i in range(machines)]


def templates(machines):
    """What `nihilo init` begins with, each of which goes through the whole of `fab`. Those of one machine are played side by side."""
    names = re.findall(r"^#\[test\]\nfn (\w+)\(\) \{$", pathlib.Path(f"crates/nihilo/tests/{TEMPLATES}.rs").read_text(), re.MULTILINE)
    assert names, "templates.rs names its tests in another way now"
    return shared({n: KNOWN["templates"].get(n, SHORT) for n in names}, machines)


def packages(machines):
    """Every package of the registry in one of the lists. A device takes some seconds, some take minutes."""
    # What a test brings along is no package of its own.
    dirs = [p.parent for p in pathlib.Path("registry").rglob("package.nhl") if "test" not in p.parts]
    devices = {str(d.relative_to("registry")): 1 + len([*d.glob("test/nihilo.toml"), *d.glob("test/wrong/*.nhl")]) for d in dirs}
    return shared({name: max(5 * n, KNOWN["packages"].get(name, 0)) for name, n in devices.items()}, machines)


def everything():
    rest = [c for c in crates() if c and c not in [*ATTACKS, *BOARDS, *LANGUAGE, "native"]]
    include = []

    def add(part, run, minutes, crates=(), kept=()):
        """`crates`: whose tests they are, where that changes. `kept`: the parts whose compiled simulators it takes over, so that a test that
        moves to another machine finds its own there."""
        minutes += SETUP + KNOWN["build"].get(part, 0)
        include.append({"part": part, "run": run, "crates": list(crates), "minutes": minutes, "from": [name_of_cache(k) for k in kept if k != part]})

    def spread(name, crates, machines, kept=()):
        """Test programs of these crates on some machines."""
        costs = usual(crates, sorted({t for c in crates for t in programs(c)} | {REST}))
        names = [f"{name} {i + 1}" for i in range(machines)] if machines > 1 else [name]
        for part, tests in zip(names, shared(costs, machines)):
            add(part, beside(crates, tests, costs), sum(costs[t] for t in tests), crates, [*names, *kept])

    # Until 2 January 2027 they were one part.
    spread("attacks", ATTACKS, ATTACKERS, ["attacks and production test"])
    spread("language, heat, case and bodies", LANGUAGE + rest, 1)

    costs = usual(BOARDS, sorted({t for c in BOARDS for t in programs(c)} | {REST}))
    for i, tests in enumerate(shared(costs, BOARD), 1):
        add(f"board {i}", both(chosen(BOARDS, sorted(tests))), sum(costs[t] for t in tests), BOARDS)

    native = "nihilo-native"
    costs = usual(["native"], [t for t in programs("native") if t not in [*FETCHED, DRIVERS, ALONE]] + [REST])
    names = [f"simulator {i + 1}" for i in range(SIMULATOR)]
    for part, tests, some in zip(names, shared(costs, SIMULATOR), chips(SIMULATOR)):
        played = f"NIHILO_DRIVERS={','.join(some)} {of_program([DRIVERS], crate=native)}"
        last = [f"{OWN} {of_program([ALONE], crate=native)}"] if REST in tests else []
        add(part, both([played, *chosen(["native"], sorted(tests)), *last]), sum(costs[t] for t in tests), ["native"], names)

    # The machines for the packages have room for other tests of the program, which is built for them anyway.
    costs = usual([""], [t for t in programs("") if t not in [FOREIGN, EXAMPLES, TEMPLATES]] + [REST])
    names = [f"program {i + 1}" for i in range(PROGRAM)]
    shares = [f"packages {i + 1}" for i in range(SHARES)]
    for i, (part, tests) in enumerate(zip(shares + names, shared(costs, SHARES + PROGRAM))):
        more = []
        if i < SHARES:
            devices = f"NIHILO_PACKAGES={','.join(packages(SHARES)[i])} {of_program([PACKAGES])} --exact {DEVICES}"
            more.append(f"{AGAIN} {devices}")
        add(part, beside([""], tests, costs, more), sum(costs[t] for t in tests), [""], names)

    release = f"{TEST} --release -p nihilo"
    for i, some in enumerate(templates(FACTORIES), 1):
        longest = max(KNOWN["templates"].get(t, SHORT) for t in some)
        add(f"templates {i}", f"{AGAIN} {release} --test {TEMPLATES}{SAY} --exact {' '.join(some)}", longest)
    fixed = KNOWN["parts"]
    foreign, hard_ones, libraries = "foreign firmware", "hard boards, examples, whole arm", "libraries by others"
    add(foreign, f"{release} --test {FOREIGN}{SAY} --include-ignored", fixed.get(foreign, SHORT))
    # Boards that the router once did not finish: a quarter of an hour, ignored elsewhere too.
    hard = f"{TEST} --release -p nihilo-fab --test hard{SAY} --include-ignored"
    optimised = both([hard, f"{AGAIN} {release} --test {EXAMPLES}{SAY}", f"{AGAIN} {release} --test {ARM}{SAY} --include-ignored"])
    add(hard_ones, optimised, fixed.get(hard_ones, SHORT))
    add(libraries, of_program(FETCHED, crate=native), fixed.get(libraries, SHORT))
    # Machines are given out in this order: when some are lent already, whatever comes last begins last, and the longest part used to wait 26 minutes for its turn.
    return sorted(include, key=lambda p: -p["minutes"])


def name_of_cache(part):
    # On GitHub it bears no comma.
    return re.sub("[^a-z0-9]+", "-", part)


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
        commands.append(f"{OWN + ' ' if 'native' in some else ''}{TEST} {named(some)}{SAY}")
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
    for part in include:
        part["kept"] = name_of_cache(part["part"])
    print(json.dumps({"include": include}))


if __name__ == "__main__":
    main(*sys.argv[1:])
