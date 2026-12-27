#!/usr/bin/env python3
"""What tests.py notices. A test that gives up in words of its own would pass unseen: every such sentence in the crates
is looked up here."""

import contextlib
import io
import pathlib
import re
import unittest

import tests

HERE = pathlib.Path(__file__).resolve().parent
SAYS = re.compile(r'\be?println!\(\s*"((?:[^"\\]|\\.)*)"')
# Wider than what tests.py looks for: whatever sounds as if something had not been there.
SOUNDS = re.compile(
    r"not installed|not there|skipped|lacks|has no |nobody|not (tried|run|compared|checked|looked at):"
    r"|nothing (was |is |to )?(tested|compare|checked)|\bno (gcc|clang|ngspice|qemu|kicad|node|python)",
    re.IGNORECASE,
)
MADE = """\
     Running tests/walker.rs (target/debug/deps/walker-1)

successes:

---- walks stdout ----
skipped: MuJoCo is not installed

---- falls stdout ----
12 steps compared with MuJoCo

successes:
    falls
    walks

test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.12s
skipped: what no test says
"""


class Tests(unittest.TestCase):
    def test_a_log_names_the_tests_that_went_without(self):
        log = tests.Log()
        for line in MADE.splitlines():
            log.read(line)
        self.assertEqual(log.without, {"skipped: MuJoCo is not installed": [("tests/walker.rs", "walks")]})
        with contextlib.redirect_stdout(io.StringIO()):
            self.assertEqual(log.tell(), 1)

    def test_every_sentence_with_which_a_test_gives_up_is_noticed(self):
        noticed, missed = 0, []
        for file in sorted((HERE.parent / "crates").glob("*/tests/**/*.rs")):
            for said in SAYS.finditer(file.read_text(encoding="utf-8")):
                line = re.sub(r"\{[^}]*\}", "x", said[1])
                if tests.LACKS.search(line):
                    noticed += 1
                elif SOUNDS.search(line):
                    missed.append(f"{file.name}: {line}")
        self.assertEqual(missed, [])
        self.assertGreater(noticed, 100)


if __name__ == "__main__":
    unittest.main()
