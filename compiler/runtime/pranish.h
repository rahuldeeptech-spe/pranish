#ifdef _WIN32
#define __USE_MINGW_ANSI_STDIO 1
#define WIN32_LEAN_AND_MEAN
#if !defined(_WIN32_WINNT) || _WIN32_WINNT < 0x0600
#undef _WIN32_WINNT
#define _WIN32_WINNT 0x0600
#endif
#include <winsock2.h>
#include <ws2tcpip.h>
#include <windows.h>
#include <bcrypt.h>
#include <fcntl.h>
#include <io.h>
#include <process.h>
#include <direct.h>
#else
#define _GNU_SOURCE
#include <arpa/inet.h>
#include <fcntl.h>
#include <netdb.h>
#include <netinet/in.h>
#include <poll.h>
#if defined(__APPLE__) || defined(__FreeBSD__)
#include <sys/event.h>
#elif defined(__linux__)
#include <sys/epoll.h>
#endif
#include <strings.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/time.h>
#include <sys/wait.h>
#include <unistd.h>
#endif
#include <errno.h>
#include <float.h>
#include <inttypes.h>
#include <math.h>
#include <setjmp.h>
#include <signal.h>
#include <stdarg.h>
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

#define PN_FN static __attribute__((unused))
#ifdef PN_THREADS
#ifndef _WIN32
#include <pthread.h>
typedef pthread_mutex_t pn_lock;
#define PN_LOCK_INIT PTHREAD_MUTEX_INITIALIZER
#define pn_lock_init(m) pthread_mutex_init(m, NULL)
#define pn_lock_take(m) pthread_mutex_lock(m)
#define pn_lock_give(m) pthread_mutex_unlock(m)
#define pn_lock_end(m) pthread_mutex_destroy(m)
#else
typedef SRWLOCK pn_lock;
#define PN_LOCK_INIT SRWLOCK_INIT
#define pn_lock_init(m) InitializeSRWLock(m)
#define pn_lock_take(m) AcquireSRWLockExclusive(m)
#define pn_lock_give(m) ReleaseSRWLockExclusive(m)
#define pn_lock_end(m) ((void)(m))
#endif
#define PN_LOCAL _Thread_local
#define PN_UP(n) ((void)__atomic_add_fetch(&(n), 1, __ATOMIC_RELAXED))
#define PN_DOWN(n) __atomic_sub_fetch(&(n), 1, __ATOMIC_ACQ_REL)
#define PN_NOW(n) __atomic_load_n(&(n), __ATOMIC_ACQUIRE)
static _Thread_local char pn_me;
static pn_lock pn_shared = PN_LOCK_INIT;
#define PN_GUARD() pn_lock_take(&pn_shared)
#define PN_UNGUARD() pn_lock_give(&pn_shared)
#else
#define PN_LOCAL
#define PN_UP(n) ((void)(n)++)
#define PN_DOWN(n) (--(n))
#define PN_NOW(n) (n)
#define PN_GUARD() ((void)0)
#define PN_UNGUARD() ((void)0)
#define pn_cancelled() false
#endif
#define PN_COLD static __attribute__((unused, cold, noinline))
#define PN_RARE(x) __builtin_expect(!!(x), 0)
#ifdef __MINGW_PRINTF_FORMAT
#define PN_PRINTF(a, b) __attribute__((format(__MINGW_PRINTF_FORMAT, a, b)))
#else
#define PN_PRINTF(a, b) __attribute__((format(printf, a, b)))
#endif

#ifdef PN_THREADS
typedef struct { int64_t rc, used, cap; char *by; char data[]; } pn_block;
#define PN_MINE(b) ((b)->by == &pn_me)
#else
typedef struct { int64_t rc, used, cap; char data[]; } pn_block;
#define PN_MINE(b) true
#endif
typedef struct { const char *p; int64_t n; pn_block *own; } pn_str;
typedef struct { int32_t type; void *p; } pn_err;
typedef struct { pn_block *h; int64_t at, n; bool shared; } pn_buf;
#define PN_S(s) ((pn_str){s, (int64_t)sizeof(s) - 1, NULL})
#define PN_TAKE(x) __extension__({ __typeof__(x) *pn_t = &(x); __typeof__(x) pn_v = *pn_t; memset(pn_t, 0, sizeof pn_v); pn_v; })

#define PN_OWN(f) __attribute__((cleanup(f)))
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
typedef struct { bool *lent; } pn_lend_guard;
PN_FN void pn_lend_end(pn_lend_guard *g) { if (g->lent) *g->lent = false; }

extern const char *const pn_files[];
#define PN_LINE(at) ((at) & 0xFFFFF)
#define PN_FILE(at) pn_files[(at) >> 20]
static int pn_argc;
static char **pn_argv;

static PN_LOCAL bool pn_testing;
static PN_LOCAL jmp_buf pn_test_jump;
static PN_LOCAL char pn_test_msg[4096];

_Noreturn PN_COLD PN_PRINTF(2, 3) void pn_panic(int line, const char *fmt, ...) {
  char m[3800];
  va_list a;
  va_start(a, fmt);
  vsnprintf(m, sizeof m, fmt, a);
  va_end(a);
  fflush(stdout);
  if (pn_testing) {
    snprintf(pn_test_msg, sizeof pn_test_msg, "%s\n      at %s:%d", m, PN_FILE(line), PN_LINE(line));
    longjmp(pn_test_jump, 1);
  }
  fprintf(stderr, "panic: %s\n", m);
  if (line) fprintf(stderr, "  --> %s:%d\n", PN_FILE(line), PN_LINE(line));
  exit(101);
}
_Noreturn PN_COLD void pn_unreachable(void) { pn_panic(0, "internal compiler error: reached code that cannot run"); }
_Noreturn PN_COLD void pn_overflow_i(int line, const char *op, const char *ty, int64_t a, int64_t b) {
  pn_panic(line, "`%" PRId64 " %s %" PRId64 "` does not fit in `%s`", a, op, b, ty);
}
_Noreturn PN_COLD void pn_overflow_u(int line, const char *op, const char *ty, uint64_t a, uint64_t b) {
  pn_panic(line, "`%" PRIu64 " %s %" PRIu64 "` does not fit in `%s`", a, op, b, ty);
}
_Noreturn PN_COLD void pn_slice_bounds(int line, int64_t a, int64_t z, int64_t n) {
  pn_panic(line, "slice %" PRId64 "..%" PRId64 " does not fit a list with %" PRId64 " item(s)", a, z, n);
}
_Noreturn PN_COLD void pn_bounds(int line, int64_t i, int64_t n) {
  pn_panic(line, "index %" PRId64 " is outside the list, which has %" PRId64 " item(s)", i, n);
}
PN_FN uint64_t pn_arena_id(void) {
  static uint64_t seq = 0;
#ifdef PN_THREADS
  return __atomic_add_fetch(&seq, 1, __ATOMIC_RELAXED);
#else
  return ++seq;
#endif
}
PN_FN int64_t pn_arena_at(int line, uint64_t id, int64_t n, uint64_t h_arena, int64_t h_i) {
  if (PN_RARE(h_arena != id)) pn_panic(line, "this handle does not belong to this arena (the arena may have ended)");
  if (PN_RARE((uint64_t)h_i >= (uint64_t)n)) pn_bounds(line, h_i, n);
  return h_i;
}

#ifdef _WIN32
static LONG WINAPI pn_on_exc(EXCEPTION_POINTERS *e) {
  DWORD code = e->ExceptionRecord->ExceptionCode;
  if (code != EXCEPTION_STACK_OVERFLOW && code != EXCEPTION_ACCESS_VIOLATION) return EXCEPTION_CONTINUE_SEARCH;
  const char *m = code == EXCEPTION_STACK_OVERFLOW
    ? "panic: the stack is full; a function probably calls itself without end\n"
    : "panic: invalid memory access (this is a compiler bug, please report it)\n";
  DWORD n;
  WriteFile(GetStdHandle(STD_ERROR_HANDLE), m, (DWORD)strlen(m), &n, NULL);
  ExitProcess(101);
  return EXCEPTION_EXECUTE_HANDLER;
}
PN_FN void pn_start(int argc, char **argv) {
  pn_argc = argc;
  pn_argv = argv;
  SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX);
  SetConsoleOutputCP(CP_UTF8);
  SetConsoleCP(CP_UTF8);
  _setmode(_fileno(stdin), _O_BINARY);
  _setmode(_fileno(stdout), _O_BINARY);
  _setmode(_fileno(stderr), _O_BINARY);
  ULONG guard = 65536;
  SetThreadStackGuarantee(&guard);
  AddVectoredExceptionHandler(1, pn_on_exc);
  WSADATA wsa;
  WSAStartup(MAKEWORD(2, 2), &wsa);
}
#else
static char pn_sigstack[65536];
static PN_LOCAL char *pn_stack_base;
static void pn_on_segv(int s, siginfo_t *i, void *c) {
  (void)s; (void)c;
  char *at = (char *)i->si_addr;
  const char *m = at < pn_stack_base && at > pn_stack_base - (1L << 30)
    ? "panic: the stack is full; a function probably calls itself without end\n"
    : "panic: invalid memory access (this is a compiler bug, please report it)\n";
  if (write(2, m, strlen(m)) < 0) {}
  _exit(101);
}
PN_FN void pn_start(int argc, char **argv) {
  char here;
  pn_argc = argc;
  pn_argv = argv;
  pn_stack_base = &here;
  stack_t st = {.ss_sp = pn_sigstack, .ss_size = sizeof pn_sigstack};
  sigaltstack(&st, NULL);
  struct sigaction sa;
  memset(&sa, 0, sizeof sa);
  sa.sa_sigaction = pn_on_segv;
  sa.sa_flags = SA_SIGINFO | SA_ONSTACK;
  sigaction(SIGSEGV, &sa, NULL);
  sigaction(SIGBUS, &sa, NULL);
  signal(SIGPIPE, SIG_IGN);
}
#endif

PN_FN size_t pn_size(int64_t n, size_t each) {
  size_t r;
  if (PN_RARE(n < 0 || __builtin_mul_overflow((size_t)n, each, &r) || r > PTRDIFF_MAX / 2)) pn_panic(0, "too much memory requested");
  return r;
}
static void *(*pn_alloc_hook)(size_t) = NULL;
static void (*pn_free_hook)(void *) = NULL;
PN_FN void pn_set_allocator(void *(*alloc_fn)(size_t), void (*free_fn)(void *)) {
  pn_alloc_hook = alloc_fn;
  pn_free_hook = free_fn;
}
PN_FN void *pn_alloc(size_t n) {
  size_t sz = n ? n : 1;
  void *p = pn_alloc_hook ? pn_alloc_hook(sz) : malloc(sz);
  if (PN_RARE(!p)) pn_panic(0, "the computer has no memory left (needed %zu bytes)", n);
  return p;
}
PN_FN void pn_free(void *p) {
  if (!p) return;
  if (pn_free_hook) pn_free_hook(p);
  else free(p);
}
PN_FN uint64_t pn_alloc_bytes(uint64_t n) {
  return (uint64_t)(uintptr_t)pn_alloc((size_t)n);
}
PN_FN void pn_free_bytes(uint64_t addr) {
  pn_free((void *)(uintptr_t)addr);
}
PN_FN void *pn_grow(void *p, int64_t *cap, size_t each) {
  int64_t c = *cap ? *cap * 2 : 4;
  size_t next_sz = pn_size(c, each);
  void *q;
  if (pn_alloc_hook) {
    q = pn_alloc(next_sz);
    if (p && *cap) memcpy(q, p, (size_t)(*cap) * each);
    pn_free(p);
  } else {
    q = realloc(p, next_sz);
    if (PN_RARE(!q)) pn_panic(0, "the computer has no memory left");
  }
  *cap = c;
  return q;
}
PN_FN void *pn_box(const void *v, size_t n) {
  char *p = pn_alloc(n + 16);
  *(int64_t *)(void *)p = 1;
  memcpy(p + 16, v, n);
  return p + 16;
}
#define PN_BOX_COUNT(p) (*(int64_t *)(void *)((char *)(p) - 16))
PN_FN pn_err clone_err(pn_err e) { if (e.p) PN_UP(PN_BOX_COUNT(e.p)); return e; }
PN_FN void pn_release(pn_block *b) { if (b && PN_DOWN(b->rc) == 0) pn_free(b); }
typedef struct pn_env { int64_t rc; void (*drop)(struct pn_env *); } pn_env;
PN_FN pn_str clone_str(pn_str s) { if (s.own) PN_UP(s.own->rc); return s; }
PN_FN void drop_str(pn_str *s) { pn_release(s->own); }

static PN_LOCAL pn_buf pn_out;
PN_FN pn_block *pn_new_block(int64_t cap) {
  pn_block *b = pn_alloc(pn_size(cap, 1) + sizeof(pn_block));
  *b = (pn_block){.rc = 1, .used = 0, .cap = cap};
#ifdef PN_THREADS
  b->by = &pn_me;
#endif
  return b;
}
PN_COLD void pn_more(pn_buf *b, int64_t more) {
  int64_t c;
  if (__builtin_add_overflow(b->n, more, &c) || c > PTRDIFF_MAX / 4) pn_panic(0, "the text would be too long");
  c = b->h ? c * 2 : c;
  if (c < 24) c = 24;
  if (b == &pn_out) {
    if (b->h && !b->shared) {
      pn_block *h = realloc(b->h, (size_t)c + sizeof(pn_block));
      if (!h) pn_panic(0, "the computer has no memory left");
      h->cap = c;
      b->h = h;
      return;
    }
    pn_block *h = malloc(pn_size(c, 1) + sizeof(pn_block));
    if (!h) pn_panic(0, "the computer has no memory left");
    *h = (pn_block){.rc = 1, .used = b->n, .cap = c};
#ifdef PN_THREADS
    h->by = &pn_me;
#endif
    if (b->n) memcpy(h->data, b->h->data + b->at, (size_t)b->n);
    if (b->h && PN_DOWN(b->h->rc) == 0) free(b->h);
    *b = (pn_buf){h, 0, b->n, false};
    return;
  }
  if (b->h && !b->shared) {
    pn_block *h;
    if (pn_alloc_hook) {
      h = pn_alloc((size_t)c + sizeof(pn_block));
      memcpy(h, b->h, (size_t)b->h->used + sizeof(pn_block));
      pn_free(b->h);
    } else {
      h = realloc(b->h, (size_t)c + sizeof(pn_block));
      if (!h) pn_panic(0, "the computer has no memory left");
    }
    h->cap = c;
    b->h = h;
    return;
  }
  pn_block *h = pn_new_block(c);
  if (b->n) memcpy(h->data, b->h->data + b->at, (size_t)b->n);
  h->used = b->n;
  pn_release(b->h);
  *b = (pn_buf){h, 0, b->n, false};
}
PN_FN void pn_add(pn_buf *b, const char *p, int64_t n) {
  if (n <= 0) return;
  if (!b->h || b->h->cap - b->h->used < n) pn_more(b, n);
  memcpy(b->h->data + b->h->used, p, (size_t)n);
  b->h->used += n;
  b->n += n;
}
#define PN_ADDS(b, s) pn_add(b, s, (int64_t)sizeof(s) - 1)
PN_FN pn_buf pn_from(pn_str s) {
  if (s.n && s.own && PN_MINE(s.own) && s.p + s.n == s.own->data + s.own->used && s.own->used < s.own->cap) {
    PN_UP(s.own->rc);
    return (pn_buf){s.own, s.p - s.own->data, s.n, true};
  }
  pn_buf b = {0};
  pn_add(&b, s.p, s.n);
  return b;
}
PN_FN pn_str pn_done(pn_buf *b) {
  if (!b->n) { pn_release(b->h); return PN_S(""); }
  return (pn_str){b->h->data + b->at, b->n, b->h};
}

