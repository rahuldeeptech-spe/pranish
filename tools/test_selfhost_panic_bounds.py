import sys

from test_selfhost_panics import main

NAMES = [
    "bounds",
    "fixed_array_bounds",
    "map_add",
    "map_key",
    "negative_index",
    "remove",
    "slice",
    "slice_end",
]

if __name__ == "__main__":
    sys.exit(main(NAMES))
