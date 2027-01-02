"""The readme as it goes into an archive, where neither `docs/` nor `examples/` lies beside it: what it points to there is on the web.

    python3 -I tools/archive_readme.py README.md OWNER/REPOSITORY COMMIT_OR_TAG KEPT.. > README.md

KEPT are the files that lie beside it in the archive.
"""

import pathlib
import re
import sys

PICTURES = (".png", ".webp", ".gif", ".jpg", ".svg")
# `[text](target)`, `![text](target)`, and what HTML has
LINK = re.compile(r'(\]\(|(?:src|srcset|href)=")([^)"\s]+)')


def led(text, repository, at, kept):
    """`text` with every link that leads to a file of the repository turned into one that leads to the same file on the web."""

    def there(found):
        before, target = found.groups()
        name = target.split("#")[0]
        if not name or name in kept or re.match(r"[a-z]+:", target):
            return found.group()
        if target.startswith("../../"):
            return f"{before}https://github.com/{repository}/{target[6:]}"
        if name.lower().endswith(PICTURES):
            return f"{before}https://raw.githubusercontent.com/{repository}/{at}/{target}"
        return f"{before}https://github.com/{repository}/blob/{at}/{target}"

    return LINK.sub(there, text)


if __name__ == "__main__":
    readme, repository, at, *kept = sys.argv[1:]
    sys.stdout.reconfigure(encoding="utf-8", newline="\n")
    sys.stdout.write(led(pathlib.Path(readme).read_text(encoding="utf-8"), repository, at, kept))
