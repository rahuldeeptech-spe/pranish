import sys

from test_selfhost_panics import main

NAMES = [
    "arena_handle",
    "recursion",
    "shared_reenter_get",
    "shared_reenter_set",
    "shared_reenter_with",
]

if __name__ == "__main__":
    sys.exit(main(NAMES))
