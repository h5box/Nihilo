#!/usr/bin/env python3
"""Says which tests a push needs, as a matrix for ci.yml.

    parts.py <branch> <commit of the main line>

`main` and the main line, where branches are merged, get everything. Any other branch gets one machine and
on it only the crates and packages that it touched itself; whom else it breaks, the merge finds.
"""
import json
import pathlib
import re
import subprocess
import sys

EVERYTHING = ("main", "claude/trusting-ride-beymu0")

# What runs side by side, each part on a machine of its own. GitHub lends twenty at a time and a board that is judged there
# holds one for hours: so there are few parts, and all take about as long as each other.
# "" is the program, whose tests are the longest and stand apart, like those of the simulator.
PARTS = {
    "attacks and production test": ["lab"],
    # A new crate comes here by itself.
    "language, heat, case and bodies": ["ir", "lang", "check", "geom", "decompile", "physics", "mech"],
}
# Minutes of a machine for each part, 29 December, when most of what is played was known from the run before. Machines are given
# out in this order: when some are lent already, whatever comes last begins last, and the longest part used to wait 26 minutes for its turn.
LASTS = {
    "hard boards, examples, whole arm": 34,
    "packages 1": 31,
    "program 1": 35,
    "program 2": 35,
    "program 3": 35,
    "program 4": 35,
    "foreign firmware": 30,
    "simulator 2": 26,
    "simulator 1": 25,
    "attacks and production test": 26,
    "packages 2": 24,
    "board 1": 24,
    "board 2": 24,
    "language, heat, case and bodies": 23,
    "libraries by others": 21,
    "templates 3": 19,
    "templates 4": 16,
    "templates 2": 14,
    "templates 1": 7,
}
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
# Whole devices from source to factory, and the device beside each package: hours if they are played from nothing. What such a test wants to
# know is whether the device still passes; so what lies under the text of the crates that worked it out, and under all that was said to a simulation, stays from one run to the
# next. One talk of seven is asked again and compared (S053), and every night all of it is worked out from nothing.
AGAIN = 'NIHILO_CACHE="$NIHILO_COMPILED/results" NIHILO_CACHE_MB=1500 NIHILO_ANSWERS=check=7'
# Looks at what is compiled again and what is not, so it cannot share NIHILO_COMPILED with anybody.
ALONE = "firmware_build"
# Machines for the simulator, for boards, for the program, for the packages of the registry and for the templates.
SIMULATOR, BOARD, PROGRAM, SHARES, FACTORIES = 2, 2, 4, 2, 4
# Minutes of the test programs that take longer than one, as they were on 29 December 2026; those of the simulator with everything compiled anew. Only whether the machines are
# done at about the same time hangs on them.
MINUTES = {
    "nihilo": {
        "project": 17, "chain": 14, "dev": 10, "page": 8, "duck": 7, "quick": 7, "brain": 6, "view": 5, "arm": 5, "replay": 4, "duck_wire": 3,
        "own": 2, "words": 2, "arm6": 2, "line": 2, "parts": 2,
    },
    "nihilo-fab": {"joint": 12, "pairs": 7, "shown": 4, "kicad": 3, "placement": 2, "power": 2, "reads": 2, "layout": 2},
    "nihilo-native": {
        "small": 6, "esp32c3": 6, "models": 4, "session_talk": 4, "moteus": 3, "machine_bus": 3, "krc": 3, "arm_firmware": 3, "stm32_library": 3,
        "spi_modes": 2, "aot_cutting": 2, "joint_watched": 2, "aot_qemu": 2, "thumb_steps": 2, "stm32": 2,
    },
}
# Seconds of the packages whose devices take longer than others; the test names them at its end.
SECONDS = {
    "battery/bq24650": 796, "gate-driver/drv8323": 539, "battery/bq25895": 520, "battery/bq25756": 488, "battery/ip5306": 354, "battery/ip2326": 270,
    "block/buck-3a": 263, "power/tps55288": 243, "power/tps54360b": 191, "comms/can-controller": 180, "power/tps54331": 160, "power/tps54560b": 159,
    "mcu/stm32": 150, "radio/esp-at": 147, "display/epaper-213": 140, "power/lm5146": 139, "power/lmr16030": 135, "encoder/magnetic": 130,
    "power/lmr14050": 128, "gate-driver/drv8301": 111, "motor-driver/three-phase": 110, "motor-driver/tmc5160": 110, "amplifier/max98357a": 100,
    "block/three-bridges": 100, "power/tps62130": 100, "motor-driver/stepper": 90, "world/heated-body": 90, "battery/bq24074": 80,
    "analog/load-cell": 70, "mcu/esp32c3": 70, "mcu/rp2350": 70, "motor-driver/h-bridge": 70, "motor-driver/tmc2240": 70, "motor-driver/trinamic": 70,
    "battery/bq76940": 60, "battery/bq79616": 60, "mcu/rp2040": 60, "power/tps61040": 50,
}

TEST = "cargo test --locked --no-fail-fast"
OWN = "env -u NIHILO_COMPILED"
# What a test that passes has said: ci.yml looks whether it had what it compares with.
SAY = " -- --show-output"


def crates():
    """Short names of all crates in the workspace."""
    return sorted(p.parent.name.removeprefix("nihilo").removeprefix("-") for p in pathlib.Path("crates").glob("*/Cargo.toml"))


