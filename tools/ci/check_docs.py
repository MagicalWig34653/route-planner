"""Check that relative links in Markdown files lead somewhere."""

import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
SKIP = {"node_modules", "target", ".git"}


def broken_links(root):
    for path in sorted(root.rglob("*.md")):
        if SKIP & set(path.relative_to(root).parts):
            continue
        for link in re.findall(r"\]\(([^)\s]+)\)", path.read_text()):
            if re.match(r"[a-z]+:|#", link):
                continue
            if not (path.parent / link.split("#")[0]).exists():
                yield f"{path.relative_to(root)}: {link}"


if __name__ == "__main__":
    broken = list(broken_links(ROOT))
    print("\n".join(broken) or "all links fine")
    sys.exit(bool(broken))
