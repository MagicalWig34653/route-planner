"""Decide how much CI has to run: scope.py < changed-files prints "docs" or "full"."""

import sys


def scope(files):
    """Only text files nobody executes count as docs; anything unknown runs everything."""
    files = [f.strip() for f in files if f.strip()]
    docs = files and all(f.endswith(".md") for f in files)
    return "docs" if docs else "full"


if __name__ == "__main__":
    print(scope(sys.stdin))