PN_FN pn_str pn_platform(void) {
#ifdef _WIN32
  return PN_S("windows");
#elif defined(__APPLE__)
  return PN_S("macos");
#elif defined(__linux__)
  return PN_S("linux");
#else
  return PN_S("other");
#endif
}
PN_FN int pn_random(pn_str *out) {
  unsigned char bytes[32];
#ifdef _WIN32
  if (BCryptGenRandom(NULL, bytes, sizeof bytes, BCRYPT_USE_SYSTEM_PREFERRED_RNG) != 0) return EIO;
#else
  int f = open("/dev/urandom", O_RDONLY | O_CLOEXEC);
  if (f < 0) return errno ? errno : EIO;
  size_t at = 0;
  while (at < sizeof bytes) {
    ssize_t n = read(f, bytes + at, sizeof bytes - at);
    if (n < 0 && errno == EINTR) continue;
    if (n <= 0) {
      int why = n < 0 && errno ? errno : EIO;
      close(f);
      return why;
    }
    at += (size_t)n;
  }
  if (close(f) < 0) return errno ? errno : EIO;
#endif
  static const char digits[] = "0123456789abcdef";
  pn_buf b = {0};
  for (size_t i = 0; i < sizeof bytes; i++) {
    char pair[2] = {digits[bytes[i] >> 4], digits[bytes[i] & 15]};
    pn_add(&b, pair, sizeof pair);
  }
  *out = pn_done(&b);
  return 0;
}

PN_FN void show_i64(pn_buf *b, int64_t v, bool q) { (void)q; char t[24]; pn_add(b, t, snprintf(t, sizeof t, "%" PRId64, v)); }
PN_FN void show_u64(pn_buf *b, uint64_t v, bool q) { (void)q; char t[24]; pn_add(b, t, snprintf(t, sizeof t, "%" PRIu64, v)); }
#define show_i8 show_i64
#define show_i16 show_i64
#define show_i32 show_i64
#define show_u8 show_u64
#define show_u16 show_u64
#define show_u32 show_u64
#define show_usize show_u64
PN_FN void show_bool(pn_buf *b, bool v, bool q) { (void)q; if (v) PN_ADDS(b, "true"); else PN_ADDS(b, "false"); }
PN_FN void pn_show_float(pn_buf *b, double v, bool single) {
  char t[40];
  if (v != v) { PN_ADDS(b, "nan"); return; }
  if (isinf(v)) { if (v < 0) PN_ADDS(b, "-inf"); else PN_ADDS(b, "inf"); return; }
  int d = single ? 6 : 15;
  do snprintf(t, sizeof t, "%.*g", d, v);
  while ((single ? strtof(t, NULL) != (float)v : strtod(t, NULL) != v) && ++d < 18);
  if (!strpbrk(t, ".e")) strcat(t, ".0");
  pn_add(b, t, (int64_t)strlen(t));
}
PN_FN void show_f64(pn_buf *b, double v, bool q) { (void)q; pn_show_float(b, v, false); }
PN_FN void show_f32(pn_buf *b, float v, bool q) { (void)q; pn_show_float(b, v, true); }
PN_FN void show_str(pn_buf *b, pn_str s, bool q) {
  if (!q) { pn_add(b, s.p, s.n); return; }
  PN_ADDS(b, "\"");
  for (int64_t i = 0; i < s.n; i++) {
    char c = s.p[i];
    if (c == '"') PN_ADDS(b, "\\\"");
    else if (c == '\\') PN_ADDS(b, "\\\\");
    else if (c == '\n') PN_ADDS(b, "\\n");
    else if (c == '\t') PN_ADDS(b, "\\t");
    else if (c == '\r') PN_ADDS(b, "\\r");
    else pn_add(b, &c, 1);
  }
  PN_ADDS(b, "\"");
}
PN_FN pn_str pn_html_escape(pn_str s) {
  pn_buf b = {0};
  for (int64_t i = 0; i < s.n; i++) {
    char c = s.p[i];
    if (c == '&') PN_ADDS(&b, "&amp;");
    else if (c == '<') PN_ADDS(&b, "&lt;");
    else if (c == '>') PN_ADDS(&b, "&gt;");
    else if (c == '"') PN_ADDS(&b, "&quot;");
    else if (c == '\'') PN_ADDS(&b, "&#39;");
    else pn_add(&b, &c, 1);
  }
  return pn_done(&b);
}
typedef struct { uintptr_t *p; int64_t n, cap; uintptr_t inline_buf[32]; } pn_show_stack;
static PN_LOCAL pn_show_stack pn_showing;
PN_FN bool pn_show_seen(const void *h) {
  uintptr_t key = (uintptr_t)h;
  uintptr_t *p = pn_showing.p ? pn_showing.p : pn_showing.inline_buf;
  for (int64_t i = 0; i < pn_showing.n; i++) if (p[i] == key) return true;
  return false;
}
PN_FN void pn_show_push(const void *h) {
  if (!pn_showing.p) { pn_showing.p = pn_showing.inline_buf; pn_showing.cap = 32; }
  if (pn_showing.n == pn_showing.cap) {
    int64_t next = pn_showing.cap * 2;
    uintptr_t *q = pn_alloc(pn_size(next, sizeof *q));
    memcpy(q, pn_showing.p, (size_t)pn_showing.n * sizeof *q);
    if (pn_showing.p != pn_showing.inline_buf) free(pn_showing.p);
    pn_showing.p = q;
    pn_showing.cap = next;
  }
  pn_showing.p[pn_showing.n++] = (uintptr_t)h;
}
PN_FN void pn_show_pop(void) {
  if (pn_showing.n > 0) pn_showing.n--;
  if (pn_showing.n == 0 && pn_showing.p && pn_showing.p != pn_showing.inline_buf) {
    free(pn_showing.p);
    pn_showing.p = pn_showing.inline_buf;
    pn_showing.cap = 32;
  }
}
PN_FN pn_buf *pn_print_start(void) { if (pn_out.h) pn_out.h->used = 0; pn_out.n = 0; return &pn_out; }
PN_FN void pn_print(pn_buf *b) { if (b->n) fwrite(b->h->data, 1, (size_t)b->n, stdout); }

PN_FN bool eq_str(pn_str a, pn_str b) { return a.n == b.n && (a.n == 0 || memcmp(a.p, b.p, (size_t)a.n) == 0); }
PN_FN int pn_cmp(pn_str a, pn_str b) {
  int64_t n = a.n < b.n ? a.n : b.n;
  int c = n ? memcmp(a.p, b.p, (size_t)n) : 0;
  return c ? c : (a.n > b.n) - (a.n < b.n);
}
PN_FN int64_t pn_len(pn_str s) {
  int64_t n = 0;
  for (int64_t i = 0; i < s.n; i++) n += (s.p[i] & 0xC0) != 0x80;
  return n;
}
PN_FN int64_t pn_char(pn_str s, int64_t i) {
  i++;
  while (i < s.n && (s.p[i] & 0xC0) == 0x80) i++;
  return i;
}
#ifdef _WIN32
PN_FN const void *pn_memmem(const void *hay, size_t hn, const void *ndl, size_t nn) {
  if (!nn) return hay;
  if (hn < nn) return NULL;
  const char *h = hay, *n = ndl, *end = h + hn - nn + 1;
  while ((h = memchr(h, (unsigned char)n[0], (size_t)(end - h))) != NULL) {
    if (memcmp(h, n, nn) == 0) return h;
    h++;
  }
  return NULL;
}
#endif
PN_FN int64_t pn_find(pn_str s, pn_str t, int64_t from) {
  if (!t.n) return from;
  if (s.n - from < t.n) return -1;
#ifdef _WIN32
  const char *p = pn_memmem(s.p + from, (size_t)(s.n - from), t.p, (size_t)t.n);
#else
  const char *p = memmem(s.p + from, (size_t)(s.n - from), t.p, (size_t)t.n);
#endif
  return p ? p - s.p : -1;
}
PN_FN pn_str pn_part(pn_str s, int64_t a, int64_t b) { return (pn_str){s.p + a, b - a, NULL}; }
PN_FN pn_str pn_sub(pn_str s, int64_t a, int64_t b) { return a == b ? PN_S("") : clone_str((pn_str){s.p + a, b - a, s.own}); }
PN_FN pn_str pn_room(int64_t n, char **p) {
  if (!n) { static char none; *p = &none; return PN_S(""); }
  pn_block *b = pn_new_block(n);
  b->used = n;
  *p = b->data;
  return (pn_str){b->data, n, b};
}
PN_FN bool pn_space(char c) { return c == ' ' || (c >= 9 && c <= 13); }
PN_FN pn_str pn_trim(pn_str s) {
  int64_t a = 0, b = s.n;
  while (a < b && pn_space(s.p[a])) a++;
  while (b > a && pn_space(s.p[b - 1])) b--;
  return pn_sub(s, a, b);
}
PN_FN pn_str pn_case(pn_str s, char lo, char hi) {
  char *p;
  pn_str r = pn_room(s.n, &p);
  for (int64_t i = 0; i < s.n; i++) p[i] = s.p[i] >= lo && s.p[i] <= hi ? s.p[i] ^ 32 : s.p[i];
  return r;
}
PN_FN bool pn_starts(pn_str s, pn_str t) { return s.n >= t.n && eq_str(pn_part(s, 0, t.n), t); }
PN_FN bool pn_ends(pn_str s, pn_str t) { return s.n >= t.n && eq_str(pn_part(s, s.n - t.n, s.n), t); }
PN_FN pn_str pn_replace(pn_str s, pn_str a, pn_str b) {
  if (!a.n) return clone_str(s);
  pn_buf o = {0};
  int64_t i = 0, j;
  while ((j = pn_find(s, a, i)) >= 0) { pn_add(&o, s.p + i, j - i); pn_add(&o, b.p, b.n); i = j + a.n; }
  pn_add(&o, s.p + i, s.n - i);
  return pn_done(&o);
}
PN_FN pn_str pn_repeat(int line, pn_str s, int64_t k) {
  int64_t n;
  if (k < 0) pn_panic(line, "cannot repeat text %" PRId64 " times", k);
  if (__builtin_mul_overflow(s.n, k, &n) || n > PTRDIFF_MAX / 4) pn_panic(line, "the repeated text would be too long");
  char *p;
  pn_str r = pn_room(n, &p);
  for (int64_t i = 0; i < k && s.n; i++) memcpy(p + i * s.n, s.p, (size_t)s.n);
  return r;
}
PN_FN bool pn_utf8(const unsigned char *p, int64_t n, int64_t *len) {
  unsigned c = p[0];
  int64_t k = c < 0x80 ? 1 : c >= 0xC2 && c < 0xE0 ? 2 : c >= 0xE0 && c < 0xF0 ? 3 : c >= 0xF0 && c < 0xF5 ? 4 : 0;
  if (!k || k > n) return false;
  for (int64_t i = 1; i < k; i++) if ((p[i] & 0xC0) != 0x80) return false;
  if ((c == 0xE0 && p[1] < 0xA0) || (c == 0xED && p[1] > 0x9F) || (c == 0xF0 && p[1] < 0x90) || (c == 0xF4 && p[1] > 0x8F)) return false;
  *len = k;
  return true;
}
PN_FN bool pn_valid(pn_str s) {
  for (int64_t i = 0, k = 0; i < s.n; i += k) if (!pn_utf8((const unsigned char *)s.p + i, s.n - i, &k)) return false;
  return true;
}
PN_FN pn_str pn_outside(const char *p, int64_t n) {
  char *q;
  pn_str r = pn_room(n, &q);
  if (n) memcpy(q, p, (size_t)n);
  for (int64_t i = 0, k = 0; i < n; i += k) if (!pn_utf8((unsigned char *)q + i, n - i, &k)) { q[i] = '?'; k = 1; }
  return r;
}

PN_FN pn_str pn_fixed(double v, int64_t places) {
  char t[512];
  int p = places < 0 ? 0 : places > 100 ? 100 : (int)places;
  return pn_outside(t, snprintf(t, sizeof t, "%.*f", p, v));
}

PN_FN bool pn_parse_int(pn_str s, __int128 lo, __int128 hi, __int128 *out) {
  int64_t i = 0;
  bool neg = false;
  if (s.n && (s.p[0] == '-' || s.p[0] == '+')) neg = s.p[i++] == '-';
  if (i == s.n) return false;
  __int128 v = 0;
  for (; i < s.n; i++) {
    if (s.p[i] < '0' || s.p[i] > '9') return false;
    v = v * 10 + (s.p[i] - '0');
    if (v > ((__int128)1 << 65)) return false;
  }
  *out = neg ? -v : v;
  return *out >= lo && *out <= hi;
}
PN_FN bool pn_parse_float(pn_str s, double *out) {
  if (!s.n || s.n > 400) return false;
  char t[401];
  for (int64_t i = 0; i < s.n; i++) {
    if (!strchr("0123456789+-.eE", s.p[i]) || !s.p[i]) return false;
    t[i] = s.p[i];
  }
  t[s.n] = 0;
  char *e;
  *out = strtod(t, &e);
  return *e == 0 && isfinite(*out);
}

PN_FN pn_str pn_slice(int line, pn_str s, int64_t a, int64_t b) {
  if (a < 0 || b < a || b > s.n) pn_panic(line, "bytes %" PRId64 " to %" PRId64 " are outside the text, which has %" PRId64, a, b, s.n);
  if ((a < s.n && (s.p[a] & 0xC0) == 0x80) || (b < s.n && (s.p[b] & 0xC0) == 0x80)) pn_panic(line, "`.slice` would cut a character in half");
  return pn_sub(s, a, b);
}
PN_FN uint8_t pn_byte(int line, pn_str s, int64_t i) {
  if (PN_RARE((uint64_t)i >= (uint64_t)s.n)) pn_panic(line, "byte %" PRId64 " is outside the text, which has %" PRId64, i, s.n);
  return (uint8_t)s.p[i];
}

#define PN_KEEP(p) ((void)(p))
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
    T *a = l->p, *b = malloc((size_t)n * sizeof(T)), *tmp = b; \
    if (!b) pn_panic(0, "the computer has no memory left"); \
    for (int64_t w = 1; w < n; w *= 2) { \
      for (int64_t s = 0; s < n; s += 2 * w) { \
        int64_t m = s + w < n ? s + w : n, e = s + 2 * w < n ? s + 2 * w : n, i = s, j = m; \
        for (int64_t k = s; k < e; k++) b[k] = i < m && (j >= e || !LESS(a[j], a[i])) ? a[i++] : a[j++]; \
      } \
      T *t = a; a = b; b = t; \
    } \
    if (a != l->p) memcpy(l->p, a, (size_t)n * sizeof(T)); \
    free(tmp); }
#define PN_LESS_N(a, b) ((a) < (b))
#define PN_LESS_F(a, b) ((a) < (b) || ((b) != (b) && (a) == (a)))
#define PN_LESS_S(a, b) (pn_cmp(a, b) < 0)

