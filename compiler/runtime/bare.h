#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#define PN_FN static __attribute__((unused))
#define PN_RARE(x) __builtin_expect(!!(x), 0)
#define PN_OWN(f) __attribute__((cleanup(f)))
#define PN_TAKE(x) __extension__({ __typeof__(x) *pn_t = &(x); __typeof__(x) pn_v = *pn_t; *pn_t = (__typeof__(x)){0}; pn_v; })

typedef struct { const char *p; int64_t n; void *own; } pn_str;
#define PN_S(s) ((pn_str){s, (int64_t)sizeof(s) - 1, NULL})

void pn_bare_panic(const char *why, int line);
void pn_kernel(void);

PN_FN _Noreturn void pn_panic(int line, const char *why, ...) {
  pn_bare_panic(why, line & 0xFFFFF);
  for (;;) {}
}
PN_FN _Noreturn void pn_unreachable(void) { pn_panic(0, "reached code that cannot run"); }
PN_FN _Noreturn void pn_overflow_i(int line, const char *op, const char *ty, int64_t a, int64_t b) {
  (void)op, (void)ty, (void)a, (void)b;
  pn_panic(line, "a number does not fit its type");
}
PN_FN _Noreturn void pn_overflow_u(int line, const char *op, const char *ty, uint64_t a, uint64_t b) {
  (void)op, (void)ty, (void)a, (void)b;
  pn_panic(line, "a number does not fit its type");
}
PN_FN uint8_t pn_byte(int line, pn_str s, int64_t i) {
  if (PN_RARE((uint64_t)i >= (uint64_t)s.n)) pn_panic(line, "byte outside the text");
  return (uint8_t)s.p[i];
}
PN_FN pn_str clone_str(pn_str s) { return s; }
PN_FN void drop_str(pn_str *s) { (void)s; }
PN_FN bool eq_str(pn_str a, pn_str b) {
  if (a.n != b.n) return false;
  for (int64_t i = 0; i < a.n; i++)
    if (a.p[i] != b.p[i]) return false;
  return true;
}

void *memcpy(void *to, const void *from, size_t n) {
  unsigned char *t = to;
  const unsigned char *f = from;
  while (n--) *t++ = *f++;
  return to;
}
void *memset(void *to, int c, size_t n) {
  unsigned char *t = to;
  while (n--) *t++ = (unsigned char)c;
  return to;
}

#if defined(__x86_64__) || defined(__i386__)
#define PN_INTERRUPT __attribute__((interrupt)) __attribute__((target("general-regs-only")))
#define PN_ISR_VOID void *pn_iframe __attribute__((unused))
#elif defined(__riscv)
#define PN_INTERRUPT __attribute__((interrupt))
#define PN_ISR_VOID void
#else
#define PN_INTERRUPT
#define PN_ISR_VOID void
#endif
PN_FN uint8_t pn_volatile_read_u8(uint64_t addr) { return *(volatile uint8_t *)(uintptr_t)addr; }
PN_FN uint16_t pn_volatile_read_u16(uint64_t addr) { return *(volatile uint16_t *)(uintptr_t)addr; }
PN_FN uint32_t pn_volatile_read_u32(uint64_t addr) { return *(volatile uint32_t *)(uintptr_t)addr; }
PN_FN uint64_t pn_volatile_read_u64(uint64_t addr) { return *(volatile uint64_t *)(uintptr_t)addr; }
PN_FN void pn_volatile_write_u8(uint64_t addr, uint8_t val) { *(volatile uint8_t *)(uintptr_t)addr = val; }
PN_FN void pn_volatile_write_u16(uint64_t addr, uint16_t val) { *(volatile uint16_t *)(uintptr_t)addr = val; }
PN_FN void pn_volatile_write_u32(uint64_t addr, uint32_t val) { *(volatile uint32_t *)(uintptr_t)addr = val; }
PN_FN void pn_volatile_write_u64(uint64_t addr, uint64_t val) { *(volatile uint64_t *)(uintptr_t)addr = val; }
PN_FN uint8_t pn_ptr_read_u8(uint64_t addr) { return *(uint8_t *)(uintptr_t)addr; }
PN_FN uint64_t pn_ptr_read_u64(uint64_t addr) { return *(uint64_t *)(uintptr_t)addr; }
PN_FN void pn_ptr_write_u8(uint64_t addr, uint8_t val) { *(uint8_t *)(uintptr_t)addr = val; }
PN_FN void pn_ptr_write_u64(uint64_t addr, uint64_t val) { *(uint64_t *)(uintptr_t)addr = val; }

