import pathlib, subprocess, tempfile, time
__import__('sys').path.insert(0, str(__import__('pathlib').Path(__file__).resolve().parent))
import pranish_test_process

ROOT = pathlib.Path(__file__).resolve().parent.parent
PRANISH = ROOT / "compiler" / "target" / "release" / "pranish"

FIB_PN = """fn fib(n: i64) -> i64 {
  if n <= 1 { return n }
  return fib(n - 1) + fib(n - 2)
}
fn main() {
  print(fib(34))
}
"""

FIB_C = r"""#include <stdio.h>
#include <stdint.h>
static int64_t fib(int64_t n) { return n <= 1 ? n : fib(n - 1) + fib(n - 2); }
int main(void) { printf("%lld\n", (long long)fib(34)); return 0; }
"""

SIMD_PN = """import std.simd
fn main() {
  var a: [f64] = []
  var b: [f64] = []
  var i: i64 = 0
  while i < 200000 {
    a.push((f64.from(i % 13) ?? 0.0) + 1.0)
    b.push((f64.from(i % 11) ?? 0.0) + 0.5)
    i = i + 1
  }
  var acc: f64 = 0.0
  var r: i64 = 0
  while r < 50 {
    acc = acc + simd.dot_f64(a, b)
    r = r + 1
  }
  print("${simd.isa()}:${acc > 0.0}")
}
"""

METAL_PN = """import std.tensor
fn mk(n: i64, v: f64) -> [[f64]] {
  var m: [[f64]] = []
  for _r in 0..n {
    var row: [f64] = []
    for _c in 0..n { row.push(v) }
    m.push(row)
  }
  return m
}
fn main() {
  let ta = mk(128, 0.25)
  let tb = mk(128, 0.5)
  let c = tensor.matmul_gpu(ta, tb) ?? []
  print("${tensor.gpu_backend()}:${c.len()}x${c[0].len()}")
}
"""

def bench_cmd(cmd):
    t0 = time.perf_counter()
    out = pranish_test_process.check_output(cmd, text=True).strip()
    dt = (time.perf_counter() - t0) * 1000.0
    return dt, out

def main():
    with tempfile.TemporaryDirectory() as td:
        d = pathlib.Path(td)
        (d / "fib.pn").write_text(FIB_PN, encoding="utf-8")
        (d / "fib.c").write_text(FIB_C, encoding="utf-8")
        (d / "simd.pn").write_text(SIMD_PN, encoding="utf-8")
        (d / "metal.pn").write_text(METAL_PN, encoding="utf-8")
        pranish_test_process.check_call([str(PRANISH), "build", str(d / "fib.pn"), "-o", str(d / "fib_pn")])
        pranish_test_process.check_call(["cc", "-O3", str(d / "fib.c"), "-o", str(d / "fib_c")])
        pranish_test_process.check_call([str(PRANISH), "build", str(d / "simd.pn"), "-o", str(d / "simd_pn")])
        pranish_test_process.check_call([str(PRANISH), "build", str(d / "metal.pn"), "-o", str(d / "metal_pn")])

        t_pn, out_pn = bench_cmd([str(d / "fib_pn")])
        t_c, out_c = bench_cmd([str(d / "fib_c")])
        t0 = time.perf_counter()
        def py_fib(n): return n if n <= 1 else py_fib(n - 1) + py_fib(n - 2)
        out_py = str(py_fib(34))
        t_py = (time.perf_counter() - t0) * 1000.0
        t_simd, out_simd = bench_cmd([str(d / "simd_pn")])
        t_metal, out_metal = bench_cmd([str(d / "metal_pn")])

        print(f"fib(34) Pranish native : {t_pn:7.2f} ms (out={out_pn})")
        print(f"fib(34) C (-O3)        : {t_c:7.2f} ms (out={out_c})")
        print(f"fib(34) Python 3       : {t_py:7.2f} ms (out={out_py}, Pranish is {t_py/max(t_pn,0.01):.1f}x faster)")
        print(f"SIMD 50x200K dot_f64   : {t_simd:7.2f} ms ({out_simd})")
        print(f"GPU 128x128 matmul_gpu : {t_metal:7.2f} ms ({out_metal})")

if __name__ == "__main__":
    main()
