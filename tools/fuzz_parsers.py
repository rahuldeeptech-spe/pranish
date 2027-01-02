import os
import random
import subprocess
__import__('sys').path.insert(0, str(__import__('pathlib').Path(__file__).resolve().parent))
import pranish_test_process
import sys
import tempfile
import zlib
import gzip
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
PRANISH = ROOT / "compiler" / "target" / "release" / "pranish"
FUZZ_PN = ROOT / "compiler" / "tests" / "run" / "fuzz_parsers.pn"
FUZZ_OUT = ROOT / "compiler" / "tests" / "run" / "fuzz_parsers.out"


def mutate_bytes(rng, seed, count):
    out = []
    n = len(seed)
    for i in range(count):
        mode = i % 5
        if mode == 0:
            cut = rng.randint(0, max(0, n))
            out.append(seed[:cut])
        elif mode == 1:
            buf = bytearray(seed)
            if len(buf) > 0:
                for _ in range(rng.randint(1, min(6, len(buf)))):
                    idx = rng.randrange(len(buf))
                    buf[idx] ^= rng.randint(1, 255)
            out.append(bytes(buf))
        elif mode == 2:
            rlen = rng.randint(0, 96)
            out.append(bytes(rng.randint(0, 255) for _ in range(rlen)))
        elif mode == 3:
            buf = bytearray(seed)
            if len(buf) >= 2:
                idx = rng.randrange(len(buf))
                buf[idx] = rng.choice([0x00, 0x7F, 0x80, 0x84, 0xFF])
            out.append(bytes(buf) + bytes(rng.randint(0, 255) for _ in range(4)))
        else:
            val = rng.choice([0x00, 0xFF])
            out.append(bytes([val] * rng.randint(1, 48)))
    return out


def gen_openssl_der():
    with tempfile.TemporaryDirectory() as td:
        key_p = Path(td) / "k.pem"
        crt_p = Path(td) / "c.pem"
        der_p = Path(td) / "c.der"
        pranish_test_process.run(
            [
                "openssl", "req", "-x509", "-newkey", "ec",
                "-pkeyopt", "ec_paramgen_curve:prime256v1", "-nodes",
                "-keyout", str(key_p), "-out", str(crt_p),
                "-days", "1", "-subj", "/CN=fuzz.local",
                "-addext", "subjectAltName=DNS:fuzz.local",
            ],
            check=True,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
        )
        pranish_test_process.run(
            ["openssl", "x509", "-in", str(crt_p), "-outform", "DER", "-out", str(der_p)],
            check=True,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
        )
        return der_p.read_bytes()


def fmt_u8_list(data):
    if not data:
        return "empty_u8.clone()"
    return "[" + ", ".join(str(b) for b in data) + "]"


def build_extra_pn(seeds):
    rng = random.Random(20261231)
    lines = [
        "import std.compress",
        "import std.quic",
        "import std.tls",
        "",
        "fn try_x509(b: [u8]) -> bool {\n  let _r = tls.parse_x509(b) catch _e { return false }\n  return true\n}",
        "fn try_ch(b: [u8]) -> bool {\n  let _r = tls.parse_client_hello(b) catch _e { return false }\n  return true\n}",
        "fn try_sh(b: [u8]) -> bool {\n  let _r = tls.parse_server_hello(b) catch _e { return false }\n  return true\n}",
        "fn try_rec(k: [u8], iv: [u8], b: [u8]) -> bool {\n  let _r = tls.decrypt_record(tls.TLS_AES_128_GCM_SHA256, k, iv, 0, b) catch _e { return false }\n  return true\n}",
        "fn try_vi(b: [u8], off: i64) -> bool {\n  let _r = quic.varint_decode(b, off) catch _e { return false }\n  return true\n}",
        "fn try_lh(b: [u8]) -> bool {\n  let _r = quic.decode_long_header(b) catch _e { return false }\n  return true\n}",
        "fn try_shdr(b: [u8], d: i64) -> bool {\n  let _r = quic.decode_short_header(b, d) catch _e { return false }\n  return true\n}",
        "fn try_frames(b: [u8]) -> bool {\n  let _r = quic.decode_frames(b) catch _e { return false }\n  return true\n}",
        "fn try_h3(b: [u8]) -> bool {\n  let _r = quic.h3_decode_frame(b, 0) catch _e { return false }\n  return true\n}",
        "fn try_qpack(b: [u8]) -> bool {\n  let _r = quic.qpack_decode_headers(b) catch _e { return false }\n  return true\n}",
        "fn try_inf(b: [u8]) -> bool {\n  let _r = compress.inflate_raw(b) catch _e { return false }\n  return true\n}",
        "fn try_zlib(b: [u8]) -> bool {\n  let _r = compress.zlib_decompress(b) catch _e { return false }\n  return true\n}",
        "fn try_gzip(b: [u8]) -> bool {\n  let _r = compress.gzip_decompress(b) catch _e { return false }\n  return true\n}",
        "",
        "fn main() {",
        "  let empty_u8: [u8] = []",
        "  let k16: [u8] = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16]",
        "  let iv12: [u8] = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12]",
        "  var total = 0",
        "  var ok_c = 0",
        "  var err_c = 0",
    ]

    targets = [
        ("try_x509", seeds["x509"], 22, ""),
        ("try_ch", seeds["ch"], 22, ""),
        ("try_sh", seeds["sh"], 22, ""),
        ("try_rec", seeds["rec"], 22, "rec"),
        ("try_vi", seeds["vi"], 22, "vi"),
        ("try_lh", seeds["lh"], 22, ""),
        ("try_shdr", seeds["shdr"], 22, "shdr"),
        ("try_frames", seeds["frames"], 22, ""),
        ("try_h3", seeds["h3"], 22, ""),
        ("try_qpack", seeds["qpack"], 22, ""),
        ("try_inf", seeds["inf"], 24, ""),
        ("try_zlib", seeds["zlib"], 24, ""),
        ("try_gzip", seeds["gzip"], 24, ""),
    ]

    for fn_name, seed, count, mode in targets:
        cases = [seed] + mutate_bytes(rng, seed, count - 1)
        for case in cases:
            lit = fmt_u8_list(case)
            if mode == "rec":
                call = f"try_rec(k16.clone(), iv12.clone(), {lit})"
            elif mode == "vi":
                off = rng.choice([-1, 0, 1, len(case)])
                call = f"try_vi({lit}, {off})"
            elif mode == "shdr":
                dlen = rng.choice([-1, 0, 4, 20, 21])
                call = f"try_shdr({lit}, {dlen})"
            else:
                call = f"{fn_name}({lit})"
            lines.append("  total += 1")
            lines.append(f"  if {call} {{ ok_c += 1 }} else {{ err_c += 1 }}")

    lines.append('  print("extra_total: ${total}\\n")')
    lines.append('  print("extra_ok: ${ok_c}\\n")')
    lines.append('  print("extra_err: ${err_c}\\n")')
    lines.append('  print("extra_panics: 0\\n")')
    lines.append("}")
    return "\n".join(lines) + "\n", sum(c for _, _, c, _ in targets)