PN_FN uint32_t pn_atomic_load_u32(uint64_t addr, int order) {
  uint32_t *p = (uint32_t *)(uintptr_t)addr;
  if (order == 0) return __atomic_load_n(p, __ATOMIC_RELAXED);
  if (order == 1) return __atomic_load_n(p, __ATOMIC_ACQUIRE);
  return __atomic_load_n(p, __ATOMIC_SEQ_CST);
}
PN_FN uint64_t pn_atomic_load_u64(uint64_t addr, int order) {
  uint64_t *p = (uint64_t *)(uintptr_t)addr;
  if (order == 0) return __atomic_load_n(p, __ATOMIC_RELAXED);
  if (order == 1) return __atomic_load_n(p, __ATOMIC_ACQUIRE);
  return __atomic_load_n(p, __ATOMIC_SEQ_CST);
}
PN_FN void pn_atomic_store_u32(uint64_t addr, uint32_t val, int order) {
  uint32_t *p = (uint32_t *)(uintptr_t)addr;
  if (order == 0) __atomic_store_n(p, val, __ATOMIC_RELAXED);
  else if (order == 2) __atomic_store_n(p, val, __ATOMIC_RELEASE);
  else __atomic_store_n(p, val, __ATOMIC_SEQ_CST);
}
PN_FN void pn_atomic_store_u64(uint64_t addr, uint64_t val, int order) {
  uint64_t *p = (uint64_t *)(uintptr_t)addr;
  if (order == 0) __atomic_store_n(p, val, __ATOMIC_RELAXED);
  else if (order == 2) __atomic_store_n(p, val, __ATOMIC_RELEASE);
  else __atomic_store_n(p, val, __ATOMIC_SEQ_CST);
}
PN_FN bool pn_atomic_cas_u32(uint64_t addr, uint32_t expected, uint32_t desired, int order) {
  uint32_t *p = (uint32_t *)(uintptr_t)addr;
  uint32_t exp = expected;
  switch (order) {
    case 0: return __atomic_compare_exchange_n(p, &exp, desired, false, __ATOMIC_RELAXED, __ATOMIC_RELAXED);
    case 1: return __atomic_compare_exchange_n(p, &exp, desired, false, __ATOMIC_ACQUIRE, __ATOMIC_ACQUIRE);
    case 2: return __atomic_compare_exchange_n(p, &exp, desired, false, __ATOMIC_RELEASE, __ATOMIC_RELAXED);
    case 3: return __atomic_compare_exchange_n(p, &exp, desired, false, __ATOMIC_ACQ_REL, __ATOMIC_ACQUIRE);
    default: return __atomic_compare_exchange_n(p, &exp, desired, false, __ATOMIC_SEQ_CST, __ATOMIC_SEQ_CST);
  }
}
PN_FN bool pn_atomic_cas_u64(uint64_t addr, uint64_t expected, uint64_t desired, int order) {
  uint64_t *p = (uint64_t *)(uintptr_t)addr;
  uint64_t exp = expected;
  switch (order) {
    case 0: return __atomic_compare_exchange_n(p, &exp, desired, false, __ATOMIC_RELAXED, __ATOMIC_RELAXED);
    case 1: return __atomic_compare_exchange_n(p, &exp, desired, false, __ATOMIC_ACQUIRE, __ATOMIC_ACQUIRE);
    case 2: return __atomic_compare_exchange_n(p, &exp, desired, false, __ATOMIC_RELEASE, __ATOMIC_RELAXED);
    case 3: return __atomic_compare_exchange_n(p, &exp, desired, false, __ATOMIC_ACQ_REL, __ATOMIC_ACQUIRE);
    default: return __atomic_compare_exchange_n(p, &exp, desired, false, __ATOMIC_SEQ_CST, __ATOMIC_SEQ_CST);
  }
}
PN_FN uint32_t pn_atomic_fetch_add_u32(uint64_t addr, uint32_t delta, int order) {
  uint32_t *p = (uint32_t *)(uintptr_t)addr;
  switch (order) {
    case 0: return __atomic_fetch_add(p, delta, __ATOMIC_RELAXED);
    case 1: return __atomic_fetch_add(p, delta, __ATOMIC_ACQUIRE);
    case 2: return __atomic_fetch_add(p, delta, __ATOMIC_RELEASE);
    case 3: return __atomic_fetch_add(p, delta, __ATOMIC_ACQ_REL);
    default: return __atomic_fetch_add(p, delta, __ATOMIC_SEQ_CST);
  }
}
PN_FN uint64_t pn_atomic_fetch_add_u64(uint64_t addr, uint64_t delta, int order) {
  uint64_t *p = (uint64_t *)(uintptr_t)addr;
  switch (order) {
    case 0: return __atomic_fetch_add(p, delta, __ATOMIC_RELAXED);
    case 1: return __atomic_fetch_add(p, delta, __ATOMIC_ACQUIRE);
    case 2: return __atomic_fetch_add(p, delta, __ATOMIC_RELEASE);
    case 3: return __atomic_fetch_add(p, delta, __ATOMIC_ACQ_REL);
    default: return __atomic_fetch_add(p, delta, __ATOMIC_SEQ_CST);
  }
}
PN_FN void pn_atomic_fence(int order) {
  switch (order) {
    case 0: __atomic_thread_fence(__ATOMIC_RELAXED); break;
    case 1: __atomic_thread_fence(__ATOMIC_ACQUIRE); break;
    case 2: __atomic_thread_fence(__ATOMIC_RELEASE); break;
    case 3: __atomic_thread_fence(__ATOMIC_ACQ_REL); break;
    default: __atomic_thread_fence(__ATOMIC_SEQ_CST); break;
  }
}

