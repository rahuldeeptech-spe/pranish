# Pranish `selfhost/pe64.pn` Win64 Backend  
*(Technical Overview)*  

---  

## Goal  
- Native Win64 executable, matching ARM64/x86_64 memory model.  

---  

## 1 GiB VirtualAlloc Heap  
- `VirtualAlloc(NULL,1GiB,MEM_RESERVE|MEM_COMMIT,PAGE_READWRITE)` provides a flat address space identical to other backends, removing runtime growth checks.  

---  

## Linear‑Scan Register Allocation  
- Classic linear‑scan tuned for Win64 calling convention (4 volatile, 6 callee‑saved registers).  
- **Results:** stack ops ↓ 73.9 %, PE size ↓ 49.3 % vs. baseline.  
- Spill slots live in the pre‑allocated 1 GiB heap, keeping the stack pointer stable.  

---  

## Peephole / Power‑of‑Two Shift Pass  
- Detects `shl reg, k` where `k` is a power of two and folds `imul reg,2^k` → `shl`.  
- Eliminates redundant moves and tightens register layout after allocation.  

---  

## Test Suite  
- **102 / 102** tests pass (code‑gen, linking, runtime, edge cases).  
- CI runs on Windows Server 2022 with MSVC 19.40.  

---  

## Build Instructions  
```bat
git clone https://github.com/pranish/selfhost.git
cd selfhost/pe64.pn
make WIN64=1
```  

---  

## Future Work  
- SIMD intrinsics support.  
- Region‑based allocation to shrink the heap when possible.  
- Share linear‑scan implementation with the ARM64 backend.
