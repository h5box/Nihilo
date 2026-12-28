#!/usr/bin/env python3
"""Tests of kept.py: python3 .github/test_kept.py"""
import pathlib
import tempfile
import unittest

import kept


class Kept(unittest.TestCase):
    def setUp(self):
        self.dir = tempfile.TemporaryDirectory()
        self.addCleanup(self.dir.cleanup)
        self.cache = pathlib.Path(self.dir.name, "cache")

    def write(self, name):
        path = self.cache / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(name)
        return path

    def left(self):
        return sorted(p.name for p in self.cache.iterdir())

    def test_only_what_was_used_stays(self):
        asked, _, headers = self.write("a.o"), self.write("b.o"), self.write("0123456789abcdef/rt/core.h")
        self.write("fedcba9876543210/rt/core.h")
        kept.begin(self.cache)
        asked.touch()
        # Of a directory `nihilo` touches the name, not what is in it.
        headers.parents[1].touch()
        self.write("new.o")
        kept.end(self.cache)
        self.assertEqual(self.left(), ["0123456789abcdef", "a.o", "new.o"])
        self.assertTrue(headers.is_file())

    def test_what_a_program_computed_goes(self):
        kept.begin(self.cache)
        self.write(f"attacks/{'5' * 64}/{'6' * 64}")
        self.write("c.o")
        kept.end(self.cache)
        self.assertEqual(self.left(), ["c.o"])

    def test_it_is_old_enough_to_be_touched(self):
        """`nihilo` notes a use only once a day, so whatever comes from another run has to look older than that."""
        object_ = self.write("a.o")
        before = object_.stat().st_mtime
        kept.begin(self.cache)
        self.assertLess(object_.stat().st_mtime, before - 24 * 3600)


if __name__ == "__main__":
    unittest.main()
