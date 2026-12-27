#!/usr/bin/env python3
"""`cargo test` that counts at its end the tests that passed without the program they compare with:

    tools/tests.py --release --locked -p nihilo --test walker
    tools/tests.py --log tests.log     # the same of a log of `cargo test ... -- --show-output`; ends with 1 if there are any

Such a test says so and passes, and cargo shows nothing of what passing tests say."""

import re
import subprocess
import sys

LACKS = re.compile(
    r"^(skipped|not (run|tried|compared|checked|looked at)): "
    r"|\bhas no sanitizers\b"
    r"|\b(is|are) not installed|\bis missing: nothing"
    r"|\bnothing ((was|is) )?(tested|compared|checked|to compare with)"
    r"|^(there is )?no (gcc|ngspice|qemu\S*|KiCad|Node|python3?)\b",
    re.IGNORECASE,
)
BEGINS = re.compile(r"^---- (.+) stdout ----$")
PROGRAM = re.compile(r"^\s+(?:Running|Doc-tests) (.+?)(?: \(.*\))?$")


class Log:
    """What a log says, line by line."""

    def __init__(self):
        self.program = self.test = ""
        self.quiet = False
        self.without = {}  # what it said: the tests that said it

    def read(self, line):
        """Whether the line is worth showing: not what passing tests say."""
        line = line.rstrip("\r\n")
        if found := PROGRAM.match(line):
            self.program, self.quiet = found[1], False
        elif line == "successes:":
            self.quiet, self.test = True, ""
        elif line == "failures:" or line.startswith("test result:"):
            self.quiet = False
        elif self.quiet and (found := BEGINS.match(line)):
            self.test = found[1]
        elif self.quiet and self.test and LACKS.search(line):
            tests = self.without.setdefault(line, [])
            if (self.program, self.test) not in tests:
                tests.append((self.program, self.test))
        return not self.quiet

    def tell(self):
        tests = {t for some in self.without.values() for t in some}
        for said, some in sorted(self.without.items()):
            print(f"  {said}")
            for program, test in some:
                print(f"    {program}: {test}")
        print(f"tests that passed without what they compare with: {len(tests)}" + (", see above" if tests else ""))
        return len(tests)


def main(arguments):
    log = Log()
    if arguments[:1] == ["--log"] and len(arguments) == 2:
        with open(arguments[1], encoding="utf-8", errors="replace") as f:
            for line in f:
                log.read(line)
        return 1 if log.tell() else 0
    if "--" not in arguments:
        arguments = [*arguments, "--"]
    command = ["cargo", "test", *arguments, "--show-output"]
    run = subprocess.Popen(command, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, encoding="utf-8", errors="replace")
    for line in run.stdout:
        if log.read(line):
            print(line, end="", flush=True)
    code = run.wait()
    log.tell()
    return code


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
