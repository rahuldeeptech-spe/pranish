#!/usr/bin/env sh
set -eu

root=$(cd "$(dirname "$0")/.." && pwd)
out=${1:-$root/dist}
ver=$(sed -n 's/^version = "\([^"]*\)"/\1/p' "$root/compiler/Cargo.toml" | head -n 1)

raw_os=$(uname -s)
case "$raw_os" in
  Linux) os=linux ;;
  Darwin) os=macos ;;
  MINGW*|MSYS*|CYGWIN*) os=windows ;;
  *) os=$(printf '%s' "$raw_os" | tr '[:upper:]' '[:lower:]') ;;
esac

raw_arch=$(uname -m)
case "$raw_arch" in
  x86_64|amd64) arch=x86_64 ;;
  arm64|aarch64) arch=arm64 ;;
  *) arch=$raw_arch ;;
esac

(cd "$root/compiler" && cargo build --release)

bin="$root/compiler/target/release/pranish"
exe=pranish
if [ "$os" = windows ] && [ -f "$bin.exe" ]; then
  bin="$bin.exe"
  exe=pranish.exe
fi

mkdir -p "$out"
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT

pkg="pranish-$ver-$os-$arch"
pkg_dir="$stage/$pkg"
mkdir -p "$pkg_dir/docs" "$pkg_dir/examples"
cp "$bin" "$pkg_dir/$exe"
chmod 755 "$pkg_dir/$exe"
cp "$root/README.md" "$root/LICENSE-MIT" "$root/LICENSE-APACHE" "$pkg_dir/"
cp "$root/docs/LANGUAGE.md" "$pkg_dir/docs/"
if [ -f "$root/docs/INSTALL.md" ]; then
  cp "$root/docs/INSTALL.md" "$pkg_dir/docs/"
fi
cp -R "$root/examples/." "$pkg_dir/examples/"
COPYFILE_DISABLE=1 tar -C "$stage" -czf "$out/$pkg.tar.gz" "$pkg"
printf 'wrote %s\n' "$out/$pkg.tar.gz"

if [ "$os" = linux ] && command -v dpkg-deb >/dev/null 2>&1; then
  case "$arch" in
    x86_64) deb_arch=amd64 ;;
    arm64) deb_arch=arm64 ;;
    armv7l) deb_arch=armhf ;;
    *) deb_arch=$(dpkg --print-architecture 2>/dev/null || printf '%s' "$arch") ;;
  esac
  deb_dir="$stage/deb"
  mkdir -p "$deb_dir/DEBIAN" "$deb_dir/usr/bin" "$deb_dir/usr/share/doc/pranish"
  cp "$bin" "$deb_dir/usr/bin/pranish"
  chmod 755 "$deb_dir/usr/bin/pranish"
  cp "$root/LICENSE-MIT" "$root/LICENSE-APACHE" "$root/README.md" "$deb_dir/usr/share/doc/pranish/"
  cat >"$deb_dir/DEBIAN/control" <<EOF
Package: pranish
Version: $ver
Section: devel
Priority: optional
Architecture: $deb_arch
Maintainer: Pranish authors
Recommends: gcc | clang, libc6-dev, libsqlite3-0
Description: The Pranish (.pn) programming language compiler
EOF
  deb_file="$out/pranish_${ver}_${deb_arch}.deb"
  dpkg-deb --build --root-owner-group "$deb_dir" "$deb_file" >/dev/null
  printf 'wrote %s\n' "$deb_file"
else
  printf 'skip .deb: dpkg-deb not found or not Linux\n'
fi

if [ "$os" = linux ] && command -v rpmbuild >/dev/null 2>&1; then
  case "$arch" in
    x86_64) rpm_arch=x86_64 ;;
    arm64) rpm_arch=aarch64 ;;
    *) rpm_arch=$raw_arch ;;
  esac
  rpm_top="$stage/rpm"
  mkdir -p "$rpm_top/BUILD" "$rpm_top/RPMS" "$rpm_top/SOURCES" "$rpm_top/SPECS" "$rpm_top/SRPMS"
  cp "$bin" "$rpm_top/SOURCES/pranish"
  cp "$root/LICENSE-MIT" "$root/LICENSE-APACHE" "$root/README.md" "$rpm_top/SOURCES/"
  cat >"$rpm_top/SPECS/pranish.spec" <<EOF
%global debug_package %{nil}
Name: pranish
Version: $ver
Release: 1
Summary: The Pranish (.pn) programming language compiler
License: MIT OR Apache-2.0
BuildArch: $rpm_arch

%description
Pranish (.pn) is a compiled programming language.

%install
mkdir -p %{buildroot}/usr/bin
install -m 755 %{_sourcedir}/pranish %{buildroot}/usr/bin/pranish

%files
/usr/bin/pranish
EOF
  rpmbuild --define "_topdir $rpm_top" --target "$rpm_arch" -bb "$rpm_top/SPECS/pranish.spec" >/dev/null
  for f in "$rpm_top/RPMS/$rpm_arch/"*.rpm; do
    [ -e "$f" ] || continue
    cp "$f" "$out/"
    printf 'wrote %s\n' "$out/$(basename "$f")"
  done
else
  printf 'skip .rpm: rpmbuild not found or not Linux\n'
fi
