import sys

from test_selfhost_panics import main

NAMES = [
    "atomic_overflow",
    "div_min",
    "div_zero",
    "in_task",
    "negate",
    "overflow",
    "shift",
    "small_overflow",
]

if __name__ == "__main__":
    sys.exit(main(NAMES))
