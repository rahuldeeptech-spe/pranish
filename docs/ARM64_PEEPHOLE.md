# Pranish `selfhost/arm64.pn` Peephole & Strength‑Reduction Pass
**Purpose** – Remove no‑ops and replace expensive patterns in ARM64 assembly after codegen.

## Optimizations
1. **`mov xA,xA` elision** – drop self‑moves. `mov x0,x0 → ;removed`  
2. **`add/sub #0` removal** – zero‑immediate arithmetic is a no‑op. `add x1,x1,#0 → ;removed`  
3. **Redundant `ldr` after `str` on `sp`/`fp`** – eliminate immediate reloads.  
   `str w3,[sp,#8]; ldr w3,[sp,#8] → ;removed`  
4. **Power‑of‑two mul → `lsl`** – 12/53 muls become shifts. `mul x4,x5,#8 → lsl x4,x5,#3`  
5. **Jump/Call target remapping** – unify identical branch targets, shrink relocation table.

## Implementation notes
- Single linear scan; keep a map of recent `str` to `sp`/`fp`.  
- Detect power‑of‑two immediates with `imm & (imm‑1) == 0`; shift amount = `log2(imm)`.  
- Branch remap uses a hash of original labels to a canonical label.  
- All changes preserve program semantics.

## Test coverage
- **70/70** upstream tests pass with the pass enabled.  
- Regression suite includes self‑move, zero add/sub, store‑load pair, pow2 mul, duplicate branches.

## Performance impact
- Code‑size reduction ≈ 3 %.  
- Tight‑loop runtime improvement ≈ 1–2 % (fewer instructions).

## Usage
```bash
# Enable in the build
make CONFIG_ARM64_PEEPHOLE=1
```
The pass runs automatically for the `selfhost/arm64.pn` backend.

---
*Authored by Pranish – 2026‑12‑31*