def programs(crate="nihilo", but=()):
    """Test programs of a crate, by default of the program."""
    return sorted(p.stem for p in pathlib.Path("crates", crate, "tests").glob("*.rs") if p.stem not in but)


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


def by_minutes(tests, machines, crate="nihilo"):
    known = MINUTES[crate]
    # A name that is gone would weigh on a machine and nobody would see why.
    assert not (gone := set(known) - set(programs(crate))), f"{crate} has no tests {gone}"
    return [sorted(names) for names in shared({t: known.get(t, 0.4) for t in tests}, machines)]


def chips(machines):
    """The chips of the test of the drivers, in turn."""
    text = pathlib.Path(f"crates/nihilo-native/tests/{DRIVERS}.rs").read_text()
    names = re.findall(r'^    Chip \{\n        name: "([^"]+)",$', text, re.MULTILINE)
    # Nobody else would notice a chip that nobody plays.
    assert len(names) == text.count("name: \""), "drivers.rs names its chips in another way now"
    return [names[i::machines] for i in range(machines)]


def templates(machines):
    """What `nihilo init` begins with, each of which goes through the whole of `fab`, in turn."""
    names = re.findall(r"^#\[test\]\nfn (\w+)\(\) \{$", pathlib.Path(f"crates/nihilo/tests/{TEMPLATES}.rs").read_text(), re.MULTILINE)
    assert names, "templates.rs names its tests in another way now"
    return [names[i::machines] for i in range(machines)]


def packages(machines):
    """Every package of the registry in one of the lists. A device takes some seconds, some take minutes."""
    # What a test brings along is no package of its own.
    dirs = [p.parent for p in pathlib.Path("registry").rglob("package.nhl") if "test" not in p.parts]
    devices = {str(d.relative_to("registry")): 1 + len([*d.glob("test/nihilo.toml"), *d.glob("test/wrong/*.nhl")]) for d in dirs}
    return shared({name: max(5 * n, SECONDS.get(name, 0)) for name, n in devices.items()}, machines)


def everything():
    known = [c for c in crates() if c]
    placed = {c for part in PARTS.values() for c in part} | {"native", "fab"}
    parts = {k: list(v) for k, v in PARTS.items()}
    parts["language, heat, case and bodies"] += [c for c in known if c not in placed]
    include = [{"part": name, "run": f"{TEST} {named(members)}{SAY}"} for name, members in parts.items()]

    native = "nihilo-native"
    doc = f"{TEST} -p {native} --doc{SAY}"
    for i, (tests, some) in enumerate(zip(by_minutes(programs(native, [*FETCHED, DRIVERS, ALONE]), SIMULATOR, native), chips(SIMULATOR)), 1):
        played = f"NIHILO_DRIVERS={','.join(some)} {of_program([DRIVERS], crate=native)}"
        last = [of_program(tests, " --lib --bins", native), doc, f"{OWN} {of_program([ALONE], crate=native)}"]
        rest = last if i == SIMULATOR else [of_program(tests, crate=native)]
        include.append({"part": f"simulator {i}", "run": both([played, *rest])})

    board = "nihilo-fab"
    for i, tests in enumerate(by_minutes(programs(board), BOARD, board), 1):
        run = both([of_program(tests, " --lib --bins", board), f"{TEST} -p {board} --doc{SAY}"]) if i == BOARD else of_program(tests, crate=board)
        include.append({"part": f"board {i}", "run": run})

    for i, tests in enumerate(by_minutes(programs(but=[FOREIGN, EXAMPLES, PACKAGES, TEMPLATES]), PROGRAM), 1):
        run = both([of_program(tests, " --lib --bins"), f"{TEST} -p nihilo --doc{SAY}"]) if i == PROGRAM else of_program(tests)
        include.append({"part": f"program {i}", "run": run})
    for i, some in enumerate(packages(SHARES), 1):
        include.append({"part": f"packages {i}", "run": f"{AGAIN} NIHILO_PACKAGES={','.join(some)} {of_program([PACKAGES])}"})

    release = f"{TEST} --release -p nihilo"
    for i, some in enumerate(templates(FACTORIES), 1):
        include.append({"part": f"templates {i}", "run": f"{AGAIN} {release} --test {TEMPLATES}{SAY} --exact {' '.join(some)}"})
    include.append({"part": "foreign firmware", "run": f"{release} --test {FOREIGN}{SAY} --include-ignored"})
    # Boards that the router once did not finish: a quarter of an hour, ignored elsewhere too.
    hard = f"{TEST} --release -p nihilo-fab --test hard{SAY} --include-ignored"
    optimised = both([hard, f"{AGAIN} {release} --test {EXAMPLES}{SAY}", f"{AGAIN} {release} --test {ARM}{SAY} --include-ignored"])
    include.append({"part": "hard boards, examples, whole arm", "run": optimised})
    # The shortest one comes last: it waits if the machines do not suffice.
    include.append({"part": "libraries by others", "run": of_program(FETCHED, crate=native)})
    # Whoever adds a part and does not say how long it takes finds it in front.
    return sorted(include, key=lambda p: -LASTS.get(p["part"], 60))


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
        # The name of a cache on GitHub bears no comma.
        part["kept"] = re.sub("[^a-z0-9]+", "-", part["part"])
    print(json.dumps({"include": include}))


if __name__ == "__main__":
    main(*sys.argv[1:])