PN_FN char *pn_cstr(pn_str s) { char *p = pn_alloc((size_t)s.n + 1); if (s.n) memcpy(p, s.p, (size_t)s.n); p[s.n] = 0; return p; }
#ifdef _WIN32
PN_FN wchar_t *pn_wstr(const char *s, int64_t n) {
  if (n < 0 || n > INT32_MAX) { errno = EINVAL; return NULL; }
  if (n == 0) { wchar_t *w = pn_alloc(sizeof(wchar_t)); w[0] = 0; return w; }
  int k = MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, s, (int)n, NULL, 0);
  if (k <= 0) { errno = EINVAL; return NULL; }
  wchar_t *w = pn_alloc(pn_size((int64_t)k + 1, sizeof(wchar_t)));
  MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, s, (int)n, w, k);
  w[k] = 0;
  return w;
}
PN_FN pn_str pn_from_wstr(const wchar_t *w) {
  if (!w || !*w) return PN_S("");
  size_t wl = wcslen(w);
  int n = WideCharToMultiByte(CP_UTF8, 0, w, (int)wl, NULL, 0, NULL, NULL);
  if (n <= 0) return PN_S("");
  char *p;
  pn_str r = pn_room(n, &p);
  WideCharToMultiByte(CP_UTF8, 0, w, (int)wl, p, n, NULL, NULL);
  return r;
}
PN_FN FILE *pn_open(pn_str path, const char *how) {
  wchar_t *wp = pn_wstr(path.p, path.n);
  if (!wp) return NULL;
  wchar_t wh[8] = {0};
  for (int i = 0; how[i] && i < 7; i++) wh[i] = (wchar_t)(unsigned char)how[i];
  FILE *f = _wfopen(wp, wh);
  int e = errno;
  free(wp);
  errno = e;
  return f;
}
#else
PN_FN FILE *pn_open(pn_str path, const char *how) { char *p = pn_cstr(path); FILE *f = fopen(p, how); int e = errno; free(p); errno = e; return f; }
#endif
PN_FN int pn_read_file(pn_str path, pn_str *out) {
  if (memchr(path.p, 0, (size_t)path.n)) return EINVAL;
  FILE *f = pn_open(path, "rb");
  if (!f) return errno;
  pn_buf b = {0};
  char t[65536];
  size_t k;
  while ((k = fread(t, 1, sizeof t, f)) > 0) pn_add(&b, t, (int64_t)k);
  int e = ferror(f) ? (errno ? errno : EIO) : 0;
  fclose(f);
  *out = pn_done(&b);
  if (!e && !pn_valid(*out)) e = EILSEQ;
  if (e) { drop_str(out); *out = (pn_str){0}; }
  return e;
}
PN_FN int pn_write_file(pn_str path, pn_str text) {
  if (memchr(path.p, 0, (size_t)path.n)) return EINVAL;
  FILE *f = pn_open(path, "wb");
  if (!f) return errno;
  errno = 0;
  bool bad = fwrite(text.p, 1, (size_t)text.n, f) != (size_t)text.n;
  bad |= fclose(f) != 0;
  return bad ? (errno ? errno : EIO) : 0;
}
#ifdef _WIN32
PN_FN int pn_move_file(pn_str from, pn_str to) {
  if (memchr(from.p, 0, (size_t)from.n) || memchr(to.p, 0, (size_t)to.n)) return EINVAL;
  wchar_t *a = pn_wstr(from.p, from.n), *b = pn_wstr(to.p, to.n);
  int e = !a || !b ? EINVAL : MoveFileExW(a, b, MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH) ? 0 : EIO;
  free(a);
  free(b);
  return e;
}
PN_FN void pn_make_folders(char *path) {
  for (char *c = path + 1; *c; c++) {
    if (*c != '/' && *c != '\\') continue;
    char kept = *c;
    *c = 0;
    wchar_t *w = pn_wstr(path, (int64_t)strlen(path));
    if (w) _wmkdir(w);
    free(w);
    *c = kept;
  }
}
#else
PN_FN int pn_move_file(pn_str from, pn_str to) {
  if (memchr(from.p, 0, (size_t)from.n) || memchr(to.p, 0, (size_t)to.n)) return EINVAL;
  char *a = pn_cstr(from), *b = pn_cstr(to);
  int e = rename(a, b) ? errno : 0;
  free(a);
  free(b);
  return e;
}
PN_FN void pn_make_folders(char *path) {
  for (char *c = path + 1; *c; c++) {
    if (*c != '/') continue;
    *c = 0;
    mkdir(path, 0700);
    *c = '/';
  }
}
#endif
PN_FN int pn_save_file(pn_str path, pn_str text) {
  if (memchr(path.p, 0, (size_t)path.n)) return EINVAL;
  char *folders = pn_cstr(path);
  pn_make_folders(folders);
  free(folders);
  pn_buf b = {0};
  pn_add(&b, path.p, path.n);
  pn_add(&b, ".part", 5);
  pn_str part = pn_done(&b);
  int e = 0;
#ifdef _WIN32
  FILE *f = pn_open(part, "wb");
#else
  char *p = pn_cstr(part);
  int fd = open(p, O_WRONLY | O_CREAT | O_TRUNC, 0600);
  FILE *f = fd < 0 ? NULL : fdopen(fd, "wb");
  free(p);
#endif
  if (!f) e = errno ? errno : EIO;
  if (f) {
    bool bad = fwrite(text.p, 1, (size_t)text.n, f) != (size_t)text.n;
    bad |= fflush(f) != 0;
#ifndef _WIN32
    bad |= fsync(fileno(f)) != 0;
#endif
    bad |= fclose(f) != 0;
    if (bad) e = errno ? errno : EIO;
  }
  if (!e) e = pn_move_file(part, path);
  drop_str(&part);
  return e;
}
PN_FN bool pn_exists(pn_str path) {
  if (memchr(path.p, 0, (size_t)path.n)) return false;
#ifdef _WIN32
  wchar_t *p = pn_wstr(path.p, path.n);
  if (!p) return false;
  bool y = _waccess(p, 0) == 0;
  free(p);
  return y;
#else
  char *p = pn_cstr(path);
  bool y = access(p, F_OK) == 0;
  free(p);
  return y;
#endif
}
PN_FN bool pn_getenv(pn_str name, pn_str *out) {
#ifdef _WIN32
  if (memchr(name.p, 0, (size_t)name.n)) return false;
  wchar_t *n = pn_wstr(name.p, name.n);
  if (!n) return false;
  wchar_t *v = _wgetenv(n);
  free(n);
  if (v) *out = pn_from_wstr(v);
  return v != NULL;
#else
  char *n = pn_cstr(name), *v = getenv(n);
  free(n);
  if (v) *out = pn_outside(v, (int64_t)strlen(v));
  return v != NULL;
#endif
}
#ifdef _WIN32
PN_FN int64_t pn_now_ms(void) {
  FILETIME ft;
  GetSystemTimeAsFileTime(&ft);
  uint64_t t = ((uint64_t)ft.dwHighDateTime << 32) | ft.dwLowDateTime;
  return (int64_t)((t - 116444736000000000ULL) / 10000ULL);
}
PN_FN void pn_sleep_ms(int64_t n) {
  fflush(stdout);
  while (n > 0) {
    DWORD d = n > 0x7fffffff ? 0x7fffffff : (DWORD)n;
    Sleep(d);
    n -= d;
  }
}
PN_FN int64_t pn_mono_ns(void) {
  LARGE_INTEGER q, f;
  if (!QueryPerformanceCounter(&q) || !QueryPerformanceFrequency(&f) || f.QuadPart <= 0) return 0;
  return (int64_t)(((__int128)q.QuadPart * 1000000000) / f.QuadPart);
}
PN_FN bool pn_read_line(pn_str *out) {
  fflush(stdout);
  pn_buf b = {0};
  int c = fgetc(stdin);
  if (c == EOF) return false;
  while (c != EOF && c != '\n') {
    char ch = (char)c;
    pn_add(&b, &ch, 1);
    c = fgetc(stdin);
  }
  if (b.n && b.h->data[b.n - 1] == '\r') b.n--;
  pn_str s = pn_done(&b);
  *out = pn_outside(s.p, s.n);
  drop_str(&s);
  return true;
}
#else
PN_FN int64_t pn_now_ms(void) { struct timespec t; clock_gettime(CLOCK_REALTIME, &t); return (int64_t)t.tv_sec * 1000 + t.tv_nsec / 1000000; }
PN_FN void pn_sleep_ms(int64_t n) { fflush(stdout); if (n > 0) { struct timespec t = {n / 1000, (n % 1000) * 1000000}; while (nanosleep(&t, &t) && errno == EINTR) {} } }
PN_FN int64_t pn_mono_ns(void) {
  struct timespec t;
  if (clock_gettime(CLOCK_MONOTONIC, &t) != 0) return 0;
  return (int64_t)((uint64_t)t.tv_sec * 1000000000ULL + (uint64_t)t.tv_nsec);
}
PN_FN bool pn_read_line(pn_str *out) {
  char *l = NULL;
  size_t c = 0;
  fflush(stdout);
  ssize_t n = getline(&l, &c, stdin);
  if (n < 0) { free(l); return false; }
  if (n && l[n - 1] == '\n') n--;
  if (n && l[n - 1] == '\r') n--;
  *out = pn_outside(l, n);
  free(l);
  return true;
}
#endif
PN_FN int64_t pn_civil_days(int64_t y, int64_t m, int64_t d) {
  y -= m <= 2;
  int64_t era = (y >= 0 ? y : y - 399) / 400;
  int64_t yoe = y - era * 400;
  int64_t doy = (153 * (m + (m > 2 ? -3 : 9)) + 2) / 5 + d - 1;
  int64_t doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
  return era * 146097 + doe - 719468;
}
PN_FN int64_t pn_tm_seconds(const struct tm *tm) {
  int64_t days = pn_civil_days((int64_t)tm->tm_year + 1900, (int64_t)tm->tm_mon + 1, (int64_t)tm->tm_mday);
  return days * 86400 + (int64_t)tm->tm_hour * 3600 + (int64_t)tm->tm_min * 60 + (int64_t)tm->tm_sec;
}
PN_FN int64_t pn_local_offset_s(int64_t unix_s) {
  time_t t = (time_t)unix_s;
  if ((int64_t)t != unix_s) return 0;
  struct tm loc, utc;
#ifdef _WIN32
  if (localtime_s(&loc, &t) != 0 || gmtime_s(&utc, &t) != 0) return 0;
#else
  if (!localtime_r(&t, &loc) || !gmtime_r(&t, &utc)) return 0;
#endif
  return pn_tm_seconds(&loc) - pn_tm_seconds(&utc);
}
PN_FN pn_str pn_unwrap_host(pn_str host) {
  if (host.n > 2 && host.p[0] == '[' && host.p[host.n - 1] == ']' && memchr(host.p + 1, ':', (size_t)(host.n - 2))) {
    return (pn_str){host.p + 1, host.n - 2, NULL};
  }
  return host;
}
PN_FN bool pn_parse_listen_addr(pn_str host, int64_t port, struct sockaddr_storage *ss, socklen_t *slen, int *family) {
  if (port < 0 || port > 65535 || (host.n > 0 && memchr(host.p, 0, (size_t)host.n))) return false;
  memset(ss, 0, sizeof *ss);
  pn_str uh = pn_unwrap_host(host);
  bool bracketed = uh.n != host.n;
  char *h = pn_cstr(uh);
  struct sockaddr_in *a4 = (struct sockaddr_in *)ss;
  struct sockaddr_in6 *a6 = (struct sockaddr_in6 *)ss;
  bool ok = false;
  if (!bracketed && inet_pton(AF_INET, h, &a4->sin_addr) == 1) {
    a4->sin_family = AF_INET;
    a4->sin_port = htons((uint16_t)port);
    *slen = (socklen_t)sizeof(*a4);
    *family = AF_INET;
    ok = true;
  } else if (inet_pton(AF_INET6, h, &a6->sin6_addr) == 1) {
    a6->sin6_family = AF_INET6;
    a6->sin6_port = htons((uint16_t)port);
    *slen = (socklen_t)sizeof(*a6);
    *family = AF_INET6;
    ok = true;
  }
  free(h);
  return ok;
}
PN_FN int64_t pn_addr_port(const struct sockaddr_storage *ss) {
  if (ss->ss_family == AF_INET) return ntohs(((const struct sockaddr_in *)ss)->sin_port);
  if (ss->ss_family == AF_INET6) return ntohs(((const struct sockaddr_in6 *)ss)->sin6_port);
  return 0;
}
PN_FN void pn_log(const char *level, pn_str s) { fflush(stdout); fprintf(stderr, "[%s] %.*s\n", level, (int)(s.n > INT32_MAX ? INT32_MAX : s.n), s.p); }
_Noreturn PN_FN void pn_exit(int32_t c) { fflush(stdout); exit(c); }

static uint64_t pn_key[2];
#ifdef _WIN32
PN_COLD void pn_seed(void) {
  if (BCryptGenRandom(NULL, (PUCHAR)pn_key, sizeof pn_key, BCRYPT_USE_SYSTEM_PREFERRED_RNG) != 0) {
    LARGE_INTEGER q;
    QueryPerformanceCounter(&q);
    pn_key[0] = (uint64_t)pn_now_ms() ^ (uint64_t)q.QuadPart;
    pn_key[1] = (uint64_t)GetCurrentProcessId();
  }
  pn_key[0] |= 1;
}
#else
PN_COLD void pn_seed(void) {
  int f = open("/dev/urandom", O_RDONLY | O_CLOEXEC);
  if (f < 0 || read(f, pn_key, sizeof pn_key) != (ssize_t)sizeof pn_key) { pn_key[0] = (uint64_t)pn_now_ms(); pn_key[1] = (uint64_t)getpid(); }
  if (f >= 0) close(f);
  pn_key[0] |= 1;
}
#endif
#define PN_ROTL(x, b) (((x) << (b)) | ((x) >> (64 - (b))))
#define PN_SIP { a += b; b = PN_ROTL(b, 13); b ^= a; a = PN_ROTL(a, 32); c += d; d = PN_ROTL(d, 16); d ^= c; \
  a += d; d = PN_ROTL(d, 21); d ^= a; c += b; b = PN_ROTL(b, 17); b ^= c; c = PN_ROTL(c, 32); }
PN_FN uint32_t pn_hash(const void *p, int64_t n) {
  if (PN_RARE(!pn_key[0])) pn_seed();
  const unsigned char *s = p;
  uint64_t a = pn_key[0] ^ 0x736f6d6570736575u, b = pn_key[1] ^ 0x646f72616e646f6du, c = pn_key[0] ^ 0x6c7967656e657261u, d = pn_key[1] ^ 0x7465646279746573u, m;
  int64_t i = 0;
  for (; i + 8 <= n; i += 8) { memcpy(&m, s + i, 8); d ^= m; PN_SIP a ^= m; }
  m = (uint64_t)n << 56;
  for (int64_t k = 0; i + k < n; k++) m |= (uint64_t)s[i + k] << (8 * k);
  d ^= m; PN_SIP a ^= m;
  c ^= 0xff; PN_SIP PN_SIP PN_SIP
  m = a ^ b ^ c ^ d;
  return (uint32_t)(m ^ (m >> 32));
}
PN_FN uint32_t hash_str(pn_str s) { return pn_hash(s.p, s.n); }
PN_FN uint32_t hash_num(uint64_t v) { return pn_hash(&v, 8); }

