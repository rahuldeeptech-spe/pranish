# Pranish Systems Programming Capabilities

Pranish supports low-level systems and freestanding development (OS-capable) without adding external library dependencies, while keeping safe memory ownership as the default for normal applications.

## Attributes

- `@packed` on `struct` — removes padding (`__attribute__((packed))`).
- `@align(N)` on `struct` or `fn` — explicit power-of-two alignment (`__attribute__((aligned(N)))`).
- `@section(".name")` on `fn` or `const` — places the symbol in a custom linker section.
- `@interrupt` on `fn` — marks an interrupt service routine on supported freestanding targets.
- `@no_mangle` on `fn` — exports the exact unprefixed symbol name for bootloaders and linker scripts.

## Unsafe Low-Level Intrinsics

Inside `unsafe { ... }` blocks only (enforced by the type checker):

- `asm("...")` — inline assembly instruction lowered to `__asm__ __volatile__`.
- `volatile_read_u8/u16/u32/u64(addr)` and `volatile_write_u8/u16/u32/u64(addr, val)` — volatile MMIO / hardware register access.
- `addr_of(x) -> u64` — raw address of a variable.
- `ptr_read_u8/u64(addr)` and `ptr_write_u8/u64(addr, val)` — raw pointer memory access.

## Freestanding & Cross-Target Builds

- `pranish build --freestanding FILE` (or `--bare`) builds without libc.
- `--entry NAME` sets a custom freestanding entry symbol.
- `--linker-script PATH` passes a custom linker script (`-T PATH`).
- `--target x86_64-none|aarch64-none|riscv64-none` targets freestanding bare-metal architectures and emits freestanding C (`--emit-c`) or object files (`-o out.o`).