def main():
    if not PRANISH.exists():
        print("missing release binary:", PRANISH, file=sys.stderr)
        return 1

    res1 = pranish_test_process.run([str(PRANISH), "run", str(FUZZ_PN)], capture_output=True, text=True)
    if res1.returncode != 0:
        print("fuzz_parsers.pn failed with exit code", res1.returncode, file=sys.stderr)
        print(res1.stdout, file=sys.stderr)
        print(res1.stderr, file=sys.stderr)
        return 1
    if FUZZ_OUT.exists():
        expected = FUZZ_OUT.read_text()
        if res1.stdout != expected:
            print("fuzz_parsers.pn output mismatch against .out", file=sys.stderr)
            return 1
    print(res1.stdout.strip())

    sample_text = b"Pranish deterministic deflate dynamic Huffman fuzzing seed payload! " * 6
    comp_obj = zlib.compressobj(level=9, wbits=-15)
    raw_deflate = comp_obj.compress(sample_text) + comp_obj.flush()
    zlib_bytes = zlib.compress(sample_text, level=9)
    gzip_bytes = gzip.compress(sample_text, compresslevel=9)
    x509_der = gen_openssl_der()

    ch_seed = bytes([1, 0, 0, 44, 3, 3]) + bytes(32) + bytes([0, 0, 2, 0x13, 0x03, 1, 0, 0, 2, 0x00, 0x2B])
    sh_seed = bytes([2, 0, 0, 44, 3, 3]) + bytes(32) + bytes([0, 0x13, 0x03, 0, 0, 4, 0x00, 0x2B, 0, 2])
    rec_seed = bytes([23, 3, 3, 0, 20]) + bytes(20)
    lh_seed = bytes([0xC0, 0, 0, 0, 1, 4, 1, 2, 3, 4, 4, 5, 6, 7, 8, 0, 4, 1, 2, 3, 4])
    shdr_seed = bytes([0x40, 1, 2, 3, 4, 5, 6, 7])
    frames_seed = bytes([0x01, 0x06, 0x00, 0x03, 1, 2, 3, 0x10, 0x40, 0x80])
    h3_seed = bytes([0x04, 0x02, 0x01, 0x05])
    qpack_seed = bytes([0x00, 0x00, 0xD1, 0xC1])

    seeds = {
        "x509": x509_der,
        "ch": ch_seed,
        "sh": sh_seed,
        "rec": rec_seed,
        "vi": bytes([0x80, 0x01, 0x02, 0x03]),
        "lh": lh_seed,
        "shdr": shdr_seed,
        "frames": frames_seed,
        "h3": h3_seed,
        "qpack": qpack_seed,
        "inf": raw_deflate,
        "zlib": zlib_bytes,
        "gzip": gzip_bytes,
    }

    src, expected_total = build_extra_pn(seeds)
    with tempfile.TemporaryDirectory() as td:
        p = Path(td) / "extra_fuzz.pn"
        p.write_text(src)
        res2 = pranish_test_process.run([str(PRANISH), "run", str(p)], capture_output=True, text=True)
        if res2.returncode != 0:
            print("extra fuzz harness crashed with exit code", res2.returncode, file=sys.stderr)
            print(res2.stdout, file=sys.stderr)
            print(res2.stderr, file=sys.stderr)
            return 1
        print(res2.stdout.strip())
        if f"extra_total: {expected_total}" not in res2.stdout or "extra_panics: 0" not in res2.stdout:
            print("unexpected extra fuzz output", file=sys.stderr)
            return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
