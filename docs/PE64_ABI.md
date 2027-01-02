# docs/PE64_ABI.md  

## Overview  
This document defines the **Pranish self‑hosted Windows x86‑64 PE32+ ABI** and the **linear‑scan register allocator** used by the compiler backend. It is a minimal, self‑contained subset of the Microsoft x64 calling convention, sufficient for generating binaries that link against `kernel32.dll` via the Import Address Table (IAT).

---

## 1. Calling Convention

| Category | Registers | Description |
|----------|-----------|-------------|
| **Argument passing** | `rcx`, `rdx`, `r8`, `r9` | First four integer / pointer arguments, left‑to‑right. |
| **Floating‑point arguments** | `xmm0`‑`xmm3` | First four SSE arguments, left‑to‑right. |
| **Additional arguments** | Stack (right‑to‑left) | Each argument occupies 8 bytes, aligned to 8 bytes. |
| **Return value** | `rax` (integer) / `xmm0` (float) | Larger structs returned via hidden pointer in `rcx`. |
| **Shadow space** | 32 bytes (`[rsp+0]` … `[rsp+0x1F]`) | Caller‑allocated space for callee to spill `rcx`, `rdx`, `r8`, `r9`. Must be reserved **before** the `call`. |
| **Stack alignment** | 16 byte | The stack pointer (`rsp`) must be 16‑byte aligned *at the point of a call instruction*. Since `call` pushes an 8‑byte return address, the caller must adjust `rsp` by `-0x20` (shadow) and any extra arguments, ensuring `(rsp + 8) % 16 == 0`. |
| **Callee‑saved registers** | `rbx`, `rbp`, `rdi`, `rsi`, `r12`‑`r15` | Must be preserved across calls. The callee may push/pop or otherwise save them. |
| **Volatile registers** | `rax`, `rcx`, `rdx`, `r8`‑`r11`, `xmm0`‑`xmm5` | May be overwritten by the callee. |
| **Red zone** | *Not used* | The ABI forbids using the 128‑byte red zone; the stack is fully managed. |

### 1.1 Function Prologue / Epilogue (Typical)

```asm
; ----- caller side -----
sub     rsp, 0x20                ; reserve shadow space
; (push additional args if needed)
call    MyFunc

; ----- callee side -----
push    rbp
push    rbx
push    rdi
push    rsi
push    r12
push    r13
push    r14
push    r15
sub     rsp, N                  ; N = local stack size, multiple of 16

; ... function body ...

add     rsp, N
pop     r15
pop     r14
pop     r13
pop     r12
pop     rsi
pop     rdi
pop     rbx
pop     rbp
ret
```

*If a function does not use any callee‑saved registers or locals, the prologue/epilogue can be omitted.*

---

## 2. Stack Layout (on entry to a callee)

```
+-------------------+  <-  rsp (after shadow allocation, before callee pushes)
|  Shadow space    |  32 bytes (rcx, rdx, r8, r9 spill area)
+-------------------+
|  Return address  |  pushed by CALL
+-------------------+
|  Home space for  |  arguments passed on stack (right‑to‑left)
|  stack args      |
+-------------------+
|  Caller locals   |
|  (if any)        |
+-------------------+
|  Callee‑saved regs|  pushed by callee (if needed)
|  (rbx, rbp, ...) |
+-------------------+
|  Local stack area|  sub rsp, N (N % 16 == 0)
+-------------------+  <- rsp at start of function body
```

---

## 3. Import Address Table (IAT) – `kernel32.dll`

Only the following **kernel32** symbols are required for the self‑hosted runtime (add more as needed):

| Symbol | Purpose |
|--------|---------|
| `GetStdHandle` | Retrieve STDIN/STDOUT/STDERR handles |
| `ReadFile` | Low‑level read from a handle |
| `WriteFile` | Low‑level write to a handle |
| `ExitProcess` | Terminate the process |
| `VirtualAlloc` | Allocate executable memory (codegen) |
| `VirtualFree` | Free executable memory |
| `CreateFileW` | Open files (optional) |
| `CloseHandle` | Close a handle |

### 3.1 IAT Generation (Assembler Syntax)

```asm
extern  GetStdHandle : qword
extern  WriteFile    : qword
extern  ExitProcess  : qword

section .idata
    ; Import descriptor for kernel32.dll
    .kernel32:
        dd 0,0,0,RVA .kernel32_name,RVA .kernel32_iat

    .kernel32_name:
        db "KERNEL32.DLL",0

    ; Import Lookup Table (empty, not used)
    .kernel32_iat:
        dq RVA .GetStdHandle_IAT
        dq RVA .WriteFile_IAT
        dq RVA .ExitProcess_IAT
        dq 0                         ; null terminator

    .GetStdHandle_IAT:
        dq RVA .GetStdHandle_Name
        dd 0

    .GetStdHandle_Name:
        db "GetStdHandle",0

    ; ... repeat for other imports ...
```

