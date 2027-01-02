#include <stdint.h>

#include "board.h"

#define UART ((volatile uint32_t *)0x09000000)

void pn_kernel(void);

uint8_t stack[65536] __attribute__((aligned(16)));

void uart_put(int64_t c) { *UART = (uint32_t)(uint8_t)c; }

static void say(const char *s) {
  while (*s) uart_put(*s++);
}

static _Noreturn void power_off(void) {
  register uint64_t x0 __asm__("x0") = 0x84000008;
  __asm__ volatile("hvc #0" : : "r"(x0));
  for (;;) __asm__ volatile("wfe");
}

void pn_bare_panic(const char *why, int line) {
  (void)line;
  say("panic: ");
  say(why);
  say("\n");
  power_off();
}

void boot(void) {
  pn_kernel();
  power_off();
}

__asm__(".section .text.start, \"ax\"\n"
        ".global _start\n"
        "_start:\n"
        "  adrp x0, stack\n"
        "  add x0, x0, :lo12:stack\n"
        "  add x0, x0, #65536\n"
        "  mov sp, x0\n"
        "  mov x0, #(3 << 20)\n"
        "  msr cpacr_el1, x0\n"
        "  isb\n"
        "  bl boot\n");
