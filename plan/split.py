"""Splits docs/STATUS.md into STATUS, LIMITS and ESTIMATES and points everybody to the right one.

    python3 plan/split.py

Run it at the root of the repository on whatever docs/STATUS.md then holds; a second time it does nothing. Thrown away afterwards.
"""

import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
DOCS = ROOT / "docs"

LIMITS = [
    "What the simulation leaves out",
    "Bodies and joints",
    "When a part breaks",
    "Limits of a chip with another ground",
    "What the source cannot say",
    "Parts that break",
]
ESTIMATES = ["Numbers nobody has published"]

HEADS = {
    "LIMITS": "# Limits\n\nWhat the simulation leaves out, and what a source cannot say. What was tried and what was not stands in\n"
    "[STATUS.md](STATUS.md), numbers that somebody had to assume in [ESTIMATES.md](ESTIMATES.md).\n",
    "ESTIMATES": "# Estimates\n\nWhat was assumed where no document says it. What the simulation leaves out stands in\n[LIMITS.md](LIMITS.md).\n",
}
OLD_HEAD = """This page says what
the model leaves out and which of its numbers nobody has published. Read it before you
tell anybody that a device is finished, and pass on what concerns yours."""
NEW_HEAD = """This page says what
was tried and what was not, [LIMITS.md](LIMITS.md) what the model leaves out and [ESTIMATES.md](ESTIMATES.md)
which of its numbers nobody has published. Read them before you
tell anybody that a device is finished, and pass on what concerns yours."""
END = """## Two more pages

What the simulation leaves out stands in [LIMITS.md](LIMITS.md), what was assumed about parts in [ESTIMATES.md](ESTIMATES.md).
"""

TOPIC = """    Topic { name: "status", file: "docs/STATUS.md", about: "what a green run does not say", text: include_str!("../../../docs/STATUS.md") },
"""
TOPICS = """    Topic {
        name: "status",
        file: "docs/STATUS.md",
        about: "what was tried and what was not",
        text: include_str!("../../../docs/STATUS.md"),
    },
    Topic {
        name: "limits",
        file: "docs/LIMITS.md",
        about: "what a green run does not say: what the simulation leaves out",
        text: include_str!("../../../docs/LIMITS.md"),
    },
    Topic {
        name: "estimates",
        file: "docs/ESTIMATES.md",
        about: "numbers of parts that nobody has published, and what was assumed",
        text: include_str!("../../../docs/ESTIMATES.md"),
    },
"""
TESTS = "mod tests {\n    use super::*;\n    use std::path::{Path, PathBuf};\n"
TEST = """
    /// Whoever asks what was not simulated is not sent past the pages beside it.
    #[test]
    fn status_names_the_two_other_pages() {
        let page = |name: &str| TOPICS.iter().find(|t| t.is(name)).expect("a topic").read();
        let last = page("status").trim_end().lines().last().unwrap_or_default().to_string();
        assert!(last.contains("`nihilo explain limits`") && last.contains("`nihilo explain estimates`"), "{last}");
        assert!(page("limits").contains("\\n## What the simulation leaves out\\n"));
        assert!(page("estimates").contains("\\n## Numbers nobody has published\\n"));
    }
"""