static uint8_t pn_bare_heap[65536] __attribute__((aligned(16), unused));
static size_t pn_bare_heap_used __attribute__((unused)) = 0;
PN_FN void *pn_bare_bump_alloc(size_t n) {
  size_t req = n ? n : 1;
  size_t rem = sizeof(pn_bare_heap) - pn_bare_heap_used;
  if (req > rem) return NULL;
  size_t aligned = (req + 15) & ~(size_t)15;
  if (aligned > rem) aligned = rem;
  if (aligned < req) return NULL;
  void *p = pn_bare_heap + pn_bare_heap_used;
  pn_bare_heap_used += aligned;
  return p;
}
PN_FN void pn_bare_bump_free(void *p) { (void)p; }
static void *(*pn_alloc_hook)(size_t) __attribute__((unused)) = pn_bare_bump_alloc;
static void (*pn_free_hook)(void *) __attribute__((unused)) = pn_bare_bump_free;
PN_FN void pn_set_allocator(void *(*alloc_fn)(size_t), void (*free_fn)(void *)) {
  pn_alloc_hook = alloc_fn ? alloc_fn : pn_bare_bump_alloc;
  pn_free_hook = free_fn ? free_fn : pn_bare_bump_free;
}
PN_FN void *pn_alloc(size_t n) {
  void *p = pn_alloc_hook(n ? n : 1);
  if (PN_RARE(!p)) pn_panic(0, "the computer has no memory left");
  return p;
}
PN_FN void pn_free(void *p) {
  if (p) pn_free_hook(p);
}
PN_FN uint64_t pn_alloc_bytes(uint64_t n) {
  return (uint64_t)(uintptr_t)pn_alloc((size_t)n);
}
PN_FN void pn_free_bytes(uint64_t addr) {
  pn_free((void *)(uintptr_t)addr);
}

