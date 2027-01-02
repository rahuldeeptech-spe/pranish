import gzip
import hashlib
import io
import os
import re
import subprocess
import sys
import tarfile
import tempfile
import zipfile
from pathlib import Path, PurePosixPath

ROOT = Path(__file__).resolve().parent.parent
TARGETS = [
    ("macos-arm64", "aarch64-apple-darwin", None, None),
    ("macos-x86_64", "x86_64-apple-darwin", None, None),
    ("linux-x86_64", "x86_64-unknown-linux-musl", "x86_64-linux-musl", "amd64"),
    ("linux-arm64", "aarch64-unknown-linux-musl", "aarch64-linux-musl", "arm64"),
    ("windows-x86_64", "x86_64-pc-windows-gnullvm", "x86_64-windows-gnu", None),
    ("windows-arm64", "aarch64-pc-windows-gnullvm", "aarch64-windows-gnu", None),
]
DROPPED = ["-Wl,--fix-cortex-a53-843419", "-lmsvcrt", "-l:libpthread.a", "-lgcc_eh", "-lgcc"]


def tool(name):
    return subprocess.check_output(["rustup", "which", name, "--toolchain", "stable"], text=True).strip()


def linker(folder, target):
    import ziglang

    zig = Path(ziglang.__file__).parent / "zig"
    skipped = "|".join(f"'{a}'" for a in DROPPED)
    script = folder / f"zig-{target}"
    script.write_text(
        "#!/bin/sh\nn=$#\ni=0\nwhile [ $i -lt $n ]; do\n  a=$1\n  shift\n"
        f'  case "$a" in\n    {skipped}) ;;\n    *) set -- "$@" "$a" ;;\n  esac\n  i=$((i+1))\ndone\n'
        f'exec "{zig}" cc -target {target} "$@"\n'
    )
    script.chmod(0o755)
    return str(script)


def build(folder, triple, zig_target):
    env = dict(os.environ, RUSTC=tool("rustc"))
    if zig_target:
        env[f"CARGO_TARGET_{triple.upper().replace('-', '_')}_LINKER"] = linker(folder, zig_target)
        env["RUSTFLAGS"] = "-C strip=none -C link-arg=-s"
        if "musl" in triple:
            env["RUSTFLAGS"] += " -C link-self-contained=no"
    out = ROOT / "compiler" / "target" / "cross"
    subprocess.run([tool("cargo"), "build", "--release", "--target", triple, "--target-dir", str(out)], cwd=ROOT / "compiler", env=env, check=True, capture_output=True)
    name = "pranish.exe" if "windows" in triple else "pranish"
    return out / triple / "release" / name


def contents(binary):
    files = [(binary.name, binary.read_bytes(), 0o755)]
    plain = ["README.md", "LICENSE-MIT", "LICENSE-APACHE", "docs/LANGUAGE.md", "docs/INSTALL.md"]
    plain += sorted(str(p.relative_to(ROOT)) for p in (ROOT / "examples").rglob("*.pn") if "design" not in p.parts)
    files += [(p, (ROOT / p).read_bytes(), 0o755 if p.endswith(".sh") else 0o644) for p in plain if (ROOT / p).exists()]
    return files


def tar_bytes(files, prefix):
    raw = io.BytesIO()
    with tarfile.open(fileobj=raw, mode="w", format=tarfile.GNU_FORMAT) as tar:
        folders = {str(f) for name, _, _ in files for f in PurePosixPath(name).parents} - {"."}
        for name in sorted(folders):
            info = tarfile.TarInfo(prefix + name)
            info.type, info.mode = tarfile.DIRTYPE, 0o755
            tar.addfile(info)
        for name, data, mode in files:
            info = tarfile.TarInfo(prefix + name)
            info.size, info.mode = len(data), mode
            tar.addfile(info, io.BytesIO(data))
    return gzip.compress(raw.getvalue(), mtime=0)


def deb(binary, version, arch):
    control = (
        f"Package: pranish\nVersion: {version}\nSection: devel\nPriority: optional\nArchitecture: {arch}\n"
        "Maintainer: Pranish authors\nRecommends: gcc | clang, libc6-dev, libsqlite3-0\n"
        "Description: The Pranish (.pn) programming language compiler\n"
    )
    data = [("usr/bin/pranish", binary.read_bytes(), 0o755)]
    data += [(f"usr/share/doc/pranish/{n}", (ROOT / n).read_bytes(), 0o644) for n in ["README.md", "LICENSE-MIT", "LICENSE-APACHE"]]
    members = [
        ("debian-binary", b"2.0\n"),
        ("control.tar.gz", tar_bytes([("control", control.encode(), 0o644)], "./")),
        ("data.tar.gz", tar_bytes(data, "./")),
    ]
    out = b"!<arch>\n"
    for name, body in members:
        out += f"{name:<16}{0:<12}{0:<6}{0:<6}{'100644':<8}{len(body):<10}`\n".encode() + body
        out += b"\n" if len(body) % 2 else b""
    return out


def main():
    version = re.search(r'(?m)^version = "([^"]+)"', (ROOT / "compiler" / "Cargo.toml").read_text())[1]
    dist = ROOT / "dist"
    dist.mkdir(exist_ok=True)
    wanted = sys.argv[1:]
    made = []
    with tempfile.TemporaryDirectory() as folder:
        for system, triple, zig_target, deb_arch in TARGETS:
            if wanted and system not in wanted:
                continue
            binary = build(Path(folder), triple, zig_target)
            package = f"pranish-{version}-{system}"
            files = contents(binary)
            if system.startswith("windows"):
                path = dist / f"{package}.zip"
                with zipfile.ZipFile(path, "w", zipfile.ZIP_DEFLATED) as z:
                    for name, data, _ in files:
                        z.writestr(f"{package}/{name}", data)
            else:
                path = dist / f"{package}.tar.gz"
                path.write_bytes(tar_bytes(files, f"{package}/"))
            made.append(path)
            if deb_arch:
                path = dist / f"pranish_{version}_{deb_arch}.deb"
                path.write_bytes(deb(binary, version, deb_arch))
                made.append(path)
    sums = "".join(f"{hashlib.sha256(p.read_bytes()).hexdigest()}  {p.name}\n" for p in made)
    (dist / "SHA256SUMS").write_text(sums)
    for p in made:
        print(f"{p.stat().st_size / 1e6:6.2f} MB  {p.relative_to(ROOT)}")


if __name__ == "__main__":
    main()
