"""Puts nihilo_ir::math in place of the mathematics of the system, in the source of every crate.

    python3 -I tools/exact_math.py            # changes crates/*/src; may be run again at any time

`x.sin()` becomes `x.sin_()`, and a file that needs it gets `use nihilo_ir::math::Exact as _;`. Afterwards:
`cargo fmt`, and clippy finds what is left, because clippy.toml forbids the methods of f64. Tests in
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


def with_use(text, own):
    """The trait has to be in reach where it is used: in the file, and in modules in it that do not take all of it."""
    line = f"use {'crate' if own else 'nihilo_ir'}::{USE}"
    if f"use nihilo_ir::{USE}" in text or f"use crate::{USE}" in text:
        return text
    lines = text.split("\n")
    # Behind the comment about the file and its attributes.
    at = next(i for i, l in enumerate(lines) if l.strip() and not l.startswith(("//!", "#![")))
    lines.insert(at, line)
    out = "\n".join(lines)

    def inner(m):
        body = out[m.end() :]
        end = body.find("\n" + m[1] + "}")
        body = body[: end if end >= 0 else None]
        needs = re.search(r"\.(" + "|".join(NAMES) + r")_\(", body) and "use super::*;" not in body
        return m[0] + (f"\n{m[1]}    {line}" if needs else "")

    return re.sub(r"^( *)(?:pub(?:\(\w+\))? )?mod \w+ \{", inner, out, flags=re.M)


changed = 0
listed = ["git", "ls-files", "crates/*/src/*.rs", "crates/*/src/**/*.rs"]
for name in sorted(set(subprocess.run(listed, cwd=ROOT, check=True, stdout=subprocess.PIPE, text=True).stdout.split())):
    path = ROOT / name
    text = path.read_text(encoding="utf-8")
    new = replaced(text)
    if name in KEPT or new == text:
        continue
    path.write_text(with_use(new, name.startswith("crates/nihilo-ir/")), encoding="utf-8", newline="\n")
    changed += 1
print(f"{changed} files changed")