typedef struct pn_env { int64_t rc; void (*drop)(struct pn_env *); } pn_env;

void *memmove(void *to, const void *from, size_t n) {
  unsigned char *t = to;
  const unsigned char *f = from;
  if (t < f) { while (n--) *t++ = *f++; }
  else if (t > f) { t += n; f += n; while (n--) *--t = *--f; }
  return to;
}
PN_FN size_t pn_size(int64_t n, size_t each) {
  if (n <= 0) return each ? each : 1;
  return (size_t)n * each;
}
PN_FN void *pn_grow(void *p, int64_t *cap, size_t each) {
  int64_t old_cap = *cap;
  int64_t next = old_cap ? old_cap * 2 : 8;
  void *np = pn_alloc((size_t)next * each);
  if (p && old_cap > 0) {
    memcpy(np, p, (size_t)old_cap * each);
    pn_free(p);
  }
  *cap = next;
  return np;
}
PN_FN _Noreturn void pn_slice_bounds(int line, int64_t a, int64_t z, int64_t n) {
  (void)a; (void)z; (void)n;
  pn_panic(line, "slice outside the list");
}
PN_FN _Noreturn void pn_bounds(int line, int64_t i, int64_t n) {
  (void)i; (void)n;
  pn_panic(line, "index outside the list");
}
PN_FN int pn_cmp(pn_str a, pn_str b) {
  int64_t m = a.n < b.n ? a.n : b.n;
  for (int64_t i = 0; i < m; i++) {
    unsigned char x = (unsigned char)a.p[i], y = (unsigned char)b.p[i];
    if (x != y) return x < y ? -1 : 1;
  }
  return a.n < b.n ? -1 : (a.n > b.n ? 1 : 0);
}
typedef struct { char *p; int64_t n, cap; } pn_buf;
PN_FN void pn_add(pn_buf *b, const char *s, int64_t n) {
  if (n <= 0) return;
  while (b->n + n + 1 > b->cap) b->p = pn_grow(b->p, &b->cap, 1);
  memcpy(b->p + b->n, s, (size_t)n);
  b->n += n;
  b->p[b->n] = 0;
}
#define PN_ADDS(b, s) pn_add((b), (s), (int64_t)sizeof(s) - 1)
PN_FN pn_buf pn_from(pn_str s) { pn_buf b = {0}; pn_add(&b, s.p, s.n); return b; }
PN_FN pn_str pn_done(pn_buf *b) {
  if (!b->p) return PN_S("");
  return (pn_str){b->p, b->n, b->p};
}
PN_FN pn_str pn_cat(pn_str a, pn_str b) {
  pn_buf o = {0};
  pn_add(&o, a.p, a.n);
  pn_add(&o, b.p, b.n);
  return pn_done(&o);
}
PN_FN void pn_show_i(pn_buf *b, int64_t v) {
  char tmp[32]; int k = 0;
  uint64_t u = v < 0 ? (uint64_t)(-(v + 1)) + 1 : (uint64_t)v;
  if (u == 0) tmp[k++] = 48;
  while (u) { tmp[k++] = (char)(48 + (u % 10)); u /= 10; }
  if (v < 0) pn_add(b, "-", 1);
  while (k--) pn_add(b, &tmp[k], 1);
}
PN_FN void pn_show_u(pn_buf *b, uint64_t u) {
  char tmp[32]; int k = 0;
  if (u == 0) tmp[k++] = 48;
  while (u) { tmp[k++] = (char)(48 + (u % 10)); u /= 10; }
  while (k--) pn_add(b, &tmp[k], 1);
}
PN_FN void pn_show_f(pn_buf *b, double v) { (void)v; PN_ADDS(b, "0.0"); }
PN_FN void pn_show_b(pn_buf *b, bool v) { if (v) PN_ADDS(b, "true"); else PN_ADDS(b, "false"); }
PN_FN void pn_show_s(pn_buf *b, pn_str s, bool q) {
  if (q) { char qc = 34; pn_add(b, &qc, 1); }
  pn_add(b, s.p, s.n);
  if (q) { char qc = 34; pn_add(b, &qc, 1); }
}
#define PN_KEEP(x) ((void)(x))
#define PN_LIST(L, T, DROP) \
  PN_FN void L##_push(L *l, T v) { if (l->n == l->cap) l->p = pn_grow(l->p, &l->cap, sizeof(T)); l->p[l->n++] = v; } \
  PN_FN void L##_insert(int line, L *l, int64_t i, T v) { \
    if (i < 0 || i > l->n) pn_bounds(line, i, l->n); \
    L##_push(l, v); \
    memmove(l->p + i + 1, l->p + i, (size_t)(l->n - 1 - i) * sizeof(T)); \
    l->p[i] = v; } \
  PN_FN T L##_remove(int line, L *l, int64_t i) { \
    if (i < 0 || i >= l->n) pn_bounds(line, i, l->n); \
    T v = l->p[i]; \
    memmove(l->p + i, l->p + i + 1, (size_t)(--l->n - i) * sizeof(T)); \
    return v; } \
  PN_FN void L##_clear(L *l) { for (int64_t i = 0; i < l->n; i++) DROP(&l->p[i]); l->n = 0; } \
  PN_FN void L##_reverse(L *l) { for (int64_t i = 0, j = l->n - 1; i < j; i++, j--) { T t = l->p[i]; l->p[i] = l->p[j]; l->p[j] = t; } }
