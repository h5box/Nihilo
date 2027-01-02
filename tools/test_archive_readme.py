"""python3 tools/test_archive_readme.py"""

import pathlib
import re
import sys

sys.path.insert(0, str(pathlib.Path(__file__).parent))
from archive_readme import led  # noqa: E402

ROOT = pathlib.Path(__file__).parents[1]
BESIDE = ["README.md", "README.en.md", "LICENSE", "NOTICE"]
HERE = re.compile(r"https://(?:github\.com/a/b/blob|raw\.githubusercontent\.com/a/b)/v1/([^)\"#]+)")

made = led('[x](docs/A.md#y) ![p](docs/p.webp) <img src="docs/q.png"> [r](../../releases) [l](LICENSE) [s](#s) [w](https://w.org/x)', "a/b", "v1", BESIDE)
web, raw = "https://github.com/a/b", "https://raw.githubusercontent.com/a/b/v1"
assert made == f'[x]({web}/blob/v1/docs/A.md#y) ![p]({raw}/docs/p.webp) <img src="{raw}/docs/q.png"> [r]({web}/releases) [l](LICENSE) [s](#s) [w](https://w.org/x)', made

for name in BESIDE[:2]:
    made = led((ROOT / name).read_text(encoding="utf-8"), "a/b", "v1", BESIDE)
    targets = HERE.findall(made)
    assert len(targets) > 20, f"{name}: {len(targets)} links"
    assert not (gone := [t for t in targets if not (ROOT / t).exists()]), f"{name}: {gone}"
    left = [t for t in re.findall(r'(?:\]\(|(?:src|srcset|href)=")([^)"\s]+)', made) if not t.startswith(("https:", "#")) and t not in BESIDE]
    assert not left, f"{name} still points beside itself: {left}"
print("ok")