#define PN_MAP(M, K, V, LK, LV, DROPK, DROPV, CLONEK, CLONEV, SHOWK) \
  PN_FN uint32_t M##_hash(K x) { uint32_t h = M##_HASH(x); return h ? h : 1; } \
  PN_FN int64_t M##_look(M m, K key, uint32_t h) { \
    if (!m.n) return -1; \
    for (uint64_t i = h & m.mask;; i = (i + 1) & m.mask) { \
      uint32_t e = m.ix[i]; \
      if (!e) return -1; \
      if (m.h[e - 1] == h && M##_EQ(m.k[e - 1], key)) return (int64_t)e - 1; } } \
  PN_FN int64_t M##_find(M m, K key) { return m.n ? M##_look(m, key, M##_hash(key)) : -1; } \
  PN_FN int64_t M##_at(int line, M m, K key) { \
    int64_t i = M##_find(m, key); \
    if (PN_RARE(i < 0)) { pn_buf b = {0}; SHOWK(&b, key, true); pn_str s = pn_done(&b); pn_panic(line, "the map has no key %.*s", (int)(s.n > 200 ? 200 : s.n), s.p); } \
    return i; } \
  PN_FN void M##_link(M *m, int64_t e) { \
    uint64_t i = m->h[e] & m->mask; \
    while (m->ix[i]) i = (i + 1) & m->mask; \
    m->ix[i] = (uint32_t)e + 1; } \
  PN_FN void M##_room(M *m) { \
    M o = *m; \
    int64_t cap = !o.cap ? 8 : o.n * 2 > o.cap ? o.cap * 2 : o.cap; \
    if (cap > (int64_t)1 << 30) pn_panic(0, "the map has too many entries"); \
    m->k = pn_alloc(pn_size(cap, sizeof(K))); m->v = pn_alloc(pn_size(cap, sizeof(V))); \
    m->h = pn_alloc(pn_size(cap, 4)); m->ix = calloc((size_t)cap * 2, 4); \
    if (!m->ix) pn_panic(0, "the computer has no memory left"); \
    m->cap = cap; m->used = 0; m->mask = (uint64_t)cap * 2 - 1; \
    for (int64_t i = 0; i < o.used; i++) if (o.h[i]) { \
      m->k[m->used] = o.k[i]; m->v[m->used] = o.v[i]; m->h[m->used] = o.h[i]; M##_link(m, m->used++); } \
    free(o.k); free(o.v); free(o.h); free(o.ix); } \
  PN_FN void M##_set(M *m, K key, V val) { \
    uint32_t h = M##_hash(key); \
    int64_t i = M##_look(*m, key, h); \
    if (i >= 0) { DROPK(&key); V old = m->v[i]; m->v[i] = val; DROPV(&old); return; } \
    if (m->used == m->cap) M##_room(m); \
    i = m->used++; m->k[i] = key; m->v[i] = val; m->h[i] = h; m->n++; \
    M##_link(m, i); } \
  PN_FN bool M##_remove(M *m, K key, V *out) { \
    int64_t i = M##_find(*m, key); \
    if (i < 0) return false; \
    m->h[i] = 0; m->n--; *out = m->v[i]; DROPK(&m->k[i]); \
    return true; } \
  PN_FN void M##_clear(M *m) { \
    for (int64_t i = 0; i < m->used; i++) if (m->h[i]) { DROPK(&m->k[i]); DROPV(&m->v[i]); } \
    if (m->ix) memset(m->ix, 0, (size_t)m->cap * 8); \
    m->n = m->used = 0; } \
  PN_FN LK M##_keys(M m) { LK l = {0}; for (int64_t i = 0; i < m.used; i++) if (m.h[i]) LK##_push(&l, CLONEK(m.k[i])); return l; } \
  PN_FN LV M##_values(M m) { LV l = {0}; for (int64_t i = 0; i < m.used; i++) if (m.h[i]) LV##_push(&l, CLONEV(m.v[i])); return l; }

#ifdef _WIN32
typedef struct { HANDLE h; pn_buf b; } pn_pipe_in;
typedef struct { HANDLE h; pn_str s; } pn_pipe_out;
static DWORD WINAPI pn_read_pipe(LPVOID p) {
  pn_pipe_in *x = p;
  char t[16384];
  DWORD n = 0;
  while (ReadFile(x->h, t, sizeof t, &n, NULL) && n > 0) pn_add(&x->b, t, (int64_t)n);
  CloseHandle(x->h);
  return 0;
}
static DWORD WINAPI pn_write_pipe(LPVOID p) {
  pn_pipe_out *x = p;
  int64_t sent = 0;
  while (sent < x->s.n) {
    DWORD chunk = x->s.n - sent > 65536 ? 65536 : (DWORD)(x->s.n - sent), wrote = 0;
    if (!WriteFile(x->h, x->s.p + sent, chunk, &wrote, NULL) || wrote == 0) break;
    sent += wrote;
  }
  CloseHandle(x->h);
  return 0;
}
PN_FN void pn_quote_win_arg(pn_buf *b, const char *s) {
  bool q = !*s;
  for (const char *p = s; *p && !q; p++) {
    if (*p == ' ' || *p == '\t' || *p == '\n' || *p == '\v' || *p == '"') q = true;
  }
  if (!q) { pn_add(b, s, (int64_t)strlen(s)); return; }
  PN_ADDS(b, "\"");
  for (const char *p = s; *p;) {
    int64_t bs = 0;
    while (*p == '\\') { bs++; p++; }
    if (!*p) {
      for (int64_t k = 0; k < bs * 2; k++) PN_ADDS(b, "\\");
      break;
    }
    if (*p == '"') {
      for (int64_t k = 0; k < bs * 2 + 1; k++) PN_ADDS(b, "\\");
      PN_ADDS(b, "\"");
      p++;
    } else {
      for (int64_t k = 0; k < bs; k++) PN_ADDS(b, "\\");
      pn_add(b, p, 1);
      p++;
    }
  }
  PN_ADDS(b, "\"");
}
PN_FN int pn_run(char **argv, pn_str in, int64_t *code, pn_str *out, pn_str *err) {
  if (!argv || !argv[0]) return EINVAL;
  pn_buf cmd = {0};
  for (int k = 0; argv[k]; k++) {
    if (k) PN_ADDS(&cmd, " ");
    pn_quote_win_arg(&cmd, argv[k]);
  }
  pn_str cs = pn_done(&cmd);
  wchar_t *wcmd = pn_wstr(cs.p, cs.n);
  drop_str(&cs);
  if (!wcmd) return errno ? errno : EINVAL;
  SECURITY_ATTRIBUTES sa = {sizeof sa, NULL, TRUE};
  HANDLE ir = NULL, iw = NULL, or_ = NULL, ow = NULL, er = NULL, ew = NULL;
  if (!CreatePipe(&ir, &iw, &sa, 0) || !CreatePipe(&or_, &ow, &sa, 0) || !CreatePipe(&er, &ew, &sa, 0)) {
    free(wcmd);
    if (ir) CloseHandle(ir);
    if (iw) CloseHandle(iw);
    if (or_) CloseHandle(or_);
    if (ow) CloseHandle(ow);
    if (er) CloseHandle(er);
    if (ew) CloseHandle(ew);
    return EIO;
  }
  SetHandleInformation(iw, HANDLE_FLAG_INHERIT, 0);
  SetHandleInformation(or_, HANDLE_FLAG_INHERIT, 0);
  SetHandleInformation(er, HANDLE_FLAG_INHERIT, 0);
  STARTUPINFOW si;
  memset(&si, 0, sizeof si);
  si.cb = sizeof si;
  si.dwFlags = STARTF_USESTDHANDLES;
  si.hStdInput = ir;
  si.hStdOutput = ow;
  si.hStdError = ew;
  PROCESS_INFORMATION pi;
  memset(&pi, 0, sizeof pi);
  fflush(stdout);
  BOOL ok = CreateProcessW(NULL, wcmd, NULL, NULL, TRUE, 0, NULL, NULL, &si, &pi);
  DWORD le = ok ? 0 : GetLastError();
  free(wcmd);
  CloseHandle(ir); CloseHandle(ow); CloseHandle(ew);
  if (!ok) {
    CloseHandle(iw); CloseHandle(or_); CloseHandle(er);
    return le == ERROR_FILE_NOT_FOUND || le == ERROR_PATH_NOT_FOUND ? ENOENT : le == ERROR_ACCESS_DENIED ? EACCES : EIO;
  }
  pn_pipe_in po = {or_, {0}}, pe = {er, {0}};
  pn_pipe_out pw = {iw, in};
  HANDLE te = CreateThread(NULL, 0, pn_read_pipe, &pe, 0, NULL);
  HANDLE tw = NULL;
  if (in.n > 0) tw = CreateThread(NULL, 0, pn_write_pipe, &pw, 0, NULL);
  else CloseHandle(iw);
  if (in.n > 0 && !tw) pn_write_pipe(&pw);
  pn_read_pipe(&po);
  if (te) { WaitForSingleObject(te, INFINITE); CloseHandle(te); }
  else pn_read_pipe(&pe);
  if (tw) { WaitForSingleObject(tw, INFINITE); CloseHandle(tw); }
  WaitForSingleObject(pi.hProcess, INFINITE);
  DWORD ec = 0;
  GetExitCodeProcess(pi.hProcess, &ec);
  *code = (int64_t)ec;
  CloseHandle(pi.hProcess);
  CloseHandle(pi.hThread);
  pn_str a = pn_done(&po.b), b = pn_done(&pe.b);
  *out = pn_outside(a.p, a.n);
  *err = pn_outside(b.p, b.n);
  drop_str(&a); drop_str(&b);
  return 0;
}

#define PN_HEAD_MAX 16384
#define PN_BODY_MAX (4 << 20)
#define PN_WAIT_MS 5000
static PN_LOCAL SOCKET pn_client = INVALID_SOCKET;
static PN_LOCAL pn_buf pn_leftover;
PN_FN int64_t pn_held_fd(int64_t id);
PN_FN int pn_sock_err(void) {
  switch (WSAGetLastError()) {
    case WSAEACCES: return EACCES;
    case WSAEADDRINUSE: return EADDRINUSE;
    case WSAEADDRNOTAVAIL: return EADDRNOTAVAIL;
    case WSAECONNREFUSED: return ECONNREFUSED;
    case WSAECONNRESET: return ECONNRESET;
    case WSAECONNABORTED: return ECONNABORTED;
    case WSAETIMEDOUT: return ETIMEDOUT;
    case WSAEINVAL: return EINVAL;
    case WSAEWOULDBLOCK: return EAGAIN;
    case WSAEINTR: return EINTR;
    default: return EIO;
  }
}
PN_FN int64_t pn_listen(pn_str host, int64_t port) {
  struct sockaddr_storage a;
  socklen_t slen = 0;
  int family = AF_INET;
  if (!pn_parse_listen_addr(host, port, &a, &slen, &family)) return -EINVAL;
  SOCKET f = socket(family, SOCK_STREAM, 0);
  int one = 1;
  if (f == INVALID_SOCKET) return -pn_sock_err();
  setsockopt(f, SOL_SOCKET, SO_EXCLUSIVEADDRUSE, (const char *)&one, sizeof one);
  if (bind(f, (struct sockaddr *)&a, slen) != 0 || listen(f, 128) != 0) {
    int e = pn_sock_err();
    closesocket(f);
    return -e;
  }
  return (int64_t)f;
}
PN_FN int64_t pn_port(int64_t f) {
  struct sockaddr_storage a;
  socklen_t n = sizeof a;
  return getsockname((SOCKET)f, (struct sockaddr *)&a, &n) ? 0 : pn_addr_port(&a);
}
PN_FN void pn_send(const char *p, int64_t n) {
  int64_t end = pn_now_ms() + PN_WAIT_MS * 4;
  while (n > 0 && pn_now_ms() < end) {
    int chunk = n > 65536 ? 65536 : (int)n;
    int k = send(pn_client, p, chunk, 0);
    if (k <= 0 && WSAGetLastError() != WSAEINTR) return;
    if (k > 0) { p += k; n -= k; }
  }
}
PN_FN void pn_reply(int64_t f, pn_str head, pn_str body) {
  if (pn_client == INVALID_SOCKET || f != (int64_t)pn_client) return;
  if (pn_leftover.h) { pn_release(pn_leftover.h); pn_leftover = (pn_buf){0}; }
  pn_send(head.p, head.n);
  pn_send(body.p, body.n);
  shutdown(pn_client, SD_SEND);
  closesocket(pn_client);
  pn_client = INVALID_SOCKET;
}
PN_FN void pn_refuse(const char *m) {
  char t[200];
  int n = snprintf(t, sizeof t, "HTTP/1.1 %s\r\nContent-Length: 0\r\nConnection: close\r\n\r\n", m);
  pn_reply((int64_t)pn_client, (pn_str){t, n, NULL}, PN_S(""));
}
PN_FN bool pn_more_bytes(pn_buf *b, int64_t end) {
  char t[8192];
  int64_t left = end - pn_now_ms();
  WSAPOLLFD p = {pn_client, POLLIN, 0};
  if (left <= 0 || WSAPoll(&p, 1, (int)left) <= 0) return false;
  int n = recv(pn_client, t, sizeof t, 0);
  if (n > 0) pn_add(b, t, n);
  return n > 0;
}
PN_FN int64_t pn_accept(int64_t f, pn_str out[4]) {
  if (pn_client != INVALID_SOCKET) pn_refuse("500 Internal Server Error");
  if (pn_leftover.h) { pn_release(pn_leftover.h); pn_leftover = (pn_buf){0}; }
  fflush(stdout);
  for (;;) {
    int64_t listening = pn_held_fd(f);
    if (listening < 0) return -EBADF;
    pn_client = accept((SOCKET)listening, NULL, NULL);
    if (pn_client == INVALID_SOCKET) {
      int e = pn_sock_err();
      if (e == EINTR || e == ECONNABORTED) continue;
      return -e;
    }
    DWORD ms = PN_WAIT_MS;
    setsockopt(pn_client, SOL_SOCKET, SO_SNDTIMEO, (const char *)&ms, sizeof ms);
    int64_t end = pn_now_ms() + PN_WAIT_MS, head = -1, size = 0;
    const char *bad = NULL;
    pn_buf b = {0};
    while (head < 0 && !bad) {
      if (!pn_more_bytes(&b, end)) { bad = "408 Request Timeout"; break; }
      head = pn_find((pn_str){b.h->data, b.n, NULL}, PN_S("\r\n\r\n"), 0);
      if (head > PN_HEAD_MAX || (head < 0 && b.n > PN_HEAD_MAX)) bad = "431 Request Header Fields Too Large";
    }
    int64_t l1 = 0, s1 = 0, s2 = 0;
    if (!bad) {
      pn_str all = {b.h->data, head, NULL};
      l1 = pn_find(all, PN_S("\r\n"), 0);
      if (l1 < 0) l1 = head;
      pn_str first = pn_part(all, 0, l1);
      s1 = pn_find(first, PN_S(" "), 0);
      s2 = s1 < 0 ? -1 : pn_find(first, PN_S(" "), s1 + 1);
      if (s1 <= 0 || s2 < 0 || first.p[s1 + 1] != '/' || !pn_starts(pn_part(first, s2 + 1, l1), PN_S("HTTP/1."))) bad = "400 Bad Request";
      int lengths = 0;
      for (int64_t i = l1 + 2; !bad && i < head;) {
        int64_t j = pn_find(all, PN_S("\r\n"), i);
        if (j < 0) j = head;
        if (j - i > 15 && !_strnicmp(all.p + i, "Content-Length:", 15)) {
          __int128 v;
          pn_str num = pn_trim(pn_part(all, i + 15, j));
          if (lengths++ || !num.n || num.p[0] < '0' || num.p[0] > '9' || !pn_parse_int(num, 0, INT64_MAX, &v)) bad = "400 Bad Request";
          else if (v > PN_BODY_MAX) bad = "413 Content Too Large";
          else size = (int64_t)v;
        } else if (j - i > 18 && !_strnicmp(all.p + i, "Transfer-Encoding:", 18)) bad = "501 Not Implemented";
        i = j + 2;
      }
    }
    while (!bad && b.n - head - 4 < size) if (!pn_more_bytes(&b, end)) bad = "408 Request Timeout";
    if (!bad) {
      const char *p = b.h->data;
      out[0] = pn_outside(p, s1);
      out[1] = pn_outside(p + s1 + 1, s2 - s1 - 1);
      out[2] = l1 < head ? pn_outside(p + l1 + 2, head - l1 - 2) : PN_S("");
      out[3] = pn_outside(p + head + 4, size);
      int64_t used = head + 4 + size;
      if (b.n > used) pn_add(&pn_leftover, p + used, b.n - used);
    }
    pn_str t = pn_done(&b);
    drop_str(&t);
    if (!bad) return (int64_t)pn_client;
    pn_refuse(bad);
  }
}
#else
PN_FN int pn_run(char **argv, pn_str in, int64_t *code, pn_str *out, pn_str *err) {
  int i[2], o[2], e[2], x[2], fail = 0;
  if (pipe(i)) return errno;
  if (pipe(o)) { fail = errno; close(i[0]); close(i[1]); return fail; }
  if (pipe(e)) { fail = errno; close(i[0]); close(i[1]); close(o[0]); close(o[1]); return fail; }
  if (pipe(x)) { fail = errno; close(i[0]); close(i[1]); close(o[0]); close(o[1]); close(e[0]); close(e[1]); return fail; }
  int all[] = {i[0], i[1], o[0], o[1], e[0], e[1], x[0], x[1]};
  for (int k = 0; k < 8; k++) fcntl(all[k], F_SETFD, FD_CLOEXEC);
  fflush(stdout);
  pid_t pid = fork();
  if (pid == 0) {
    signal(SIGPIPE, SIG_DFL);
    if (dup2(i[0], 0) >= 0 && dup2(o[1], 1) >= 0 && dup2(e[1], 2) >= 0) execvp(argv[0], argv);
    int why = errno;
    if (write(x[1], &why, sizeof why) < 0) {}
    _exit(127);
  }
  if (pid < 0) fail = errno;
  close(i[0]); close(o[1]); close(e[1]); close(x[1]);
  if (!fail && read(x[0], &fail, sizeof fail) != (ssize_t)sizeof fail) fail = 0;
  close(x[0]);
  if (fail) { close(i[1]); close(o[0]); close(e[0]); if (pid > 0) waitpid(pid, NULL, 0); return fail; }
  fcntl(i[1], F_SETFL, O_NONBLOCK);
  pn_buf bo = {0}, be = {0};
  int64_t sent = 0;
  struct pollfd p[3] = {{o[0], POLLIN, 0}, {e[0], POLLIN, 0}, {i[1], POLLOUT, 0}};
  if (!in.n) { close(i[1]); p[2].fd = -1; }
  while (p[0].fd >= 0 || p[1].fd >= 0) {
    if (poll(p, 3, -1) < 0) { if (errno == EINTR) continue; break; }
    for (int k = 0; k < 2; k++) if (p[k].fd >= 0 && p[k].revents) {
      char t[16384];
      ssize_t n = read(p[k].fd, t, sizeof t);
      if (n > 0) pn_add(k ? &be : &bo, t, n);
      else if (n == 0 || errno != EINTR) { close(p[k].fd); p[k].fd = -1; }
    }
    if (p[2].fd >= 0 && p[2].revents) {
      ssize_t n = write(p[2].fd, in.p + sent, (size_t)(in.n - sent));
      if (n > 0) sent += n;
      if (sent == in.n || (n < 0 && errno != EAGAIN && errno != EINTR)) { close(p[2].fd); p[2].fd = -1; }
    }
  }
  if (p[2].fd >= 0) close(p[2].fd);
  int st = 0;
  while (waitpid(pid, &st, 0) < 0 && errno == EINTR) {}
  *code = WIFEXITED(st) ? WEXITSTATUS(st) : 128 + WTERMSIG(st);
  pn_str a = pn_done(&bo), b = pn_done(&be);
  *out = pn_outside(a.p, a.n);
  *err = pn_outside(b.p, b.n);
  drop_str(&a); drop_str(&b);
  return 0;
}

