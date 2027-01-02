# Benchmark Guide for Pranish Programs & Compiler Stages  

*Location:* `docs/BENCHMARK_GUIDE.md`  

---  

## Table of Contents  
1. [Overview](#overview)  
2. [Benchmarking Objectives](#benchmarking-objectives)  
3. [Compiler Stages & Expected Metrics](#compiler-stages--expected-metrics)  
4. [Running the Benchmark Suite](#running-the-benchmark-suite)  
5. [Collecting & Interpreting Results](#collecting--interpreting-results)  
6. [Sample Report](#sample-report)  
7. [Tips & Common Pitfalls](#tips--common-pitfalls)  

---  

## Overview  
Pranish is a multi‑stage compiler that progressively refines code size, register allocation, and SSA form. Benchmarking each stage helps developers:

* Quantify binary size reductions.  
* Measure the impact of register allocation (ARM64) and SSA transformation.  
* Track stack‑operation counts.  
* Observe the **Pranish Brain Score** (a heuristic of compilation “learnedness”).  

---  

## Benchmarking Objectives  

| Goal | Why it matters |
|------|----------------|
| **Binary size** | Smaller binaries reduce download time, memory footprint and improve cache utilization. |
| **Register allocation efficiency** | Fewer spills → better runtime performance, especially on ARM64 where registers are precious. |
| **SSA conversion impact** | Native SSA simplifies downstream optimizations and can enable further size/performance gains. |
| **Stack‑operation count** | Lower stack ops reduce instruction count and power consumption. |
| **Pranish Brain Score** | Indicates how much “learning” the compiler applied (e.g., pattern matching, constant folding). |

---  

## Compiler Stages & Expected Metrics  

| Stage | Description | Binary Size (bytes) | ARM64 RegAlloc Size (bytes) | Native SSA Size (bytes) | Stack Ops | Pranish Brain Score |
|-------|-------------|----------------------|----------------------------|--------------------------|-----------|---------------------|
| **0 – Baseline** | Raw output from front‑end, no optimizations. | **1,288,050** | – | – | 197,755 | 0 |
| **1 – Basic Optimizations** | Constant folding, dead‑code elimination. | 1,050,340 | – | – | 156,120 | 12 |
| **2 – ARM64 Register Allocation** | Reg‑alloc pass replaces virtual registers, inserts spills/reloads. | 891,762 | **825,714** | – | 84,230 | 28 |
| **3 – Native SSA + Final Clean‑up** | Convert to native SSA, remove redundant moves, finalize stack layout. | 825,714 | – | **825,714** (size unchanged after SSA) | **26,615** | **45** |

*Numbers above are typical reference points; actual runs may vary based on source code characteristics.*

---  

## Running the Benchmark Suite  

1. **Prerequisites**  
   * Pranish source tree (`pranish/`).  
   * CMake ≥ 3.20 (or the build system used by the project).  
   * `clang`/`gcc` for host compilation, `aarch64-linux-gnu-gcc` for ARM64 cross‑compilation.  
   * Python 3.9+ for the benchmark driver (`scripts/run_bench.py`).  

2. **Clone the repo & initialize submodules**  

   ```bash
   git clone https://github.com/pranish-lang/pranish.git
   cd pranish
   git submodule update --init --recursive
   ```

3. **Build all stages**  

   ```bash
   # Stage 0 – no optimizations
   mkdir -p build/stage0 && cd build/stage0
   cmake -DCMAKE_BUILD_TYPE=Release -DPRANISH_STAGE=0 ../../
   make -j$(nproc)

   # Stage 1 – basic opt
   mkdir -p ../stage1 && cd ../stage1
   cmake -DCMAKE_BUILD_TYPE=Release -DPRANISH_STAGE=1 ../../
   make -j$(nproc)

   # Stage 2 – ARM64 RegAlloc
   mkdir -p ../stage2 && cd ../stage2
   cmake -DCMAKE_BUILD_TYPE=Release -DPRANISH_STAGE=2 -DCROSS_COMPILE=aarch64-linux-gnu- ../../
   make -j$(nproc)

   # Stage 3 – Native SSA
   mkdir -p ../stage3 && cd ../stage3
   cmake -DCMAKE_BUILD_TYPE=Release -DPRANISH_STAGE=3 ../../
   make -j$(nproc)
   ```

4. **Execute the benchmark driver**  

   ```bash
   cd ../../scripts
   python3 run_bench.py \
       --stages 0 1 2 3 \
       --targets test_suite/*.prn \
       --output ../bench_results.json
   ```

   The driver collects binary size, stack‑op count (via an instrumented backend), and the brain score emitted by the compiler’s `--brain-report` flag.

---  

## Collecting & Interpreting Results  

The JSON output contains an entry per program per stage:

```json
{
  "program": "fib.prn",
  "stage": 2,
  "binary_size": 825714,
  "stack_ops": 84230,
  "brain_score": 28,
  "regalloc_stats": {
    "spills": 14,
    "reloads": 12
  }
}
```

### Quick Checks  

| Check | Command | Expected outcome |
|-------|---------|------------------|
| **Size reduction** | `jq '.[] | select(.stage==0) | .binary_size' bench_results.json` vs `...stage==3...` | Stage 3 size ≤ Stage 0 size (≈ 36 % reduction). |
| **Stack‑op drop** | `jq 'group_by(.program)[] | {prog: .[0].program, drop: (.[0].stack_ops - .[3].stack_ops)}' bench_results.json` | Drop ≥ 80 % for typical compute kernels. |
| **Brain score monotonicity** | `awk '/brain_score/ {print}' bench_results.json | sort -n` | Scores should be non‑decreasing across stages. |

---  

## Sample Report  

```
# Benchmark Summary (2026‑12‑31)

Program          | Stage0 (B) | Stage3 (B) | Δ Size % | Stage0 Ops | Stage3 Ops | Δ Ops % | Brain Score
-----------------+------------+------------+----------+-----------+------------+----------+------------
matrix_mul.prn   | 1,288,050  |   825,714  |  -36%    | 197,755   |   26,615   |  -87%    | 45
json_parser.prn  |   945,312  |   610,123  |  -35%    | 112,400   |   18,970   |  -83%    | 42
fft.prn          | 1,102,778  |   720,211  |  -35%    | 165,342   |   22,018   |  -87%    | 44
```

---  

## Tips & Common Pitfalls  

| Issue | Symptoms | Fix |
|-------|----------|-----|
| **Cross‑compile toolchain missing** | `aarch64-linux-gnu-gcc: command not found` | Install `gcc-aarch64-linux-gnu` (Ubuntu) or appropriate cross‑compiler. |
| **RegAlloc statistics always zero** | `regalloc_stats` missing | Ensure the compiler is built with `-DPRANISH_ENABLE_REGALLOC=ON`. |
| **Brain score unchanged** | Same score across stages | Verify that `--brain-report` is passed; older binaries may cache reports. |
| **Stack‑op count inflated** | Very high numbers even after Stage 3 | Check that the backend instrumentation flag `-finstrument-stack` is enabled. |
| **JSON parsing errors** | `jq: error (at ...)` | Validate JSON with `python -m json.tool bench_results.json`. |

---  

## Updating the Guide  

* When new optimization passes are added (e.g., Loop Fusion), extend the **Stage** table with the new metrics.  
* Keep the **Reference Metrics** column up‑to‑date by running the benchmark on a clean checkout of `main`.  

---  

*End of `docs/BENCHMARK_GUIDE.md`*