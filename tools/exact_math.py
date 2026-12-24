"""Puts nihilo_ir::math in place of the mathematics of the system, in the source of every crate.

    python3 -I tools/exact_math.py            # changes crates/*/src; may be run again at any time

`x.sin()` becomes `x.sin_()`, and a file that needs it gets `use nihilo_ir::math::Exact as _;`. Afterwards:
`cargo fmt`, and clippy finds what is left: clippy.toml forbids the methods of f64 in every crate whose
lib.rs says `#![deny(clippy::disallowed_methods)]`, which this writes there, too. Tests in
crates/*/tests keep them: they are to calculate in another way than what they test.
"""

import pathlib
import re
import subprocess

ROOT = pathlib.Path(__file__).resolve().parent.parent
NAMES = (
    "sin cos sin_cos tan asin acos atan atan2 sinh cosh tanh asinh acosh atanh exp exp2 exp_m1 ln ln_1p log10 log2 "
    "powf powi cbrt hypot"
).split()
CALL = re.compile(r"(\.|\bf64::)(" + "|".join(NAMES) + r")(?=\(|\)|,)")
# What is written in another language, in a text or a comment, stays. So do methods of other things of this name.
KEPT = {"crates/nihilo-ir/src/math.rs"}
USE = "math::Exact as _;"


def code(line):
    """The part of a line before a comment."""
    quoted = False
    for i, c in enumerate(line):
        if c == '"' and line[i - 1 : i] not in ("\\", "'"):
            quoted = not quoted
        if not quoted and line.startswith("//", i):
            return line[:i], line[i:]
    return line, ""


def replaced(text):
    out, raw = [], False
    for line in text.split("\n"):
        # Texts over several lines hold C and JavaScript.
        opens = len(re.findall(r'(?<![\w"])r#+"', line))
        if raw or opens:
            closes = len(re.findall(r'"#+', line))
            raw = opens > closes if not raw else not closes
            out.append(line)
            continue
        front, comment = code(line)
        parts = re.split(r'("(?:[^"\\]|\\.)*")', front)
        parts = [p if i % 2 else CALL.sub(r"\1\2_", p) for i, p in enumerate(parts)]
        out.append("".join(parts) + comment)
    return "\n".join(out)


def with_use(text, own, above):
    """The trait has to be in reach where it is used: in the file, and in modules in it that do not get it from there.
    `above` is the module over this file, if there is one."""
    line = f"use {'crate' if own else 'nihilo_ir'}::{USE}"
    if line in text:
        return text
    needs = re.compile(r"(\.|\bf64::)(" + "|".join(NAMES) + r")_\b")
    modules = []
    for m in re.finditer(r"^( *)(?:pub(?:\(\w+\))? )?mod \w+ \{\n(?:.*\n)*?\1\}", text, re.M):
        modules.append(m)
    outside = text
    for m in modules:
        outside = outside.replace(m[0], "")
    here = bool(needs.search(outside))
    # Taken over from the module above.
    given = "\nuse super::*;" in text and line in above
    for m in modules:
        if needs.search(m[0]) and not ((here or given) and "use super::*;" in m[0]):
            text = text.replace(m[0], m[0].replace("{\n", f"{{\n{m[1]}    {line}\n", 1))
    if here and not given:
        lines = text.split("\n")
        # Behind the comment about the file and its attributes.
        at = next(i for i, l in enumerate(lines) if l.strip() and not l.startswith(("//!", "#![")))
        text = "\n".join([*lines[:at], line, *lines[at:]])
    return text


changed = 0
listed = ["git", "ls-files", "crates/*/src/*.rs", "crates/*/src/**/*.rs"]
for name in sorted(set(subprocess.run(listed, cwd=ROOT, check=True, stdout=subprocess.PIPE, text=True).stdout.split())):
    path = ROOT / name
    text = path.read_text(encoding="utf-8")
    new = replaced(text)
    if name in KEPT or new == text:
        continue
    parent = path.parent.with_suffix(".rs")
    above = parent.read_text(encoding="utf-8") if parent.is_file() else ""
    path.write_text(with_use(new, name.startswith("crates/nihilo-ir/"), above), encoding="utf-8", newline="\n")
    changed += 1
DENY = "#![deny(clippy::disallowed_methods)]"
for path in sorted(ROOT.glob("crates/*/src/lib.rs")):
    text = path.read_text(encoding="utf-8")
    if DENY not in text:
        lines = text.split("\n")
        at = next(i for i, l in enumerate(lines) if not l.startswith("//!"))
        path.write_text("\n".join([*lines[:at], DENY, *lines[at:]]), encoding="utf-8", newline="\n")
print(f"{changed} files changed")