# Who means a section that has moved: file, old words, new words.
WORDS = [
    ("crates/nihilo/src/explain.rs", TOPIC, TOPICS),
    ("crates/nihilo/src/explain.rs", "diagnostics, status, truth)", "diagnostics, status, limits, estimates, truth)"),
    ("crates/nihilo/src/explain.rs", TESTS, TESTS + TEST),
    ("crates/nihilo/src/assumed.rs", "docs/STATUS.md", "docs/ESTIMATES.md"),
    ("crates/nihilo/src/replay.rs", "simulation leaves out, docs/STATUS.md", "simulation leaves out, docs/LIMITS.md"),
    ("crates/nihilo/templates/blank/AGENTS.md", "Then hand over what `nihilo explain status` says", "Then hand over what `nihilo explain limits` says"),
    ("crates/nihilo/templates/blank/AGENTS.md", "`nihilo explain status` lists what the simulation", "`nihilo explain limits` lists what the simulation"),
    ("crates/nihilo-native/rt/nh_cpu.h", "docs/STATUS.md", "docs/LIMITS.md"),
    ("crates/nihilo-native/tests/circuit_half.rs", "docs/STATUS.md", "docs/LIMITS.md"),
    ("crates/nihilo-native/tests/half_drivers.rs", "docs/STATUS.md", "docs/LIMITS.md"),
    ("crates/nihilo-motion/tests/identify.rs", "docs/STATUS.md", "docs/LIMITS.md"),
    ("docs/ARCHITECTURE.md", "is listed in [STATUS.md](STATUS.md)", "is listed in [LIMITS.md](LIMITS.md) and [STATUS.md](STATUS.md)"),
    ("docs/DIAGNOSTICS.md", "docs/STATUS.md says what the model of the chip takes", "docs/LIMITS.md says what the model of the chip takes"),
    ("README.md", "都写在 [docs/STATUS.md](docs/STATUS.md)", "都写在 [docs/LIMITS.md](docs/LIMITS.md) 和 [docs/ESTIMATES.md](docs/ESTIMATES.md)"),
    ("README.md", "没做的外设见 docs/STATUS.md", "没做的外设见 docs/LIMITS.md"),
    ("README.md", "[status](docs/STATUS.md),", "[status](docs/STATUS.md), [limits](docs/LIMITS.md),"),
    ("README.md", "更细的清单在 [docs/STATUS.md](docs/STATUS.md)。", "更细的清单在 [docs/STATUS.md](docs/STATUS.md) 和 [docs/LIMITS.md](docs/LIMITS.md)。"),
    ("CLAUDE.md", "docs/STATUS.md what it leaves out,", "docs/STATUS.md and docs/LIMITS.md what it leaves out,"),
    ("CLAUDE.md", "leaves out stands in docs/STATUS.md.", "leaves out stands in docs/STATUS.md or docs/LIMITS.md."),
    ("examples/arm-driver/README.md", "docs/STATUS.md", "docs/LIMITS.md"),
    ("examples/room-climate/hw/main.nhl", "docs/STATUS.md", "docs/LIMITS.md"),
    ("examples/wifi-lamp/hw/main.nhl", "docs/STATUS.md", "docs/LIMITS.md"),
    ("examples/truth/README.md", "docs/STATUS.md", "docs/LIMITS.md"),
]


def headings(text):
    # A paragraph that begins with bold words is one, too.
    return re.findall(r"^##+ (.+)$", text, re.M) + re.findall(r"^\*\*([^*]+?)\.?\*\*", text, re.M)


def split():
    status = (DOCS / "STATUS.md").read_text()
    head, *sections = re.split(r"^(?=## )", status, flags=re.M)
    of = {}
    for name in LIMITS:
        of[name] = "LIMITS"
    for name in ESTIMATES:
        of[name] = "ESTIMATES"
    there = {s.split("\n", 1)[0][3:].strip(): s for s in sections}
    moved = [name for name in of if name in there]
    if not moved:
        return
    pages = {"STATUS": [s for name, s in there.items() if name not in of]}
    for page in ("LIMITS", "ESTIMATES"):
        # In the order that the page has.
        pages[page] = [there[name] for name in there if of.get(name) == page]
    where = {h: page for page, all in pages.items() for s in all for h in headings(s)}
    for page, all in pages.items():

        def other(m):
            there = where.get(m[2])
            return m[0] if there in (None, page) else f"{m[0]} in [{there}.md]({there}.md)"

        text = re.sub(r'(see\s+)"([^"]+)"', other, "".join(all))
        path = DOCS / f"{page}.md"
        if page == "STATUS":
            begin = head.replace(OLD_HEAD, NEW_HEAD)
            if begin == head and "LIMITS.md" not in head:
                sys.exit("docs/STATUS.md begins otherwise than this script expects")
            end = "" if END in text else "\n" + END
            path.write_text(begin + text.rstrip("\n") + "\n" + end)
        else:
            # Somebody may have added to a section that had moved already.
            before = path.read_text() if path.exists() else HEADS[page]
            path.write_text(before.rstrip("\n") + "\n\n" + text.rstrip("\n") + "\n")
        print(f"docs/{page}.md: {len(path.read_text().split())} words")


def point():
    wrong = []
    for file, old, new in WORDS:
        path = ROOT / file
        text = path.read_text()
        if new in text:
            continue
        if old not in text:
            wrong.append(f"{file}: neither `{old.strip()[:70]}` nor what replaces it")
            continue
        path.write_text(text.replace(old, new))
    if wrong:
        sys.exit("\n".join(wrong))


split()
point()