#define PN_HEAD_MAX 16384
#define PN_BODY_MAX (4 << 20)
#define PN_WAIT_MS 5000
static PN_LOCAL int pn_client = -1;
static PN_LOCAL pn_buf pn_leftover;
PN_FN int64_t pn_held_fd(int64_t id);
PN_FN int64_t pn_listen(pn_str host, int64_t port) {
  struct sockaddr_storage a;
  socklen_t slen = 0;
  int family = AF_INET;
  if (!pn_parse_listen_addr(host, port, &a, &slen, &family)) return -EINVAL;
  int f = socket(family, SOCK_STREAM, 0), one = 1;
  if (f < 0) return -errno;
  fcntl(f, F_SETFD, FD_CLOEXEC);
  setsockopt(f, SOL_SOCKET, SO_REUSEADDR, &one, sizeof one);
  if (family == AF_INET && port && ((struct sockaddr_in *)&a)->sin_addr.s_addr != htonl(INADDR_ANY)) {
    struct sockaddr_in every = *(struct sockaddr_in *)&a;
    every.sin_addr.s_addr = htonl(INADDR_ANY);
    int probe = socket(AF_INET, SOCK_STREAM, 0);
    if (probe >= 0) {
      setsockopt(probe, SOL_SOCKET, SO_REUSEADDR, &one, sizeof one);
      int taken = bind(probe, (struct sockaddr *)&every, sizeof every) && errno == EADDRINUSE;
      close(probe);
      if (taken) { close(f); return -EADDRINUSE; }
    }
  }
  if (bind(f, (struct sockaddr *)&a, slen) || listen(f, 128)) { int e = errno; close(f); return -e; }
  return f;
}
PN_FN int64_t pn_port(int64_t f) {
  struct sockaddr_storage a;
  socklen_t n = sizeof a;
  return getsockname((int)f, (struct sockaddr *)&a, &n) ? 0 : pn_addr_port(&a);
}
PN_FN void pn_send(const char *p, int64_t n) {
  int64_t end = pn_now_ms() + PN_WAIT_MS * 4;
  while (n > 0 && pn_now_ms() < end) {
    ssize_t k = send(pn_client, p, (size_t)n, 0);
    if (k <= 0 && errno != EINTR) return;
    if (k > 0) { p += k; n -= k; }
  }
}
PN_FN void pn_reply(int64_t f, pn_str head, pn_str body) {
  if (pn_client < 0 || f != pn_client) return;
  if (pn_leftover.h) { pn_release(pn_leftover.h); pn_leftover = (pn_buf){0}; }
  pn_send(head.p, head.n);
  pn_send(body.p, body.n);
  shutdown(pn_client, SHUT_WR);
  close(pn_client);
  pn_client = -1;
}
PN_FN void pn_refuse(const char *m) {
  char t[200];
  int n = snprintf(t, sizeof t, "HTTP/1.1 %s\r\nContent-Length: 0\r\nConnection: close\r\n\r\n", m);
  pn_reply(pn_client, (pn_str){t, n, NULL}, PN_S(""));
}
PN_FN bool pn_more_bytes(pn_buf *b, int64_t end) {
  char t[8192];
  int64_t left = end - pn_now_ms();
  struct pollfd p = {pn_client, POLLIN, 0};
  if (left <= 0 || poll(&p, 1, (int)left) <= 0) return false;
  ssize_t n = recv(pn_client, t, sizeof t, 0);
  if (n > 0) pn_add(b, t, n);
  return n > 0;
}
PN_FN int64_t pn_next_client(int64_t id) {
  for (;;) {
    int64_t f = pn_held_fd(id);
    if (f < 0) return -EBADF;
#ifdef PN_THREADS
    struct pollfd w = {(int)f, POLLIN, 0};
    int ready = poll(&w, 1, 100);
    if (!ready || (ready < 0 && errno == EINTR)) continue;
#endif
    int c = accept((int)f, NULL, NULL);
    if (c < 0) {
      if (errno == EINTR || errno == ECONNABORTED || errno == EAGAIN || errno == EWOULDBLOCK) continue;
      return -errno;
    }
#ifdef PN_THREADS
    fcntl(c, F_SETFL, fcntl(c, F_GETFL, 0) & ~O_NONBLOCK);
#endif
    return c;
  }
}
PN_FN int64_t pn_accept(int64_t f, pn_str out[4]) {
  if (pn_client >= 0) pn_refuse("500 Internal Server Error");
  if (pn_leftover.h) { pn_release(pn_leftover.h); pn_leftover = (pn_buf){0}; }
  fflush(stdout);
  for (;;) {
    int64_t c = pn_next_client(f);
    if (c < 0) return c;
    pn_client = (int)c;
    fcntl(pn_client, F_SETFD, FD_CLOEXEC);
    struct timeval tv = {PN_WAIT_MS / 1000, 0};
    setsockopt(pn_client, SOL_SOCKET, SO_SNDTIMEO, &tv, sizeof tv);
    int64_t end = pn_now_ms() + PN_WAIT_MS, head = -1, size = 0;
    const char *bad = NULL;
    pn_buf b = {0};
    while (head < 0 && !bad) {
      if (!pn_more_bytes(&b, end)) { bad = "408 Request Timeout"; break; }
      head = pn_find((pn_str){b.h->data, b.n, NULL}, PN_S("\r\n\r\n"), 0);
      if (head > PN_HEAD_MAX || (head < 0 && b.n > PN_HEAD_MAX)) bad = "431 Request Header Fields Too Large";
    }
    int64_t l1 = 0, s1 = 0, s2 = 0;
    if (!bad) {
      pn_str all = {b.h->data, head, NULL};
      l1 = pn_find(all, PN_S("\r\n"), 0);
      if (l1 < 0) l1 = head;
      pn_str first = pn_part(all, 0, l1);
      s1 = pn_find(first, PN_S(" "), 0);
      s2 = s1 < 0 ? -1 : pn_find(first, PN_S(" "), s1 + 1);
      if (s1 <= 0 || s2 < 0 || first.p[s1 + 1] != '/' || !pn_starts(pn_part(first, s2 + 1, l1), PN_S("HTTP/1."))) bad = "400 Bad Request";
      int lengths = 0;
      for (int64_t i = l1 + 2; !bad && i < head;) {
        int64_t j = pn_find(all, PN_S("\r\n"), i);
        if (j < 0) j = head;
        if (j - i > 15 && !strncasecmp(all.p + i, "Content-Length:", 15)) {
          __int128 v;
          pn_str num = pn_trim(pn_part(all, i + 15, j));
          if (lengths++ || !num.n || num.p[0] < '0' || num.p[0] > '9' || !pn_parse_int(num, 0, INT64_MAX, &v)) bad = "400 Bad Request";
          else if (v > PN_BODY_MAX) bad = "413 Content Too Large";
          else size = (int64_t)v;
        } else if (j - i > 18 && !strncasecmp(all.p + i, "Transfer-Encoding:", 18)) bad = "501 Not Implemented";
        i = j + 2;
      }
    }
    while (!bad && b.n - head - 4 < size) if (!pn_more_bytes(&b, end)) bad = "408 Request Timeout";
    if (!bad) {
      const char *p = b.h->data;
      out[0] = pn_outside(p, s1);
      out[1] = pn_outside(p + s1 + 1, s2 - s1 - 1);
      out[2] = l1 < head ? pn_outside(p + l1 + 2, head - l1 - 2) : PN_S("");
      out[3] = pn_outside(p + head + 4, size);
      int64_t used = head + 4 + size;
      if (b.n > used) pn_add(&pn_leftover, p + used, b.n - used);
    }
    pn_str t = pn_done(&b);
    drop_str(&t);
    if (!bad) return pn_client;
    pn_refuse(bad);
  }
}
#endif

#ifdef _WIN32
typedef SOCKET pn_sock;
#define PN_NONE INVALID_SOCKET
#define PN_SOCK_ERR pn_sock_err()
#define PN_SHUT closesocket
#define PN_POLL WSAPoll
#define PN_BUSY(e) ((e) == EAGAIN)
#define PN_SOCK_CODE(e) (WSASetLastError(e), pn_sock_err())
#else
typedef int pn_sock;
#define PN_NONE (-1)
#define PN_SOCK_ERR errno
#define PN_SHUT close
#define PN_POLL poll
#define PN_BUSY(e) ((e) == EINPROGRESS)
#define PN_SOCK_CODE(e) (e)
#endif
#define PN_OPEN_MAX 512
#define PN_TAKE_MAX (16 << 20)
#define PN_LINE_MAX (1 << 20)
#define PN_IDLE_MS 30000
#define PN_SOCKET_IDLE_MS 600000
static struct pn_open_sock { int64_t id; pn_sock f; void *tls; char *extra; int64_t extra_n, extra_at; } pn_socks[PN_OPEN_MAX];
struct pn_tls_hooks {
  void (*hold)(void *);
  void (*drop)(void *);
  void (*end)(void *);
  int (*move)(void *, char *, const char *, int, bool);
};
static const struct pn_tls_hooks *pn_tls;
static int64_t pn_last_sock;