The linker (or a custom PE loader) will resolve these entries at load time, placing the actual function addresses into the IAT slots.

---

## 4. Linear‑Scan Register Allocation (LSRA)

The backend uses a **single‑pass linear‑scan** algorithm with the following constraints:

| Register Class | Callee‑saved | Volatile | Available for allocation |
|----------------|--------------|----------|--------------------------|
| **General‑purpose** | `rbx`, `rbp`, `rdi`, `rsi`, `r12`‑`r15` | `rax`, `rcx`, `rdx`, `r8`‑`r11` | All GPRs are candidates; LSRA prefers volatile registers first to avoid spills of callee‑saved regs. |
| **SIMD** | none | `xmm0`‑`xmm15` | Treated the same as GPRs; only `xmm0`‑`xmm5` are volatile per ABI. |

### 4.1 Live‑Interval Representation
* Each virtual register is represented by `[start, end)` instruction indices.
* Intervals are sorted by `start` before allocation.

### 4.2 Allocation Steps

1. **Initialize** the active set (empty) and the free‑list:
   * Free list contains **all volatile registers** (`rax`, `rcx`, `rdx`, `r8`‑`r11`, `xmm0`‑`xmm5`).
   * Callee‑saved registers are placed in a secondary pool; they are allocated only when the free list is exhausted.

2. **Process each interval** in start order:
   * **Expire old intervals**:  
     Remove any interval whose `end` ≤ current `start` from the active set, returning its physical register to the free list.
   * **Allocate register**:
     * If a free volatile register exists, assign it.
     * Else if a free callee‑saved register exists, assign it and mark it as **spilled‑if‑needed** (the prologue/epilogue will push/pop it).
     * Else **spill** the interval with the farthest `end` (heuristic). The spilled value is stored in a stack slot (`[rsp + offset]`). The spill slot is 8‑byte aligned.

3. **Spill handling**:
   * Insert `mov [rsp+off], reg` before the first use of a spilled interval.
   * Insert `mov reg, [rsp+off]` before each subsequent use.
   * The stack space for spills is allocated **once** in the function prologue (rounded up to 16 bytes).

### 4.3 Prologue / Epilogue Generation for LSRA

* For each **callee‑saved** register that the allocator assigned to a live virtual register, generate a push/pop pair (or a `sub rsp, 8` / `mov [rsp], reg` sequence) in the prologue/epilogue.
* The total size of the saved‑register area is added to the local stack size (`N` in §1.1) and must keep `rsp` 16‑byte aligned.

### 4.4 Example Allocation Flow

```text
Instr#: 1  2  3  4  5  6  7  8  9 10
v0:    [1----------10]   ; lives whole function
v1:    [2------5]        ; short-lived
v2:    [3------8]        ; medium

Free list initially: rax rcx rdx r8 r9 r10 r11
Active set after each step:
 1: allocate rax to v0   (active: v0)
 2: expire none; allocate rcx to v1 (active: v0,v1)
 3: allocate rdx to v2 (active: v0,v1,v2)
 5: v1 ends → free rcx (active: v0,v2)
 8: v2 ends → free rdx (active: v0)
```

No callee‑saved registers are needed in this example.

---

## 5. ABI‑Specific Code Generation Tips

| Situation | Recommended Code Pattern |
|-----------|---------------------------|
| **Tail call** | `jmp target` after adjusting `rsp` to match the callee’s expectation (shadow space already present). |
| **Variable‑argument functions** | Not supported; the runtime does not expose `printf`‑style APIs. |
| **Struct return** | Caller allocates a hidden pointer in `rcx` and passes it as the first argument. |
| **Large stack frames (> 4 KB)** | Use `VirtualAlloc` to reserve a guard page if needed; the ABI itself imposes no limit. |
| **Alignment of SIMD data** | Allocate on the stack with `sub rsp, 16` and store with `movdqa [rsp], xmmX`. |

---

## 6. Summary of Registers

| Register | Role | Saved by callee? |
|----------|------|------------------|
| `rax` | Return value / scratch | No |
| `rcx` | Arg0 / scratch | No |
| `rdx` | Arg1 / scratch | No |
| `r8`  | Arg2 / scratch | No |
| `r9`  | Arg3 / scratch | No |
| `r10` | Scratch | No |
| `r11` | Scratch | No |
| `rbx` | Callee‑saved | Yes |
| `rbp` | Frame pointer (optional) | Yes |
| `rdi` | Arg4 / callee‑saved | Yes |
| `rsi` | Arg5 / callee‑saved | Yes |
| `r12`‑`r15` | Callee