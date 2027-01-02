#!/usr/bin/env sh
set -eu

root=$(cd "$(dirname "$0")/.." && pwd)
dist_dir=${PRANISH_DIST:-$root/dist}
ver=${PRANISH_VERSION:-$(sed -n 's/^version = "\([^"]*\)"/\1/p' "$root/compiler/Cargo.toml" 2>/dev/null | head -n 1)}
if [ -z "$ver" ]; then
  ver="0.2.0"
fi

raw_os=$(uname -s)
case "$raw_os" in
  Darwin) os=macos ;;
  Linux) os=linux ;;
  FreeBSD) os=freebsd ;;
  OpenBSD) os=openbsd ;;
  NetBSD) os=netbsd ;;
  *) os=$(printf '%s' "$raw_os" | tr '[:upper:]' '[:lower:]') ;;
esac

raw_arch=$(uname -m)
case "$raw_arch" in
  x86_64|amd64) arch=x86_64 ;;
  arm64|aarch64) arch=arm64 ;;
  *) arch=$raw_arch ;;
esac

libc=none
if [ "$os" = linux ]; then
  if ldd --version 2>&1 | grep -qi musl; then
    libc=musl
  elif command -v ldd >/dev/null 2>&1 && ldd --version 2>&1 | grep -qiE 'glibc|gnu'; then
    libc=glibc
  elif [ -f /lib/ld-musl-x86_64.so.1 ] || [ -f /lib/ld-musl-aarch64.so.1 ]; then
    libc=musl
  else
    libc=unknown
  fi
fi

cc_found=none
if [ -n "${CC:-}" ]; then
  cc_found=$CC
else
  for c in clang gcc cc zig; do
    if command -v "$c" >/dev/null 2>&1; then
      cc_found=$c
      break
    fi
  done
fi

cargo_found=no
if command -v cargo >/dev/null 2>&1; then
  cargo_found=yes
fi

existing_pranish=none
if command -v pranish >/dev/null 2>&1; then
  existing_pranish=$(command -v pranish)
fi

printf 'detected: os=%s arch=%s libc=%s cc=%s cargo=%s existing=%s\n' "$os" "$arch" "$libc" "$cc_found" "$cargo_found" "$existing_pranish"

if [ -n "${PRANISH_PREFIX:-}" ]; then
  dest_prefix=$PRANISH_PREFIX
elif [ -n "${PREFIX:-}" ] && [ -w "$PREFIX" ]; then
  dest_prefix=$PREFIX
else
  dest_prefix=$HOME/.local
fi
bin_dir=$dest_prefix/bin

sha256_of() {
  if command -v sha256sum >/dev/null 2>&1; then
    sha256sum "$1" | awk '{print $1}'
  elif command -v shasum >/dev/null 2>&1; then
    shasum -a 256 "$1" | awk '{print $1}'
  elif command -v openssl >/dev/null 2>&1; then
    openssl dgst -sha256 "$1" | awk '{print $NF}'
  else
    printf ''
  fi
}

verify_checksum() {
  archive_path=$1
  archive_name=$(basename "$archive_path")
  sums_file="$dist_dir/SHA256SUMS"
  if [ ! -f "$sums_file" ]; then
    printf 'checksum: SHA256SUMS not found in %s (skipping)\n' "$dist_dir"
    return 0
  fi
  expected=$(awk -v f="$archive_name" '$2 == f {print $1; exit}' "$sums_file")
  if [ -z "$expected" ]; then
    printf 'checksum: %s not listed in SHA256SUMS\n' "$archive_name" >&2
    return 1
  fi
  actual=$(sha256_of "$archive_path")
  if [ -z "$actual" ]; then
    printf 'checksum: no sha256 tool available\n' >&2
    return 1
  fi
  if [ "$actual" != "$expected" ]; then
    printf 'checksum mismatch for %s: expected %s, got %s\n' "$archive_name" "$expected" "$actual" >&2
    return 1
  fi
  printf 'checksum: ok (%s)\n' "$archive_name"
  return 0
}

pick_archive() {
  if [ "$os" = linux ] && [ "$libc" = glibc ] && [ -f "$dist_dir/pranish-$ver-linux-$arch-glibc.tar.gz" ]; then
    printf '%s' "$dist_dir/pranish-$ver-linux-$arch-glibc.tar.gz"
    return 0
  fi
  if [ -f "$dist_dir/pranish-$ver-$os-$arch.tar.gz" ]; then
    printf '%s' "$dist_dir/pranish-$ver-$os-$arch.tar.gz"
    return 0
  fi
  printf ''
}

archive=$(pick_archive)
mkdir -p "$bin_dir"
if [ ! -w "$bin_dir" ]; then
  printf 'cannot write to %s (set PRANISH_PREFIX to a writable folder)\n' "$bin_dir" >&2
  exit 1
fi

if [ -n "$archive" ]; then
  verify_checksum "$archive"
  stage=$(mktemp -d)
  trap 'rm -rf "$stage"' EXIT
  tar -xzf "$archive" -C "$stage"
  bin_src=$(find "$stage" -maxdepth 2 -type f -name pranish | head -n 1)
  if [ -z "$bin_src" ]; then
    printf 'archive %s did not contain pranish binary\n' "$archive" >&2
    exit 1
  fi
  cp "$bin_src" "$bin_dir/pranish.tmp"
  chmod 755 "$bin_dir/pranish.tmp"
  mv -f "$bin_dir/pranish.tmp" "$bin_dir/pranish"
  printf 'installed binary from %s to %s/pranish\n' "$(basename "$archive")" "$bin_dir"
elif [ "$cargo_found" = yes ] && [ -f "$root/compiler/Cargo.toml" ]; then
  printf 'no prebuilt archive for %s-%s; building from source with cargo\n' "$os" "$arch"
  (cd "$root/compiler" && cargo build --release)
  cp "$root/compiler/target/release/pranish" "$bin_dir/pranish.tmp"
  chmod 755 "$bin_dir/pranish.tmp"
  mv -f "$bin_dir/pranish.tmp" "$bin_dir/pranish"
  printf 'built and installed to %s/pranish\n' "$bin_dir"
else
  printf 'no prebuilt package for %s-%s in %s and cargo is not installed\n' "$os" "$arch" "$dist_dir" >&2
  exit 1
fi

case ":${PATH:-}:" in
  *":$bin_dir:"*) ;;
  *)
    profile=""
    if [ -n "${PRANISH_NO_PROFILE:-}" ]; then
      profile=""
    elif [ -f "$HOME/.zshrc" ]; then
      profile="$HOME/.zshrc"
    elif [ -f "$HOME/.bashrc" ]; then
      profile="$HOME/.bashrc"
    elif [ -f "$HOME/.profile" ]; then
      profile="$HOME/.profile"
    fi
    if [ -n "$profile" ]; then
      if ! grep -Fq "$bin_dir" "$profile" 2>/dev/null; then
        printf '\nexport PATH="%s:$PATH"\n' "$bin_dir" >> "$profile"
        printf 'added %s to %s\n' "$bin_dir" "$profile"
      fi
    else
      printf 'add to PATH: export PATH="%s:$PATH"\n' "$bin_dir"
    fi
    ;;
esac

"$bin_dir/pranish" version
if "$bin_dir/pranish" doctor >/dev/null 2>&1; then
  "$bin_dir/pranish" doctor
else
  printf 'self-test: pranish version ok (cc=%s)\n' "$cc_found"
fi
