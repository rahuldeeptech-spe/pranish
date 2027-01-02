import os
import socket
import subprocess
__import__('sys').path.insert(0, str(__import__('pathlib').Path(__file__).resolve().parent))
import pranish_test_process
import sys
import tempfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
PRANISH = ROOT / "compiler" / "target" / "release" / "pranish"


def free_port():
    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


def wait_port(port, timeout=5.0):
    deadline = time.time() + timeout
    while time.time() < deadline:
        with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as s:
            if s.connect_ex(("127.0.0.1", port)) == 0:
                return True
        time.sleep(0.05)
    return False


def make_client_pn(port, der_bytes):
    der_lit = "[" + ", ".join(str(b) for b in der_bytes) + "]"
    return "\n".join([
        "import std.net",
        "import std.tls",
        "",
        "fn run_client() fails tls.TlsError {",
        f"  let der: [u8] = {der_lit}",
        "  let parsed = tls.parse_x509(der)?",
        '  print("x509_cn: ${parsed.subject_cn}\\n")',
        '  print("x509_san_count: ${parsed.san_dns.len()}\\n")',
        '  let match_lh = tls.cert_matches_hostname(parsed, "localhost")',
        '  print("x509_match_localhost: ${match_lh}\\n")',
        f'  let raw = net.connect("127.0.0.1", {port}) catch e {{',
        '    fail .Io("${e}")',
        "  }",
        "  var conn = tls.from_conn(raw)",
        '  conn.client_handshake("localhost") catch e {',
        "    conn.close()",
        "    fail e",
        "  }",
        '  print("handshake_ok: true\\n")',
        '  print("cipher_suite: ${conn.cipher_suite}\\n")',
        '  conn.send_str("GET / HTTP/1.0\\r\\nHost: localhost\\r\\n\\r\\n")?',
        "  var total_bytes = 0",
        "  var chunks = 0",
        "  while chunks < 16 {",
        "    let part = conn.recv(4096) catch _e { break }",
        "    if part.len() == 0 { break }",
        "    total_bytes += part.len()",
        "    chunks += 1",
        "  }",
        '  print("app_rx_bytes: ${total_bytes}\\n")',
        "  conn.close()",
        "}",
        "",
        "fn main() {",
        "  run_client() catch e {",
        '    print("client_error: ${e}\\n")',
        "  }",
        "}",
        "",
    ])


def run_suite_test(td, cert_pem, key_pem, der_bytes, suite_name):
    port = free_port()
    srv_cmd = [
        "openssl", "s_server",
        "-accept", f"127.0.0.1:{port}",
        "-cert", str(cert_pem),
        "-key", str(key_pem),
        "-tls1_3",
        "-ciphersuites", suite_name,
        "-www",
    ]
    srv = pranish_test_process.popen(
        srv_cmd,
        stdin=subprocess.DEVNULL,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
    )
    ok = False
    try:
        if not wait_port(port, timeout=5.0):
            return False, f"{suite_name}: s_server did not listen in time"
        client_pn = Path(td) / f"client_{suite_name}.pn"
        client_pn.write_text(make_client_pn(port, der_bytes))
        res = pranish_test_process.run(
            [str(PRANISH), "run", str(client_pn)],
            capture_output=True,
            text=True,
            timeout=20,
        )
        ok = (
            res.returncode == 0
            and "handshake_ok: true" in res.stdout
            and "client_error:" not in res.stdout
            and "app_rx_bytes: 0" not in res.stdout
        )
        detail = res.stdout.strip()
        if not detail:
            detail = f"rc={res.returncode} stderr={res.stderr.strip()}"
        elif res.stderr.strip():
            detail = detail + "\nstderr: " + res.stderr.strip()
        return ok, detail
    finally:
        srv.terminate()
        pranish_test_process.cleanup(srv)
        _, srv_err = srv.communicate(timeout=2)
        if not ok and srv_err:
            print("s_server_stderr:", srv_err.strip())


def main():
    if not PRANISH.exists():
        print("missing release binary:", PRANISH, file=sys.stderr)
        return 1

    with tempfile.TemporaryDirectory() as td:
        td_path = Path(td)
        cert_pem = td_path / "cert.pem"
        key_pem = td_path / "key.pem"
        cert_der = td_path / "cert.der"

        pranish_test_process.run(
            [
                "openssl", "req", "-x509",
                "-newkey", "ec", "-pkeyopt", "ec_paramgen_curve:prime256v1",
                "-nodes",
                "-keyout", str(key_pem),
                "-out", str(cert_pem),
                "-days", "1",
                "-subj", "/CN=localhost",
                "-addext", "subjectAltName=DNS:localhost",
            ],
            check=True,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
        )
        pranish_test_process.run(
            ["openssl", "x509", "-in", str(cert_pem), "-outform", "DER", "-out", str(cert_der)],
            check=True,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
        )
        der_bytes = cert_der.read_bytes()

        suites = [
            "TLS_CHACHA20_POLY1305_SHA256",
            "TLS_AES_128_GCM_SHA256",
        ]
        all_ok = True
        for suite in suites:
            ok, detail = run_suite_test(td, cert_pem, key_pem, der_bytes, suite)
            print(f"=== {suite} ===")
            print(detail)
            print(f"status: {'PASS' if ok else 'FAIL'}")
            if not ok:
                all_ok = False

        print("=== notes ===")
        print("x509_der_parse_and_san_check: exercised against live OpenSSL ECDSA P-256 cert")
        print("certificate_verify_transcript: included in handshake transcript hash for Finished")
        print("certificate_verify_sig_check: not implemented in std.tls (X.509 RSA/ECDSA signature verification pending)")
        return 0 if all_ok else 1


if __name__ == "__main__":
    sys.exit(main())