PN_FN void pn_nonblock(pn_sock f, bool on) {
#ifdef _WIN32
  u_long v = on;
  ioctlsocket(f, FIONBIO, &v);
#else
  int flags = fcntl(f, F_GETFL, 0);
  fcntl(f, F_SETFL, on ? flags | O_NONBLOCK : flags & ~O_NONBLOCK);
#endif
}
PN_FN void pn_patience(pn_sock f, int64_t ms) {
#ifdef _WIN32
  DWORD t = (DWORD)ms;
#else
  struct timeval t = {ms / 1000, (ms % 1000) * 1000};
#endif
  setsockopt(f, SOL_SOCKET, SO_RCVTIMEO, (const char *)&t, sizeof t);
  setsockopt(f, SOL_SOCKET, SO_SNDTIMEO, (const char *)&t, sizeof t);
}
PN_FN int64_t pn_keep(pn_sock f) {
  PN_GUARD();
  for (int i = 0; i < PN_OPEN_MAX; i++) {
    if (pn_socks[i].id) continue;
    int64_t id = ++pn_last_sock;
    pn_socks[i] = (struct pn_open_sock){id, f, NULL, NULL, 0, 0};
    PN_UNGUARD();
    return id;
  }
  PN_UNGUARD();
  PN_SHUT(f);
  return -EMFILE;
}
PN_FN pn_sock pn_held(int64_t id) {
  pn_sock f = PN_NONE;
  PN_GUARD();
  for (int i = 0; id > 0 && i < PN_OPEN_MAX; i++) if (pn_socks[i].id == id) f = pn_socks[i].f;
  PN_UNGUARD();
  return f;
}
#ifdef PN_THREADS
static pn_lock pn_send_locks[PN_OPEN_MAX] = {[0 ... PN_OPEN_MAX - 1] = PN_LOCK_INIT};
#define PN_SENDING(at) pn_lock_take(&pn_send_locks[at])
#define PN_SENT(at) pn_lock_give(&pn_send_locks[at])
#else
#define PN_SENDING(at) ((void)(at))
#define PN_SENT(at) ((void)(at))
#endif
PN_FN pn_sock pn_borrow(int64_t id, void **tls);
PN_FN void pn_give_back(void *tls);
PN_FN int pn_slot(int64_t id) {
  int at = -1;
  PN_GUARD();
  for (int i = 0; id > 0 && i < PN_OPEN_MAX; i++) if (pn_socks[i].id == id) at = i;
  PN_UNGUARD();
  return at;
}
PN_FN void pn_net_close(int64_t id) {
  int at = pn_slot(id);
  if (at < 0) return;
  PN_GUARD();
  if (pn_socks[at].id == id && !pn_socks[at].tls) {
#ifdef _WIN32
    shutdown(pn_socks[at].f, SD_BOTH);
#else
    shutdown(pn_socks[at].f, SHUT_RDWR);
#endif
  }
  PN_UNGUARD();
  PN_SENDING(at);
  PN_GUARD();
  if (pn_socks[at].id == id) {
    free(pn_socks[at].extra);
    pn_socks[at].extra = NULL;
    pn_socks[at].extra_n = pn_socks[at].extra_at = 0;
    if (pn_socks[at].tls) pn_tls->end(pn_socks[at].tls);
    else PN_SHUT(pn_socks[at].f);
    pn_socks[at].id = 0;
    pn_socks[at].tls = NULL;
  }
  PN_UNGUARD();
  PN_SENT(at);
}
PN_FN int64_t pn_upgrade(int64_t f, pn_str head) {
  if (pn_client == PN_NONE || f != (int64_t)pn_client) return -EBADF;
  pn_sock c = pn_client;
  pn_client = PN_NONE;
  pn_str extra = pn_done(&pn_leftover);
  pn_leftover = (pn_buf){0};
  const char *p = head.p;
  int64_t left = head.n;
  int64_t end = pn_now_ms() + PN_WAIT_MS * 4;
  int why = 0;
  while (left > 0) {
    if (pn_now_ms() >= end) { why = ETIMEDOUT; break; }
    int chunk = left > 65536 ? 65536 : (int)left;
    int64_t k = send(c, p, chunk, 0);
    if (k <= 0) {
      int e = PN_SOCK_ERR;
      if (e == EINTR) continue;
      why = e ? e : EIO;
      break;
    }
    p += k;
    left -= k;
  }
  if (why) {
    drop_str(&extra);
    PN_SHUT(c);
    return -why;
  }
#ifdef _WIN32
  DWORD z = PN_SOCKET_IDLE_MS, st = PN_IDLE_MS;
#else
  struct timeval z = {PN_SOCKET_IDLE_MS / 1000, 0}, st = {PN_IDLE_MS / 1000, (PN_IDLE_MS % 1000) * 1000};
#endif
  setsockopt(c, SOL_SOCKET, SO_RCVTIMEO, (const char *)&z, sizeof z);
  setsockopt(c, SOL_SOCKET, SO_SNDTIMEO, (const char *)&st, sizeof st);
  int64_t id = pn_keep(c);
  if (id < 0) {
    drop_str(&extra);
    return id;
  }
  if (extra.n > 0) {
    char *buf = pn_alloc((size_t)extra.n);
    memcpy(buf, extra.p, (size_t)extra.n);
    PN_GUARD();
    for (int i = 0; i < PN_OPEN_MAX; i++) {
      if (pn_socks[i].id == id) {
        pn_socks[i].extra = buf;
        pn_socks[i].extra_n = extra.n;
        pn_socks[i].extra_at = 0;
        break;
      }
    }
    PN_UNGUARD();
  }
  drop_str(&extra);
  return id;
}
PN_FN int pn_net_send_raw(int64_t id, const uint8_t *data, int64_t len) {
  int at = pn_slot(id);
  if (at < 0) return EBADF;
  PN_SENDING(at);
  void *tls;
  pn_sock f = pn_borrow(id, &tls);
  if (f == PN_NONE) {
    PN_SENT(at);
    return EBADF;
  }
  int why = 0;
  const char *p = (const char *)data;
  for (int64_t left = len; left > 0;) {
    int chunk = left > 65536 ? 65536 : (int)left;
    int64_t k = tls ? pn_tls->move(tls, NULL, p, chunk, false) : send(f, p, chunk, 0);
    if (k <= 0) {
      int e = PN_SOCK_ERR;
      if (!tls && e == EINTR) continue;
      why = e ? e : EIO;
      break;
    }
    p += k;
    left -= k;
  }
  pn_give_back(tls);
  PN_SENT(at);
  return why;
}
PN_FN int pn_net_recv_raw(int64_t id, int64_t max, uint8_t *buf, int64_t cap, int64_t *got) {
  *got = 0;
  if (max <= 0) return 0;
  if (max > cap) max = cap;
  void *tls = NULL;
  pn_sock f = PN_NONE;
  PN_GUARD();
  for (int i = 0; id > 0 && i < PN_OPEN_MAX; i++) {
    if (pn_socks[i].id != id) continue;
    f = pn_socks[i].f;
    if (pn_socks[i].extra && pn_socks[i].extra_at < pn_socks[i].extra_n) {
      int64_t avail = pn_socks[i].extra_n - pn_socks[i].extra_at;
      int64_t take = avail < max ? avail : max;
      memcpy(buf, pn_socks[i].extra + pn_socks[i].extra_at, (size_t)take);
      pn_socks[i].extra_at += take;
      if (pn_socks[i].extra_at == pn_socks[i].extra_n) {
        free(pn_socks[i].extra);
        pn_socks[i].extra = NULL;
        pn_socks[i].extra_n = 0;
        pn_socks[i].extra_at = 0;
      }
      *got = take;
      PN_UNGUARD();
      return 0;
    }
    tls = pn_socks[i].tls;
    if (tls) pn_tls->hold(tls);
    break;
  }
  PN_UNGUARD();
  if (f == PN_NONE) return EBADF;
  for (;;) {
    int64_t n = tls ? pn_tls->move(tls, (char *)buf, NULL, (int)max, false) : recv(f, (char *)buf, (int)max, 0);
    if (n < 0) {
      int e = PN_SOCK_ERR;
      if (!tls && e == EINTR) continue;
      if (e == EAGAIN) e = ETIMEDOUT;
      pn_give_back(tls);
      return e ? e : ECONNRESET;
    }
    *got = n;
    pn_give_back(tls);
    return 0;
  }
}
PN_FN int pn_find_host(pn_str host, int64_t port, int kind, struct addrinfo **out) {
  if (port < 0 || port > 65535 || (host.n > 0 && memchr(host.p, 0, (size_t)host.n))) return EINVAL;
  pn_str h = pn_unwrap_host(host);
  struct addrinfo want;
  memset(&want, 0, sizeof want);
  want.ai_family = AF_UNSPEC;
  want.ai_socktype = kind;
  char number[8], *name = pn_cstr(h);
  snprintf(number, sizeof number, "%d", (int)port);
  int bad = getaddrinfo(name, number, &want, out);
  free(name);
  return bad ? ENOENT : 0;
}
PN_FN int64_t pn_connect(pn_str host, int64_t port, int64_t wait) {
  struct addrinfo *all;
  int why = pn_find_host(host, port, SOCK_STREAM, &all);
  if (why) return -why;
  why = ECONNREFUSED;
  if (wait < 1) wait = 1;
  if (wait > 60000) wait = 60000;
  for (struct addrinfo *a = all; a; a = a->ai_next) {
    pn_sock f = socket(a->ai_family, a->ai_socktype, a->ai_protocol);
    if (f == PN_NONE) { why = PN_SOCK_ERR; continue; }
    pn_nonblock(f, true);
    int bad = connect(f, a->ai_addr, (socklen_t)a->ai_addrlen) ? PN_SOCK_ERR : 0;
    if (bad && PN_BUSY(bad)) {
      struct pollfd p = {f, POLLOUT, 0};
      int ready = PN_POLL(&p, 1, (int)wait);
      socklen_t n = sizeof bad;
      if (ready <= 0) bad = ETIMEDOUT;
      else if (getsockopt(f, SOL_SOCKET, SO_ERROR, (char *)&bad, &n)) bad = EIO;
      else if (bad) bad = PN_SOCK_CODE(bad);
    }
    if (!bad) {
      pn_nonblock(f, false);
      pn_patience(f, PN_IDLE_MS);
      freeaddrinfo(all);
      return pn_keep(f);
    }
    why = bad;
    PN_SHUT(f);
  }
  freeaddrinfo(all);
  return -why;
}
PN_FN int64_t pn_serve(pn_str host, int64_t port) {
  int64_t f = pn_listen(host, port);
  if (f < 0) return f;
#if defined(PN_THREADS) && !defined(_WIN32)
  pn_nonblock((pn_sock)f, true);
#endif
  return pn_keep((pn_sock)f);
}
PN_FN int64_t pn_held_fd(int64_t id) {
  pn_sock f = pn_held(id);
  return f == PN_NONE ? -1 : (int64_t)f;
}
PN_FN int64_t pn_local_port(int64_t id) {
  return pn_port((int64_t)pn_held(id));
}
PN_FN int64_t pn_connection(int64_t id) {
  fflush(stdout);
#ifdef _WIN32
  pn_sock f = pn_held(id);
  if (f == PN_NONE) return -EBADF;
  pn_sock c = accept(f, NULL, NULL);
  if (c == PN_NONE) return -PN_SOCK_ERR;
#else
  int64_t got = pn_next_client(id);
  if (got < 0) return got;
  pn_sock c = (pn_sock)got;
#endif
  pn_patience(c, PN_IDLE_MS);
  return pn_keep(c);
}
PN_FN pn_sock pn_borrow(int64_t id, void **tls) {
  pn_sock f = PN_NONE;
  *tls = NULL;
  PN_GUARD();
  for (int i = 0; id > 0 && i < PN_OPEN_MAX; i++) {
    if (pn_socks[i].id != id) continue;
    f = pn_socks[i].f;
    *tls = pn_socks[i].tls;
    if (*tls) pn_tls->hold(*tls);
  }
  PN_UNGUARD();
  return f;
}
PN_FN void pn_give_back(void *tls) {
  if (!tls) return;
  PN_GUARD();
  pn_tls->drop(tls);
  PN_UNGUARD();
}
PN_FN int pn_net_send(int64_t id, pn_str text) {
  void *tls;
  pn_sock f = pn_borrow(id, &tls);
  if (f == PN_NONE) return EBADF;
  int why = 0;
  const char *p = text.p;
  for (int64_t left = text.n; left > 0;) {
    int chunk = left > 65536 ? 65536 : (int)left;
    int64_t k = tls ? pn_tls->move(tls, NULL, p, chunk, false) : send(f, p, chunk, 0);
    if (k <= 0) {
      why = PN_SOCK_ERR && PN_SOCK_ERR != EINTR ? PN_SOCK_ERR : EIO;
      break;
    }
    p += k;
    left -= k;
  }
  pn_give_back(tls);
  return why;
}
PN_FN int pn_net_take(int64_t id, bool line, pn_str *out, bool *got) {
  void *tls;
  pn_sock f = pn_borrow(id, &tls);
  if (f == PN_NONE) return EBADF;
  pn_buf b = {0};
  int why = 0;
  bool done = false;
  while (!done && !why) {
    char t[4096];
    int64_t n = tls ? pn_tls->move(tls, t, NULL, (int)sizeof t, line) : recv(f, t, sizeof t, line ? MSG_PEEK : 0);
    if (n < 0) { why = PN_SOCK_ERR; if (why == EAGAIN) why = ETIMEDOUT; if (!why) why = ECONNRESET; break; }
    if (n == 0) break;
    if (line) {
      char *nl = memchr(t, '\n', (size_t)n);
      int64_t take = nl ? nl - t + 1 : n;
      if ((tls ? pn_tls->move(tls, t, NULL, (int)take, false) : recv(f, t, (int)take, 0)) != take) { why = EIO; break; }
      n = take;
      done = nl != NULL;
    }
    pn_add(&b, t, n);
    if (b.n > (line ? PN_LINE_MAX : PN_TAKE_MAX)) why = EMSGSIZE;
  }
  pn_give_back(tls);
  pn_str all = pn_done(&b);
  int64_t n = all.n;
  if (line && n && all.p[n - 1] == '\n') n--;
  if (line && n && all.p[n - 1] == '\r') n--;
  if (!why && !pn_valid((pn_str){all.p, n, NULL})) why = EILSEQ;
  *got = !why && all.n > 0;
  if (*got) *out = pn_outside(all.p, n);
  drop_str(&all);
  return why;
}
PN_FN int64_t pn_udp(pn_str host, int64_t port) {
  struct addrinfo *all;
  int why = pn_find_host(host, port, SOCK_DGRAM, &all);
  if (why) return -why;
  why = EADDRNOTAVAIL;
  for (struct addrinfo *a = all; a; a = a->ai_next) {
    pn_sock f = socket(a->ai_family, a->ai_socktype, a->ai_protocol);
    if (f == PN_NONE) { why = PN_SOCK_ERR; continue; }
    if (!bind(f, a->ai_addr, (socklen_t)a->ai_addrlen)) {
      freeaddrinfo(all);
      return pn_keep(f);
    }
    why = PN_SOCK_ERR;
    PN_SHUT(f);
  }
  freeaddrinfo(all);
  return -why;
}
PN_FN int pn_send_to(int64_t id, pn_str host, int64_t port, pn_str text) {
  pn_sock f = pn_held(id);
  if (f == PN_NONE) return EBADF;
  struct addrinfo *all;
  int why = pn_find_host(host, port, SOCK_DGRAM, &all);
  if (why) return why;
  struct sockaddr_storage local;
  socklen_t local_n = sizeof local;
  int family = getsockname(f, (struct sockaddr *)&local, &local_n) == 0 ? local.ss_family : AF_UNSPEC;
  struct addrinfo *pick = all;
  if (family != AF_UNSPEC) {
    for (struct addrinfo *a = all; a; a = a->ai_next) {
      if (a->ai_family == family) { pick = a; break; }
    }
  }
  if (sendto(f, text.p, (int)text.n, 0, pick->ai_addr, (socklen_t)pick->ai_addrlen) < 0) why = PN_SOCK_ERR;
  freeaddrinfo(all);
  return why;
}
PN_FN int pn_receive_from(int64_t id, int64_t wait, pn_str out[3], bool *got) {
  pn_sock f = pn_held(id);
  *got = false;
  if (f == PN_NONE) return EBADF;
  struct pollfd p = {f, POLLIN, 0};
  int ready = PN_POLL(&p, 1, wait < 0 ? -1 : wait > 3600000 ? 3600000 : (int)wait);
  if (ready == 0) return 0;
  if (ready < 0) return PN_SOCK_ERR;
  struct sockaddr_storage from;
  socklen_t size = sizeof from;
  char *t = pn_alloc(65536), where[64] = {0};
  int64_t n = recvfrom(f, t, 65536, 0, (struct sockaddr *)&from, &size);
  int why = n < 0 ? PN_SOCK_ERR : pn_valid((pn_str){t, n, NULL}) ? 0 : EILSEQ;
  if (!why) {
    if (from.ss_family == AF_INET) {
      inet_ntop(AF_INET, &((struct sockaddr_in *)&from)->sin_addr, where, sizeof where);
    } else if (from.ss_family == AF_INET6) {
      inet_ntop(AF_INET6, &((struct sockaddr_in6 *)&from)->sin6_addr, where, sizeof where);
    }
    out[0] = pn_outside(t, n);
    out[1] = pn_outside(where, (int64_t)strlen(where));
    char number[8];
    int digits = snprintf(number, sizeof number, "%d", (int)pn_addr_port(&from));
    out[2] = pn_outside(number, digits);
    *got = true;
  }
  free(t);
  return why;
}
PN_FN int pn_hex(char c) { return c >= '0' && c <= '9' ? c - '0' : (c | 32) >= 'a' && (c | 32) <= 'f' ? (c | 32) - 'a' + 10 : -1; }
PN_FN pn_str pn_url_decode(pn_str s, bool plus) {
  char *p = pn_alloc((size_t)s.n);
  int64_t n = 0;
  for (int64_t i = 0; i < s.n; i++) {
    if (s.p[i] == '%' && i + 2 < s.n && pn_hex(s.p[i + 1]) >= 0 && pn_hex(s.p[i + 2]) >= 0) { p[n++] = (char)(pn_hex(s.p[i + 1]) * 16 + pn_hex(s.p[i + 2])); i += 2; }
    else p[n++] = plus && s.p[i] == '+' ? ' ' : s.p[i];
  }
  pn_str r = pn_outside(p, n);
  free(p);
  return r;
}
PN_FN pn_str pn_quote(pn_str s) {
  pn_buf b = {0};
  PN_ADDS(&b, "\"");
  for (int64_t i = 0, k = 0; i < s.n; i = k) {
    while (k < s.n && (unsigned char)s.p[k] >= 32 && s.p[k] != '"' && s.p[k] != '\\') k++;
    pn_add(&b, s.p + i, k - i);
    if (k < s.n) { char t[8]; pn_add(&b, t, snprintf(t, sizeof t, s.p[k] == '"' || s.p[k] == '\\' ? "\\%c" : "\\u%04x", s.p[k])); k++; }
  }
  PN_ADDS(&b, "\"");
  return pn_done(&b);
}
PN_FN pn_str pn_from_code(int64_t c) {
  char t[4];
  if (c < 0 || c > 0x10FFFF || (c >= 0xD800 && c < 0xE000)) c = 0xFFFD;
  int n = c < 0x80 ? 1 : c < 0x800 ? 2 : c < 0x10000 ? 3 : 4;
  for (int i = n - 1; i > 0; i--) { t[i] = (char)(0x80 | (c & 63)); c >>= 6; }
  t[0] = (char)(n == 1 ? c : (0xF00 >> n & 0xFF) | c);
  return pn_outside(t, n);
}

typedef struct { int64_t *p; int64_t n, cap; } pn_i64s;
typedef struct { int fd; int events; int64_t tag; } pn_ev_slot;
typedef struct { int backend; pn_ev_slot *s; int64_t n, cap; } pn_ev_loop;

PN_FN void pn_i64s_push(pn_i64s *l, int64_t v) {
  if (l->n == l->cap) l->p = pn_grow(l->p, &l->cap, sizeof(int64_t));
  l->p[l->n++] = v;
}

