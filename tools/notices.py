"""Collects the licences of everything others have made that is in the finished program.

    python3 -I tools/notices.py TARGET FILE      # TARGET as rustc names it, x86_64-unknown-linux-gnu

Goes into FILE: each crate that is linked for TARGET with its version, its licence and the texts that
came with it; the library of Rust; and each file called NOTICE or LICENSE beside what is embedded. What
only helps to build, such as a macro, is not in the program. If a text is missing nothing is written.
"""

import json
import pathlib
import re
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent

# By which words a text is known to be that of a licence.
TEXTS = {
    "MIT": "Permission is hereby granted, free of charge",
    "Apache-2.0": "TERMS AND CONDITIONS FOR USE, REPRODUCTION, AND DISTRIBUTION",
    "Apache-2.0 WITH LLVM-exception": "LLVM Exceptions to the Apache 2.0 License",
    "Zlib": "This software is provided 'as-is', without any express or implied",
    "BSD-2-Clause": "Redistribution and use in source and binary forms, with or without modification, are permitted",
    "0BSD": "Permission to use, copy, modify, and/or distribute this software for any",
    "Unlicense": "This is free and unencumbered software released into the public domain",
    "Unicode-3.0": "UNICODE LICENSE V3",
}

# Crates whose archive has no text, though Cargo.toml names a licence: whose text stands for it. All three
# are by the author of i_float, who puts them out together.
WITHOUT = {"i_key_sort": "i_float", "i_overlay": "i_float", "i_triangle": "i_float"}


def linked(target):
    """The crates of others in the program, by name and version."""
    command = ["cargo", "metadata", "--format-version", "1", "--locked", "--filter-platform", target]
    data = json.loads(subprocess.run(command, cwd=ROOT, check=True, stdout=subprocess.PIPE).stdout)
    packages = {p["id"]: p for p in data["packages"]}
    nodes = {n["id"]: n for n in data["resolve"]["nodes"]}
    todo = [p["id"] for p in packages.values() if p["name"] == "nihilo"]
    seen = set()
    while todo:
        at = todo.pop()
        if at in seen or any("proc-macro" in t["kind"] for t in packages[at]["targets"]):
            continue
        seen.add(at)
        todo += [d["pkg"] for d in nodes[at]["deps"] if any(k["kind"] is None for k in d["dep_kinds"])]
    others = [packages[i] for i in seen if packages[i]["source"]]
    return sorted(others, key=lambda p: (p["name"], p["version"]))


def texts(crate):
    """What came with it about its licence."""
    called = re.compile(r"(un)?licen[cs]e|copying|copyright|notice", re.I)
    directory = pathlib.Path(crate["manifest_path"]).parent
    files = sorted(f for f in directory.iterdir() if f.is_file() and called.match(f.name))
    return {f.name: f.read_text(encoding="utf-8") for f in files}


def missing(crate, found):
    """Licences that Cargo.toml names and no text is there for."""
    plain = " ".join(" ".join(found.values()).split())
    named = re.split(r" OR | AND |/", crate["license"].replace("(", "").replace(")", ""))
    unknown = [n for n in named if n not in TEXTS]
    if unknown:
        sys.exit(f"{crate['name']}: tools/notices.py does not know the licence {unknown}")
    return [n for n in named if TEXTS[n] not in plain]


def main(target, out):
    crates = linked(target)
    if not crates:
        sys.exit("no crates found")
    kept = {c["name"]: texts(c) for c in crates}
    apache = next(t for c in kept.values() for n, t in c.items() if n == "LICENSE-APACHE")
    pages, wrong = [], []
    for crate in crates:
        name, found = crate["name"], texts(crate)
        head = f"{name} {crate['version']}\n{crate['repository'] or ''}\nLicence: {crate['license']}\n"
        if not found and name in WITHOUT:
            head += (
                f"The crate comes without a text. By {', '.join(crate['authors'])}; the text is that of "
                f"{WITHOUT[name]} by the same author.\n"
            )
            found = kept[WITHOUT[name]]
        lacking = missing(crate, found)
        if lacking == ["Apache-2.0"]:
            # It has no name or year in it, so it is the same for all.
            found = found | {"Apache License 2.0": apache}
            lacking = []
        if lacking or not found:
            wrong.append(f"{name} {crate['version']}: no text for {', '.join(lacking) or crate['license']}")
        pages.append(head + "".join(f"\n--- {n} ---\n\n{t.strip()}\n" for n, t in found.items()))

    sysroot = subprocess.run(["rustc", "--print", "sysroot"], check=True, stdout=subprocess.PIPE, text=True).stdout
    library = pathlib.Path(sysroot.strip()) / "share/doc/rust/COPYRIGHT-library.html"
    if not library.is_file():
        wrong.append(f"the library of Rust: there is no {library.name} in the toolchain")
    else:
        version = subprocess.run(["rustc", "--version"], check=True, stdout=subprocess.PIPE, text=True).stdout
        pages.append(
            f"The library of Rust\n{version}Licence: MIT OR Apache-2.0, parts under others\n\n"
            + library.read_text(encoding="utf-8")
        )

    listed = ["git", "ls-files", "registry", "crates"]
    files = subprocess.run(listed, cwd=ROOT, check=True, stdout=subprocess.PIPE, text=True).stdout.splitlines()
    for file in sorted(files):
        if re.fullmatch(r"(NOTICE|LICEN[CS]E)(\..*)?", pathlib.Path(file).name):
            pages.append(f"{pathlib.Path(file).parent}\n\n{(ROOT / file).read_text(encoding='utf-8').strip()}\n")

    if wrong:
        sys.exit("\n".join(wrong))
    line = "\n" + "=" * 100 + "\n\n"
    head = "Nihilo contains the following works of others.\n"
    pathlib.Path(out).write_text(head + line + line.join(pages), encoding="utf-8", newline="\n")
    print(f"{out}: {len(pages)} works")


if __name__ == "__main__":
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    main(*sys.argv[1:])