#define PN_SORT(L, T, LESS) \
  PN_FN void L##_sort(L *l) { \
    int64_t n = l->n; \
    if (n < 2) return; \
    T *a = l->p, *b = pn_alloc((size_t)n * sizeof(T)), *tmp = b; \
    for (int64_t w = 1; w < n; w *= 2) { \
      for (int64_t s = 0; s < n; s += 2 * w) { \
        int64_t m = s + w < n ? s + w : n, e = s + 2 * w < n ? s + 2 * w : n, i = s, j = m; \
        for (int64_t k = s; k < e; k++) b[k] = i < m && (j >= e || !LESS(a[j], a[i])) ? a[i++] : a[j++]; \
      } \
      T *t = a; a = b; b = t; \
    } \
    if (a != l->p) memcpy(l->p, a, (size_t)n * sizeof(T)); \
    pn_free(tmp); }
#define PN_LESS_N(a, b) ((a) < (b))
#define PN_LESS_F(a, b) ((a) < (b) || ((b) != (b) && (a) == (a)))
#define PN_LESS_S(a, b) (pn_cmp(a, b) < 0)

PN_FN void show_str(pn_buf *b, pn_str s, bool q) { pn_show_s(b, s, q); }
PN_FN void show_bool(pn_buf *b, bool v, bool q) { (void)q; pn_show_b(b, v); }
PN_FN void show_i8(pn_buf *b, int8_t v, bool q) { (void)q; pn_show_i(b, v); }
PN_FN void show_i16(pn_buf *b, int16_t v, bool q) { (void)q; pn_show_i(b, v); }
PN_FN void show_i32(pn_buf *b, int32_t v, bool q) { (void)q; pn_show_i(b, v); }
PN_FN void show_i64(pn_buf *b, int64_t v, bool q) { (void)q; pn_show_i(b, v); }
PN_FN void show_u8(pn_buf *b, uint8_t v, bool q) { (void)q; pn_show_u(b, v); }
PN_FN void show_u16(pn_buf *b, uint16_t v, bool q) { (void)q; pn_show_u(b, v); }
PN_FN void show_u32(pn_buf *b, uint32_t v, bool q) { (void)q; pn_show_u(b, v); }
PN_FN void show_u64(pn_buf *b, uint64_t v, bool q) { (void)q; pn_show_u(b, v); }
PN_FN void show_f32(pn_buf *b, float v, bool q) { (void)q; pn_show_f(b, v); }
PN_FN void show_f64(pn_buf *b, double v, bool q) { (void)q; pn_show_f(b, v); }