#ifdef _WIN32
PN_FN int64_t pn_ev_create(void) { return -1; }
PN_FN int64_t pn_ev_add(int64_t loop_fd, int64_t fd, int64_t events, int64_t tag) {
  (void)loop_fd; (void)fd; (void)events; (void)tag; return -1;
}
PN_FN int64_t pn_ev_del(int64_t loop_fd, int64_t fd) { (void)loop_fd; (void)fd; return -1; }
PN_FN pn_i64s pn_ev_wait(int64_t loop_fd, int64_t timeout_ms) {
  (void)loop_fd; (void)timeout_ms; pn_i64s l = {0}; return l;
}
PN_FN void pn_ev_close(int64_t loop_fd) { (void)loop_fd; }
PN_FN pn_i64s pn_pipe_pair(void) { pn_i64s l = {0}; pn_i64s_push(&l, -1); return l; }
PN_FN int64_t pn_fd_write_u8(int64_t fd, uint8_t b) { (void)fd; (void)b; return -1; }
PN_FN int64_t pn_fd_read_u8(int64_t fd) { (void)fd; return -1; }
#else
PN_FN pn_ev_loop *pn_ev_get(int64_t id) {
  if (id <= 0) return NULL;
  return (pn_ev_loop *)(uintptr_t)id;
}
PN_FN int64_t pn_ev_find(pn_ev_loop *L, int fd) {
  int64_t i;
  for (i = 0; i < L->n; i++) if (L->s[i].fd == fd) return i;
  return -1;
}
PN_FN pn_i64s pn_ev_wait_poll(pn_ev_loop *L, int64_t timeout_ms) {
  pn_i64s out = {0};
  struct pollfd *p;
  int64_t i;
  int ms, r;
  if (L->n == 0) return out;
  p = pn_alloc(sizeof(*p) * (size_t)L->n);
  for (i = 0; i < L->n; i++) {
    p[i].fd = L->s[i].fd;
    p[i].events = 0;
    p[i].revents = 0;
    if (L->s[i].events & 1) p[i].events = (short)(p[i].events | POLLIN);
    if (L->s[i].events & 2) p[i].events = (short)(p[i].events | POLLOUT);
  }
  ms = timeout_ms < 0 ? -1 : timeout_ms > 3600000 ? 3600000 : (int)timeout_ms;
  do { r = poll(p, (nfds_t)L->n, ms); } while (r < 0 && errno == EINTR);
  if (r > 0) {
    for (i = 0; i < L->n; i++) {
      if ((L->s[i].events & 1) && (p[i].revents & (POLLIN | POLLHUP | POLLERR))) {
        pn_i64s_push(&out, L->s[i].tag);
        pn_i64s_push(&out, 1);
      }
      if ((L->s[i].events & 2) && (p[i].revents & POLLOUT)) {
        pn_i64s_push(&out, L->s[i].tag);
        pn_i64s_push(&out, 2);
      }
    }
  }
  pn_free(p);
  return out;
}
#if defined(__APPLE__) || defined(__FreeBSD__)
PN_FN int pn_ev_sync(pn_ev_loop *L, int fd, int events, int64_t tag) {
  struct kevent ch[2];
  int n = 0, r;
  if (events & 1) {
    memset(&ch[n], 0, sizeof ch[n]);
    EV_SET(&ch[n], (uintptr_t)fd, EVFILT_READ, EV_ADD, 0, 0, (void *)(intptr_t)tag);
    n++;
  }
  if (events & 2) {
    memset(&ch[n], 0, sizeof ch[n]);
    EV_SET(&ch[n], (uintptr_t)fd, EVFILT_WRITE, EV_ADD, 0, 0, (void *)(intptr_t)tag);
    n++;
  }
  if (n == 0) return -EINVAL;
  do { r = kevent(L->backend, ch, n, NULL, 0, NULL); } while (r < 0 && errno == EINTR);
  return r < 0 ? -errno : 0;
}
PN_FN int pn_ev_kernel_del(pn_ev_loop *L, int fd) {
  struct kevent ch, out;
  struct timespec z = {0, 0};
  int r;
  memset(&ch, 0, sizeof ch);
  EV_SET(&ch, (uintptr_t)fd, EVFILT_READ, EV_DELETE, 0, 0, 0);
  do { r = kevent(L->backend, &ch, 1, &out, 1, &z); } while (r < 0 && errno == EINTR);
  memset(&ch, 0, sizeof ch);
  EV_SET(&ch, (uintptr_t)fd, EVFILT_WRITE, EV_DELETE, 0, 0, 0);
  do { r = kevent(L->backend, &ch, 1, &out, 1, &z); } while (r < 0 && errno == EINTR);
  (void)r;
  return 0;
}
#elif defined(__linux__)
PN_FN int pn_ev_sync(pn_ev_loop *L, int fd, int events, int64_t tag, int is_new) {
  struct epoll_event ev;
  int op, r;
  memset(&ev, 0, sizeof ev);
  if (events & 1) ev.events |= EPOLLIN;
  if (events & 2) ev.events |= EPOLLOUT;
  ev.data.u64 = (uint64_t)fd;
  (void)tag;
  op = is_new ? EPOLL_CTL_ADD : EPOLL_CTL_MOD;
  r = epoll_ctl(L->backend, op, fd, &ev);
  return r < 0 ? -errno : 0;
}
PN_FN int pn_ev_kernel_del(pn_ev_loop *L, int fd) {
  int r = epoll_ctl(L->backend, EPOLL_CTL_DEL, fd, NULL);
  if (r < 0 && errno != ENOENT) return -errno;
  return 0;
}
#else
PN_FN int pn_ev_sync(pn_ev_loop *L, int fd, int events, int64_t tag) {
  (void)L; (void)fd; (void)events; (void)tag; return 0;
}
PN_FN int pn_ev_kernel_del(pn_ev_loop *L, int fd) { (void)L; (void)fd; return 0; }
#endif
PN_FN int64_t pn_ev_create(void) {
  pn_ev_loop *L = pn_alloc(sizeof *L);
  int fl;
  memset(L, 0, sizeof *L);
  L->backend = -1;
#if defined(__APPLE__) || defined(__FreeBSD__)
  L->backend = kqueue();
#elif defined(__linux__)
  L->backend = epoll_create1(EPOLL_CLOEXEC);
#endif
#if defined(__APPLE__) || defined(__FreeBSD__) || defined(__linux__)
  if (L->backend < 0) {
    int e = errno;
    pn_free(L);
    return -e;
  }
  fl = fcntl(L->backend, F_GETFD);
  if (fl >= 0) fcntl(L->backend, F_SETFD, fl | FD_CLOEXEC);
#else
  (void)fl;
#endif
  return (int64_t)(uintptr_t)L;
}
PN_FN int64_t pn_ev_add(int64_t loop_fd, int64_t fd, int64_t events, int64_t tag) {
  pn_ev_loop *L = pn_ev_get(loop_fd);
  int ev, rc, is_new;
  int64_t i;
  if (!L || fd < 0) return -EBADF;
  ev = (int)events;
  if ((ev & 3) == 0) return -EINVAL;
  i = pn_ev_find(L, (int)fd);
  is_new = i < 0;
  if (is_new) {
    if (L->n == L->cap) L->s = pn_grow(L->s, &L->cap, sizeof *L->s);
    i = L->n++;
    L->s[i].fd = (int)fd;
    L->s[i].events = 0;
  }
  L->s[i].events |= ev;
  L->s[i].tag = tag;
#if defined(__linux__)
  rc = pn_ev_sync(L, L->s[i].fd, L->s[i].events, tag, is_new);
#else
  (void)is_new;
  rc = pn_ev_sync(L, L->s[i].fd, L->s[i].events, tag);
#endif
  if (rc < 0 && is_new) L->n--;
  return rc;
}
PN_FN int64_t pn_ev_del(int64_t loop_fd, int64_t fd) {
  pn_ev_loop *L = pn_ev_get(loop_fd);
  int64_t i;
  int rc;
  if (!L || fd < 0) return -EBADF;
  i = pn_ev_find(L, (int)fd);
  if (i < 0) return -ENOENT;
  rc = pn_ev_kernel_del(L, (int)fd);
  L->s[i] = L->s[L->n - 1];
  L->n--;
  return rc < 0 ? rc : 0;
}
PN_FN pn_i64s pn_ev_wait(int64_t loop_fd, int64_t timeout_ms) {
  pn_i64s out = {0};
  pn_ev_loop *L = pn_ev_get(loop_fd);
  if (!L) return out;
#if defined(__APPLE__) || defined(__FreeBSD__)
  {
    struct kevent ev[32];
    struct timespec ts, *tp = NULL;
    int r, i;
    if (timeout_ms >= 0) {
      ts.tv_sec = (time_t)(timeout_ms / 1000);
      ts.tv_nsec = (long)((timeout_ms % 1000) * 1000000L);
      tp = &ts;
    }
    do { r = kevent(L->backend, NULL, 0, ev, 32, tp); } while (r < 0 && errno == EINTR);
    if (r <= 0) return out;
    for (i = 0; i < r; i++) {
      int kind = ev[i].filter == EVFILT_READ ? 1 : ev[i].filter == EVFILT_WRITE ? 2 : 0;
      int64_t at, tag;
      if ((ev[i].flags & EV_ERROR) || !kind) continue;
      at = pn_ev_find(L, (int)ev[i].ident);
      tag = at >= 0 ? L->s[at].tag : (int64_t)(intptr_t)ev[i].udata;
      pn_i64s_push(&out, tag);
      pn_i64s_push(&out, kind);
    }
  }
#elif defined(__linux__)
  {
    struct epoll_event ev[32];
    int r, i, ms;
    ms = timeout_ms < 0 ? -1 : timeout_ms > 3600000 ? 3600000 : (int)timeout_ms;
    do { r = epoll_wait(L->backend, ev, 32, ms); } while (r < 0 && errno == EINTR);
    if (r <= 0) return out;
    for (i = 0; i < r; i++) {
      int fd = (int)ev[i].data.u64;
      int64_t at = pn_ev_find(L, fd);
      uint32_t got;
      if (at < 0) continue;
      got = ev[i].events;
      if ((L->s[at].events & 1) && (got & (EPOLLIN | EPOLLHUP | EPOLLERR))) {
        pn_i64s_push(&out, L->s[at].tag);
        pn_i64s_push(&out, 1);
      }
      if ((L->s[at].events & 2) && (got & EPOLLOUT)) {
        pn_i64s_push(&out, L->s[at].tag);
        pn_i64s_push(&out, 2);
      }
    }
  }
#else
  return pn_ev_wait_poll(L, timeout_ms);
#endif
  return out;
}
PN_FN void pn_ev_close(int64_t loop_fd) {
  pn_ev_loop *L = pn_ev_get(loop_fd);
  if (!L) return;
  if (L->backend >= 0) close(L->backend);
  pn_free(L->s);
  pn_free(L);
}
PN_FN pn_i64s pn_pipe_pair(void) {
  pn_i64s l = {0};
  int fds[2], i; (void)i;
#if defined(__linux__)
  if (pipe2(fds, O_NONBLOCK | O_CLOEXEC) != 0) {
    pn_i64s_push(&l, -errno);
    return l;
  }
#else
  if (pipe(fds) != 0) {
    pn_i64s_push(&l, -errno);
    return l;
  }
  for (i = 0; i < 2; i++) {
    int fl = fcntl(fds[i], F_GETFL);
    int fdfl = fcntl(fds[i], F_GETFD);
    if (fl >= 0) fcntl(fds[i], F_SETFL, fl | O_NONBLOCK);
    if (fdfl >= 0) fcntl(fds[i], F_SETFD, fdfl | FD_CLOEXEC);
  }
#endif
  pn_i64s_push(&l, fds[0]);
  pn_i64s_push(&l, fds[1]);
  return l;
}
PN_FN int64_t pn_fd_write_u8(int64_t fd, uint8_t b) {
  unsigned char c = b;
  for (;;) {
    ssize_t n = write((int)fd, &c, 1);
    if (n < 0 && errno == EINTR) continue;
    if (n < 0) return -(int64_t)errno;
    return (int64_t)n;
  }
}
PN_FN int64_t pn_fd_read_u8(int64_t fd) {
  unsigned char c = 0;
  for (;;) {
    ssize_t n = read((int)fd, &c, 1);
    if (n < 0 && errno == EINTR) continue;
    if (n < 0) return -(int64_t)errno;
    if (n == 0) return -1;
    return (int64_t)c;
  }
}
#endif


