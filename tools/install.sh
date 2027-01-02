#!/usr/bin/env sh
set -eu

root=$(cd "$(dirname "$0")/.." && pwd)
if [ ! -f "$root/compiler/Cargo.toml" ]; then
  printf 'run this script from inside the Pranish repository\n' >&2
  exit 1
fi

os=$(uname -s)
termux=0
case "${PREFIX:-}" in
  *com.termux*) termux=1 ;;
esac
if [ -n "${TERMUX_VERSION:-}" ]; then
  termux=1
fi

missing=0
if ! command -v cargo >/dev/null 2>&1; then
  missing=1
  if [ "$termux" = 1 ]; then
    printf 'missing: Rust (cargo). Install with: pkg install rust\n' >&2
  else
    printf 'missing: Rust (cargo). Install from https://rustup.rs\n' >&2
  fi
fi

has_cc=0
if [ -n "${CC:-}" ]; then
  set -- $CC
  if [ -x "$CC" ] || { [ $# -gt 0 ] && command -v "$1" >/dev/null 2>&1; }; then
    has_cc=1
  else
    missing=1
    printf 'missing: CC is set to "%s", but it was not found\n' "$CC" >&2
  fi
else
  for c in cc gcc clang zig; do
    if command -v "$c" >/dev/null 2>&1; then
      has_cc=1
      break
    fi
  done
  if [ "$has_cc" = 0 ]; then
    missing=1
    if [ "$termux" = 1 ]; then
      printf 'missing: C compiler. Install with: pkg install clang\n' >&2
    elif [ "$os" = Darwin ]; then
      printf 'missing: C compiler. Install with: xcode-select --install\n' >&2
    else
      printf 'missing: C compiler. Install with: sudo apt install gcc (or clang)\n' >&2
    fi
  fi
fi

if [ "$missing" = 1 ]; then
  exit 1
fi

if [ -n "${PRANISH_PREFIX:-}" ]; then
  dest_prefix=$PRANISH_PREFIX
elif [ -n "${PREFIX:-}" ] && [ -w "$PREFIX" ]; then
  dest_prefix=$PREFIX
else
  dest_prefix=$HOME/.local
fi
bin_dir=$dest_prefix/bin

(cd "$root/compiler" && cargo build --release)

mkdir -p "$bin_dir"
if [ ! -w "$bin_dir" ]; then
  printf 'cannot write to %s (set PRANISH_PREFIX to a writable folder)\n' "$bin_dir" >&2
  exit 1
fi

cp "$root/compiler/target/release/pranish" "$bin_dir/pranish.tmp"
chmod 755 "$bin_dir/pranish.tmp"
mv -f "$bin_dir/pranish.tmp" "$bin_dir/pranish"

"$bin_dir/pranish" --version
printf 'installed to %s/pranish\n' "$bin_dir"

case ":${PATH:-}:" in
  *":$bin_dir:"*) ;;
  *)
    printf 'add this to your shell profile to run pranish from anywhere:\n'
    printf '  export PATH="%s:$PATH"\n' "$bin_dir"
    ;;
esac