#if defined(__ARM_NEON) || defined(__aarch64__)
#include <arm_neon.h>
#elif defined(__AVX2__)
#include <immintrin.h>
#elif defined(__SSE2__)
#include <emmintrin.h>
#endif
typedef struct { double *p; int64_t n, cap; } pn_f64s;
typedef struct { uint8_t *p; int64_t n, cap; } pn_u8s;
PN_FN pn_str pn_simd_isa(void) {
#if defined(__ARM_NEON) || defined(__aarch64__)
  return PN_S("arm64-neon");
#elif defined(__AVX2__)
  return PN_S("x86_64-avx2");
#elif defined(__SSE2__)
  return PN_S("x86_64-sse2");
#else
  return PN_S("scalar");
#endif
}
PN_FN double pn_simd_dot_f64(const double *a, int64_t an, const double *b, int64_t bn) {
  int64_t n = an < bn ? an : bn;
  int64_t i = 0;
  double acc = 0.0;
#if defined(__ARM_NEON) || defined(__aarch64__)
  float64x2_t v = vdupq_n_f64(0.0);
  for (; i + 2 <= n; i += 2) { v = vmlaq_f64(v, vld1q_f64(a + i), vld1q_f64(b + i)); }
  acc = vgetq_lane_f64(v, 0) + vgetq_lane_f64(v, 1);
#elif defined(__AVX2__)
  __m256d v = _mm256_setzero_pd();
  for (; i + 4 <= n; i += 4) { v = _mm256_add_pd(v, _mm256_mul_pd(_mm256_loadu_pd(a + i), _mm256_loadu_pd(b + i))); }
  double tmp[4]; _mm256_storeu_pd(tmp, v); acc = tmp[0] + tmp[1] + tmp[2] + tmp[3];
#elif defined(__SSE2__)
  __m128d v = _mm_setzero_pd();
  for (; i + 2 <= n; i += 2) { v = _mm_add_pd(v, _mm_mul_pd(_mm_loadu_pd(a + i), _mm_loadu_pd(b + i))); }
  double tmp[2]; _mm_storeu_pd(tmp, v); acc = tmp[0] + tmp[1];
#endif
  for (; i < n; i++) acc += a[i] * b[i];
  return acc;
}
PN_FN pn_f64s pn_simd_add_f64(const double *a, int64_t an, const double *b, int64_t bn) {
  int64_t n = an < bn ? an : bn;
  pn_f64s out = {0, 0, 0};
  if (n <= 0) return out;
  out.p = (double *)pn_alloc((size_t)n * sizeof(double)); out.n = n; out.cap = n;
  int64_t i = 0;
#if defined(__ARM_NEON) || defined(__aarch64__)
  for (; i + 2 <= n; i += 2) { vst1q_f64(out.p + i, vaddq_f64(vld1q_f64(a + i), vld1q_f64(b + i))); }
#elif defined(__AVX2__)
  for (; i + 4 <= n; i += 4) { _mm256_storeu_pd(out.p + i, _mm256_add_pd(_mm256_loadu_pd(a + i), _mm256_loadu_pd(b + i))); }
#elif defined(__SSE2__)
  for (; i + 2 <= n; i += 2) { _mm_storeu_pd(out.p + i, _mm_add_pd(_mm_loadu_pd(a + i), _mm_loadu_pd(b + i))); }
#endif
  for (; i < n; i++) out.p[i] = a[i] + b[i];
  return out;
}
PN_FN pn_f64s pn_simd_mul_f64(const double *a, int64_t an, const double *b, int64_t bn) {
  int64_t n = an < bn ? an : bn;
  pn_f64s out = {0, 0, 0};
  if (n <= 0) return out;
  out.p = (double *)pn_alloc((size_t)n * sizeof(double)); out.n = n; out.cap = n;
  int64_t i = 0;
#if defined(__ARM_NEON) || defined(__aarch64__)
  for (; i + 2 <= n; i += 2) { vst1q_f64(out.p + i, vmulq_f64(vld1q_f64(a + i), vld1q_f64(b + i))); }
#elif defined(__AVX2__)
  for (; i + 4 <= n; i += 4) { _mm256_storeu_pd(out.p + i, _mm256_mul_pd(_mm256_loadu_pd(a + i), _mm256_loadu_pd(b + i))); }
#elif defined(__SSE2__)
  for (; i + 2 <= n; i += 2) { _mm_storeu_pd(out.p + i, _mm_mul_pd(_mm_loadu_pd(a + i), _mm_loadu_pd(b + i))); }
#endif
  for (; i < n; i++) out.p[i] = a[i] * b[i];
  return out;
}
PN_FN pn_f64s pn_simd_axpy_f64(double alpha, const double *x, int64_t xn, const double *y, int64_t yn) {
  int64_t n = xn < yn ? xn : yn;
  pn_f64s out = {0, 0, 0};
  if (n <= 0) return out;
  out.p = (double *)pn_alloc((size_t)n * sizeof(double)); out.n = n; out.cap = n;
  int64_t i = 0;
#if defined(__ARM_NEON) || defined(__aarch64__)
  float64x2_t va = vdupq_n_f64(alpha);
  for (; i + 2 <= n; i += 2) { vst1q_f64(out.p + i, vmlaq_f64(vld1q_f64(y + i), va, vld1q_f64(x + i))); }
#elif defined(__AVX2__)
  __m256d va = _mm256_set1_pd(alpha);
  for (; i + 4 <= n; i += 4) { _mm256_storeu_pd(out.p + i, _mm256_add_pd(_mm256_mul_pd(va, _mm256_loadu_pd(x + i)), _mm256_loadu_pd(y + i))); }
#elif defined(__SSE2__)
  __m128d va = _mm_set1_pd(alpha);
  for (; i + 2 <= n; i += 2) { _mm_storeu_pd(out.p + i, _mm_add_pd(_mm_mul_pd(va, _mm_loadu_pd(x + i)), _mm_loadu_pd(y + i))); }
#endif
  for (; i < n; i++) out.p[i] = alpha * x[i] + y[i];
  return out;
}
PN_FN pn_u8s pn_simd_xor_bytes(const uint8_t *a, int64_t an, const uint8_t *b, int64_t bn) {
  int64_t n = an < bn ? an : bn;
  pn_u8s out = {0, 0, 0};
  if (n <= 0) return out;
  out.p = (uint8_t *)pn_alloc((size_t)n); out.n = n; out.cap = n;
  int64_t i = 0;
#if defined(__ARM_NEON) || defined(__aarch64__)
  for (; i + 16 <= n; i += 16) { vst1q_u8(out.p + i, veorq_u8(vld1q_u8(a + i), vld1q_u8(b + i))); }
#elif defined(__AVX2__)
  for (; i + 32 <= n; i += 32) { __m256i va = _mm256_loadu_si256((const __m256i *)(a + i)); __m256i vb = _mm256_loadu_si256((const __m256i *)(b + i)); _mm256_storeu_si256((__m256i *)(out.p + i), _mm256_xor_si256(va, vb)); }
#elif defined(__SSE2__)
  for (; i + 16 <= n; i += 16) { __m128i va = _mm_loadu_si128((const __m128i *)(a + i)); __m128i vb = _mm_loadu_si128((const __m128i *)(b + i)); _mm_storeu_si128((__m128i *)(out.p + i), _mm_xor_si128(va, vb)); }
#endif
  for (; i < n; i++) out.p[i] = a[i] ^ b[i];
  return out;
}

#ifdef __APPLE__
#include <dlfcn.h>
typedef struct { size_t width, height, depth; } pn_mtl_size;
static struct {
  bool tried, ready;
  void *objc, *fnd, *mtl, *dev, *queue, *pso, *msg;
  void *(*get_class)(const char *);
  void *(*sel_reg)(const char *);
  void *(*pool_push)(void);
  void (*pool_pop)(void *);
  size_t max_tg;
  char name[256];
} pn_metal;
PN_FN bool pn_metal_sym(void *lib, const char *name, void *slot) {
  void *f = dlsym(lib, name);
  memcpy(slot, &f, sizeof f);
  return f != NULL;
}
PN_FN void pn_metal_init(void) {
  if (pn_metal.tried) return;
  pn_metal.tried = true;
  snprintf(pn_metal.name, sizeof pn_metal.name, "CPU fallback");
  pn_metal.objc = dlopen("/usr/lib/libobjc.A.dylib", RTLD_LAZY);
  pn_metal.fnd = dlopen("/System/Library/Frameworks/Foundation.framework/Foundation", RTLD_LAZY);
  pn_metal.mtl = dlopen("/System/Library/Frameworks/Metal.framework/Metal", RTLD_LAZY);
  if (!pn_metal.objc || !pn_metal.fnd || !pn_metal.mtl) return;
  void *(*mtl_default)(void) = NULL;
  if (!pn_metal_sym(pn_metal.objc, "objc_getClass", &pn_metal.get_class)
    || !pn_metal_sym(pn_metal.objc, "sel_registerName", &pn_metal.sel_reg)
    || !pn_metal_sym(pn_metal.objc, "objc_msgSend", &pn_metal.msg)
    || !pn_metal_sym(pn_metal.mtl, "MTLCreateSystemDefaultDevice", &mtl_default)) return;
  pn_metal_sym(pn_metal.objc, "objc_autoreleasePoolPush", &pn_metal.pool_push);
  pn_metal_sym(pn_metal.objc, "objc_autoreleasePoolPop", &pn_metal.pool_pop);
  void *pool = pn_metal.pool_push ? pn_metal.pool_push() : NULL;
  void *dev = mtl_default();
  if (!dev) {
    if (pn_metal.pool_pop && pool) pn_metal.pool_pop(pool);
    return;
  }
  void *(*send0)(void *, void *) = NULL;
  void *(*send1)(void *, void *, void *) = NULL;
  void *(*send_cstr)(void *, void *, const char *) = NULL;
  void *(*send_lib)(void *, void *, void *, void *, void **) = NULL;
  void *(*send_pso)(void *, void *, void *, void **) = NULL;
  size_t (*send_sz)(void *, void *) = NULL;
  const char *(*send_utf8)(void *, void *) = NULL;
  memcpy(&send0, &pn_metal.msg, sizeof send0);
  memcpy(&send1, &pn_metal.msg, sizeof send1);
  memcpy(&send_cstr, &pn_metal.msg, sizeof send_cstr);
  memcpy(&send_lib, &pn_metal.msg, sizeof send_lib);
  memcpy(&send_pso, &pn_metal.msg, sizeof send_pso);
  memcpy(&send_sz, &pn_metal.msg, sizeof send_sz);
  memcpy(&send_utf8, &pn_metal.msg, sizeof send_utf8);
  void *ns_name = send0(dev, pn_metal.sel_reg("name"));
  const char *cname = ns_name ? send_utf8(ns_name, pn_metal.sel_reg("UTF8String")) : NULL;
  if (cname && cname[0]) snprintf(pn_metal.name, sizeof pn_metal.name, "%s", cname);
  const char *src =
    "#include <metal_stdlib>\n"
    "using namespace metal;\n"
    "kernel void pn_matmul_f32(device const float *A [[buffer(0)]], device const float *B [[buffer(1)]], "
    "device float *C [[buffer(2)]], constant uint *dims [[buffer(3)]], uint2 gid [[thread_position_in_grid]]) {\n"
    "  uint M = dims[0], K = dims[1], N = dims[2];\n"
    "  if (gid.x >= N || gid.y >= M) return;\n"
    "  float s = 0.0f;\n"
    "  uint r = gid.y * K;\n"
    "  for (uint p = 0; p < K; p++) s += A[r + p] * B[p * N + gid.x];\n"
    "  C[gid.y * N + gid.x] = s;\n"
    "}\n";
  void *ns_str_cls = pn_metal.get_class("NSString");
  void *s_utf8 = pn_metal.sel_reg("stringWithUTF8String:");
  void *ns_src = ns_str_cls ? send_cstr(ns_str_cls, s_utf8, src) : NULL;
  void *ns_fn = ns_str_cls ? send_cstr(ns_str_cls, s_utf8, "pn_matmul_f32") : NULL;
  void *err = NULL;
  void *lib = ns_src ? send_lib(dev, pn_metal.sel_reg("newLibraryWithSource:options:error:"), ns_src, NULL, &err) : NULL;
  void *fn = (lib && ns_fn) ? send1(lib, pn_metal.sel_reg("newFunctionWithName:"), ns_fn) : NULL;
  void *pso = fn ? send_pso(dev, pn_metal.sel_reg("newComputePipelineStateWithFunction:error:"), fn, &err) : NULL;
  void *queue = pso ? send0(dev, pn_metal.sel_reg("newCommandQueue")) : NULL;
  void *s_rel = pn_metal.sel_reg("release");
  if (fn) send0(fn, s_rel);
  if (lib) send0(lib, s_rel);
  if (queue && pso) {
    size_t max_tg = send_sz(pso, pn_metal.sel_reg("maxTotalThreadsPerThreadgroup"));
    pn_metal.dev = dev;
    pn_metal.queue = queue;
    pn_metal.pso = pso;
    pn_metal.max_tg = max_tg ? max_tg : 256;
    pn_metal.ready = true;
  } else {
    if (pso) send0(pso, s_rel);
    send0(dev, s_rel);
  }
  if (pn_metal.pool_pop && pool) pn_metal.pool_pop(pool);
}
PN_FN bool pn_metal_available(void) {
  PN_GUARD();
  pn_metal_init();
  bool ok = pn_metal.ready;
  PN_UNGUARD();
  return ok;
}
PN_FN pn_str pn_metal_device_name(void) {
  PN_GUARD();
  pn_metal_init();
  pn_str s = pn_metal.ready ? pn_outside(pn_metal.name, (int64_t)strlen(pn_metal.name)) : PN_S("CPU fallback");
  PN_UNGUARD();
  return s;
}
PN_FN bool pn_metal_matmul(const double *a, const double *b, int64_t m, int64_t k, int64_t n, double *out) {
  if (!a || !b || !out || m <= 0 || k <= 0 || n <= 0) return false;
  if (m > 0x7FFFFFFFLL || k > 0x7FFFFFFFLL || n > 0x7FFFFFFFLL) return false;
  if (!pn_metal_available()) return false;
  int64_t mk = m * k, kn = k * n, mn = m * n;
  size_t sz_a = pn_size(mk, sizeof(float)), sz_b = pn_size(kn, sizeof(float)), sz_c = pn_size(mn, sizeof(float));
  PN_GUARD();
  void *pool = pn_metal.pool_push ? pn_metal.pool_push() : NULL;
  void *(*send0)(void *, void *) = NULL;
  void (*send_void1)(void *, void *, void *) = NULL;
  void (*send_void0)(void *, void *) = NULL;
  void *(*new_buf)(void *, void *, size_t, unsigned long) = NULL;
  void (*set_buf)(void *, void *, void *, size_t, size_t) = NULL;
  void (*dispatch)(void *, void *, pn_mtl_size, pn_mtl_size) = NULL;
  unsigned long (*get_status)(void *, void *) = NULL;
  memcpy(&send0, &pn_metal.msg, sizeof send0);
  memcpy(&send_void1, &pn_metal.msg, sizeof send_void1);
  memcpy(&send_void0, &pn_metal.msg, sizeof send_void0);
  memcpy(&new_buf, &pn_metal.msg, sizeof new_buf);
  memcpy(&set_buf, &pn_metal.msg, sizeof set_buf);
  memcpy(&dispatch, &pn_metal.msg, sizeof dispatch);
  memcpy(&get_status, &pn_metal.msg, sizeof get_status);
  void *s_new_buf = pn_metal.sel_reg("newBufferWithLength:options:");
  void *s_contents = pn_metal.sel_reg("contents");
  void *s_rel = pn_metal.sel_reg("release");
  void *buf_a = new_buf(pn_metal.dev, s_new_buf, sz_a, 0);
  void *buf_b = buf_a ? new_buf(pn_metal.dev, s_new_buf, sz_b, 0) : NULL;
  void *buf_c = buf_b ? new_buf(pn_metal.dev, s_new_buf, sz_c, 0) : NULL;
  void *buf_d = buf_c ? new_buf(pn_metal.dev, s_new_buf, 16, 0) : NULL;
  bool ok = false;
  if (buf_a && buf_b && buf_c && buf_d) {
    float *fa = (float *)send0(buf_a, s_contents);
    float *fb = (float *)send0(buf_b, s_contents);
    uint32_t *fd = (uint32_t *)send0(buf_d, s_contents);
    for (int64_t i = 0; i < mk; i++) fa[i] = (float)a[i];
    for (int64_t i = 0; i < kn; i++) fb[i] = (float)b[i];
    fd[0] = (uint32_t)m;
    fd[1] = (uint32_t)k;
    fd[2] = (uint32_t)n;
    fd[3] = 0;
    void *cb = send0(pn_metal.queue, pn_metal.sel_reg("commandBuffer"));
    void *enc = cb ? send0(cb, pn_metal.sel_reg("computeCommandEncoder")) : NULL;
    if (enc) {
      send_void1(enc, pn_metal.sel_reg("setComputePipelineState:"), pn_metal.pso);
      void *s_set_buf = pn_metal.sel_reg("setBuffer:offset:atIndex:");
      set_buf(enc, s_set_buf, buf_a, 0, 0);
      set_buf(enc, s_set_buf, buf_b, 0, 1);
      set_buf(enc, s_set_buf, buf_c, 0, 2);
      set_buf(enc, s_set_buf, buf_d, 0, 3);
      size_t tw = pn_metal.max_tg >= 256 ? 16 : 8;
      size_t th = pn_metal.max_tg >= 256 ? 16 : 8;
      pn_mtl_size groups = {((size_t)n + tw - 1) / tw, ((size_t)m + th - 1) / th, 1};
      pn_mtl_size tg = {tw, th, 1};
      dispatch(enc, pn_metal.sel_reg("dispatchThreadgroups:threadsPerThreadgroup:"), groups, tg);
      send_void0(enc, pn_metal.sel_reg("endEncoding"));
      send_void0(cb, pn_metal.sel_reg("commit"));
      send_void0(cb, pn_metal.sel_reg("waitUntilCompleted"));
      if (get_status(cb, pn_metal.sel_reg("status")) == 4) {
        float *fc = (float *)send0(buf_c, s_contents);
        for (int64_t i = 0; i < mn; i++) out[i] = (double)fc[i];
        ok = true;
      }
    }
  }
  if (buf_d) send_void0(buf_d, s_rel);
  if (buf_c) send_void0(buf_c, s_rel);
  if (buf_b) send_void0(buf_b, s_rel);
  if (buf_a) send_void0(buf_a, s_rel);
  if (pn_metal.pool_pop && pool) pn_metal.pool_pop(pool);
  PN_UNGUARD();
  return ok;
}
#else
PN_FN bool pn_metal_available(void) { return false; }
PN_FN pn_str pn_metal_device_name(void) { return PN_S("CPU fallback"); }
PN_FN bool pn_metal_matmul(const double *a, const double *b, int64_t m, int64_t k, int64_t n, double *out) {
  (void)a; (void)b; (void)m; (void)k; (void)n; (void)out;
  return false;
}
#endif

static int pn_passed, pn_failed;
PN_FN void pn_run_test(const char *name, void (*f)(void)) {
  pn_testing = true;
  if (setjmp(pn_test_jump) == 0) { f(); pn_passed++; printf("  ok    %s\n", name); }
  else { pn_showing.n = 0; pn_failed++; printf("  FAIL  %s\n      %s\n", name, pn_test_msg); }
  pn_testing = false;
}
