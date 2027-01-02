#define PN_STACK (4 << 20)
#ifdef _WIN32
typedef HANDLE pn_thread;
typedef CONDITION_VARIABLE pn_cond;
#define pn_cond_init(c) InitializeConditionVariable(c)
#define pn_cond_wait(c, m) SleepConditionVariableSRW(c, m, INFINITE, 0)
#define pn_cond_wake(c) WakeAllConditionVariable(c)
#define pn_cond_end(c) ((void)(c))
#else
typedef pthread_t pn_thread;
typedef pthread_cond_t pn_cond;
#define pn_cond_init(c) pthread_cond_init(c, NULL)
#define pn_cond_wait(c, m) pthread_cond_wait(c, m)
#define pn_cond_wake(c) pthread_cond_broadcast(c)
#define pn_cond_end(c) pthread_cond_destroy(c)
#endif

typedef struct pn_task pn_task;
typedef struct pn_scope pn_scope;
typedef struct pn_chan pn_chan;
typedef struct pn_waiter {
  pn_chan *chan;
  struct pn_waiter *prev, *next;
} pn_waiter;

struct pn_task {
  int64_t rc;
  bool done;
  bool failed;
  pn_lock lock;
  pn_cond ended;
  pn_thread thread;
  pn_scope *scope;
  void *out;
  void (*run)(pn_task *);
  void (*drop)(pn_task *);
};
struct pn_scope {
  pn_task **t;
  int64_t n, cap;
  bool cancelled;
  pn_scope *parent;
  pn_scope *saved;
  pn_scope *first_child, *prev_sib, *next_sib;
  pn_waiter *waiters;
};
struct pn_chan {
  int64_t rc;
  pn_lock lock;
  pn_cond room, ready;
  int64_t cap, first, n;
  size_t each;
  bool closed;
  char *items;
};

static pn_lock pn_cancel_lock = PN_LOCK_INIT;
static PN_LOCAL pn_scope *pn_cur_scope;

PN_FN bool pn_scope_is_cancelled(pn_scope *s) {
  return s && __atomic_load_n(&s->cancelled, __ATOMIC_ACQUIRE);
}
PN_FN bool pn_cancelled(void) {
  return pn_scope_is_cancelled(pn_cur_scope);
}
PN_FN void pn_scope_cancel_locked(pn_scope *s) {
  if (!s || __atomic_load_n(&s->cancelled, __ATOMIC_RELAXED)) return;
  __atomic_store_n(&s->cancelled, true, __ATOMIC_RELEASE);
  for (pn_waiter *w = s->waiters; w; w = w->next) {
    pn_lock_take(&w->chan->lock);
    pn_cond_wake(&w->chan->room);
    pn_cond_wake(&w->chan->ready);
    pn_lock_give(&w->chan->lock);
  }
  for (pn_scope *c = s->first_child; c; c = c->next_sib) {
    pn_scope_cancel_locked(c);
  }
}
PN_FN void pn_scope_cancel(pn_scope *s) {
  if (!s) return;
  pn_lock_take(&pn_cancel_lock);
  pn_scope_cancel_locked(s);
  pn_lock_give(&pn_cancel_lock);
}
PN_FN void pn_scope_begin(pn_scope *s) {
  memset(s, 0, sizeof *s);
  pn_scope *p = pn_cur_scope;
  s->saved = p;
  s->parent = p;
  if (p) {
    pn_lock_take(&pn_cancel_lock);
    s->cancelled = __atomic_load_n(&p->cancelled, __ATOMIC_RELAXED);
    s->next_sib = p->first_child;
    if (p->first_child) p->first_child->prev_sib = s;
    p->first_child = s;
    pn_lock_give(&pn_cancel_lock);
  }
  pn_cur_scope = s;
}

PN_FN void pn_task_release(pn_task *t) {
  if (!t || PN_DOWN(t->rc)) return;
  pn_cond_end(&t->ended);
  pn_lock_end(&t->lock);
  t->drop(t);
}
PN_FN void pn_task_body(pn_task *t) {
  pn_cur_scope = t->scope;
  t->run(t);
  pn_release(pn_out.h);
  pn_out = (pn_buf){0};
  if (t->failed) pn_scope_cancel(t->scope);
  pn_cur_scope = NULL;
  pn_lock_take(&t->lock);
  t->done = true;
  pn_cond_wake(&t->ended);
  pn_lock_give(&t->lock);
}
#ifdef _WIN32
static __attribute__((unused)) unsigned __stdcall pn_enter(void *t) {
  ULONG guard = 65536;
  SetThreadStackGuarantee(&guard);
  pn_task_body(t);
  return 0;
}
PN_FN bool pn_thread_start(pn_task *t) {
  t->thread = (HANDLE)_beginthreadex(NULL, PN_STACK, pn_enter, t, STACK_SIZE_PARAM_IS_A_RESERVATION, NULL);
  return t->thread != NULL;
}
PN_FN void pn_thread_join(pn_thread h) {
  WaitForSingleObject(h, INFINITE);
  CloseHandle(h);
}
#else
static __attribute__((unused)) void *pn_enter(void *t) {
  char here;
  pn_stack_base = &here;
  char *other = pn_alloc(65536);
  stack_t st = {.ss_sp = other, .ss_size = 65536}, before;
  sigaltstack(&st, &before);
  pn_task_body(t);
  if (before.ss_flags & SS_DISABLE) before = (stack_t){.ss_sp = other, .ss_size = 65536, .ss_flags = SS_DISABLE};
  sigaltstack(&before, NULL);
  free(other);
  return NULL;
}
PN_FN bool pn_thread_start(pn_task *t) {
  pthread_attr_t a;
  pthread_attr_init(&a);
  pthread_attr_setstacksize(&a, PN_STACK);
  int bad = pthread_create(&t->thread, &a, pn_enter, t);
  pthread_attr_destroy(&a);
  return !bad;
}
PN_FN void pn_thread_join(pn_thread h) { pthread_join(h, NULL); }
#endif

PN_FN bool pn_task_over(pn_task *t) {
  pn_lock_take(&t->lock);
  bool done = t->done;
  pn_lock_give(&t->lock);
  return done;
}
PN_FN void pn_wait(pn_task *t) {
  pn_lock_take(&t->lock);
  while (!t->done) pn_cond_wait(&t->ended, &t->lock);
  pn_lock_give(&t->lock);
}
PN_FN void pn_scope_reap(pn_scope *s) {
  int64_t left = 0;
  for (int64_t i = 0; i < s->n; i++) {
    pn_task *t = s->t[i];
    if (!pn_task_over(t)) { s->t[left++] = t; continue; }
    pn_thread_join(t->thread);
    pn_task_release(t);
  }
  s->n = left;
}
PN_FN void pn_spawn(int line, pn_scope *s, pn_task *t) {
  if (!pn_key[0]) pn_seed();
  if (s->n == s->cap) {
    pn_scope_reap(s);
    if (s->n >= s->cap / 2) s->t = pn_grow(s->t, &s->cap, sizeof *s->t);
  }
  t->rc = 2;
  t->done = false;
  t->failed = false;
  t->scope = s;
  pn_lock_init(&t->lock);
  pn_cond_init(&t->ended);
  fflush(stdout);
  if (!pn_thread_start(t)) pn_panic(line, "the computer cannot start one more task; use a few workers and a `Channel`");
  s->t[s->n++] = t;
}
PN_FN void pn_scope_end(pn_scope *s) {
  for (int64_t i = 0; i < s->n; i++) {
    pn_thread_join(s->t[i]->thread);
    pn_task_release(s->t[i]);
  }
  free(s->t);
  s->t = NULL;
  s->n = 0;
  s->cap = 0;
  if (s->parent) {
    pn_lock_take(&pn_cancel_lock);
    if (s->prev_sib) s->prev_sib->next_sib = s->next_sib;
    else s->parent->first_child = s->next_sib;
    if (s->next_sib) s->next_sib->prev_sib = s->prev_sib;
    pn_lock_give(&pn_cancel_lock);
    s->parent = NULL;
  }
  pn_cur_scope = s->saved;
}

typedef struct { int64_t rc; pn_lock lock; char *by; } pn_mutex;
PN_FN void pn_mutex_take(int line, pn_mutex *m) {
  if (__atomic_load_n(&m->by, __ATOMIC_RELAXED) == &pn_me) pn_panic(line, "this task already holds this `Mutex`, so it would wait for itself forever");
  pn_lock_take(&m->lock);
  __atomic_store_n(&m->by, &pn_me, __ATOMIC_RELAXED);
}
PN_FN void pn_mutex_give(pn_mutex *m) {
  __atomic_store_n(&m->by, NULL, __ATOMIC_RELAXED);
  pn_lock_give(&m->lock);
}

typedef struct { int64_t rc; int64_t v; } pn_atomic;
PN_FN pn_atomic *pn_atomic_new(int64_t v) {
  pn_atomic *a = pn_alloc(sizeof *a);
  *a = (pn_atomic){.rc = 1, .v = v};
  return a;
}
PN_FN void pn_atomic_release(pn_atomic *a) {
  if (a && PN_DOWN(a->rc) == 0) free(a);
}
PN_FN int64_t pn_atomic_load(pn_atomic *a) {
  return __atomic_load_n(&a->v, __ATOMIC_SEQ_CST);
}
PN_FN void pn_atomic_store(pn_atomic *a, int64_t v) {
  __atomic_store_n(&a->v, v, __ATOMIC_SEQ_CST);
}
PN_FN int64_t pn_atomic_add(int line, pn_atomic *a, int64_t d) {
  int64_t cur = __atomic_load_n(&a->v, __ATOMIC_SEQ_CST);
  for (;;) {
    int64_t next;
    if (PN_RARE(__builtin_add_overflow(cur, d, &next))) pn_overflow_i(line, "+", "i64", cur, d);
    if (__atomic_compare_exchange_n(&a->v, &cur, next, false, __ATOMIC_SEQ_CST, __ATOMIC_SEQ_CST)) return next;
  }
}
PN_FN bool pn_atomic_swap_if(pn_atomic *a, int64_t expected, int64_t next) {
  return __atomic_compare_exchange_n(&a->v, &expected, next, false, __ATOMIC_SEQ_CST, __ATOMIC_SEQ_CST);
}

PN_FN pn_chan *pn_chan_new(int line, int64_t cap, size_t each) {
  if (cap < 1) pn_panic(line, "a channel needs room for at least 1 value, but %" PRId64 " was given", cap);
  char *items = pn_alloc(pn_size(cap, each));
  pn_chan *c = pn_alloc(sizeof *c);
  *c = (pn_chan){.rc = 1, .cap = cap, .each = each, .items = items};
  pn_lock_init(&c->lock);
  pn_cond_init(&c->room);
  pn_cond_init(&c->ready);
  return c;
}
PN_FN void *pn_chan_at(pn_chan *c, int64_t i) { return c->items + (size_t)((c->first + i) % c->cap) * c->each; }
PN_FN bool pn_chan_wait_push(pn_scope *s, pn_waiter *w) {
  if (!s) return true;
  pn_lock_take(&pn_cancel_lock);
  bool ok = !__atomic_load_n(&s->cancelled, __ATOMIC_RELAXED);
  if (ok) {
    w->next = s->waiters;
    if (s->waiters) s->waiters->prev = w;
    s->waiters = w;
  }
  pn_lock_give(&pn_cancel_lock);
  return ok;
}
PN_FN void pn_chan_wait_pop(pn_scope *s, pn_waiter *w) {
  if (!s) return;
  pn_lock_take(&pn_cancel_lock);
  if (w->prev) w->prev->next = w->next;
  else s->waiters = w->next;
  if (w->next) w->next->prev = w->prev;
  pn_lock_give(&pn_cancel_lock);
}
PN_FN bool pn_chan_send(int line, pn_chan *c, const void *item) {
  pn_scope *s = pn_cur_scope;
  pn_waiter w = {.chan = c};
  if (!pn_chan_wait_push(s, &w)) return false;
  pn_lock_take(&c->lock);
  while (c->n == c->cap && !c->closed && !pn_scope_is_cancelled(s)) pn_cond_wait(&c->room, &c->lock);
  if (pn_scope_is_cancelled(s)) {
    pn_lock_give(&c->lock);
    pn_chan_wait_pop(s, &w);
    return false;
  }
  if (c->closed) {
    pn_lock_give(&c->lock);
    pn_chan_wait_pop(s, &w);
    pn_panic(line, "`send` on a closed channel");
  }
  memcpy(pn_chan_at(c, c->n), item, c->each);
  c->n++;
  pn_cond_wake(&c->ready);
  pn_lock_give(&c->lock);
  pn_chan_wait_pop(s, &w);
  return true;
}
PN_FN bool pn_chan_recv(pn_chan *c, void *item) {
  pn_scope *s = pn_cur_scope;
  pn_waiter w = {.chan = c};
  if (!pn_chan_wait_push(s, &w)) return false;
  pn_lock_take(&c->lock);
  while (!c->n && !c->closed && !pn_scope_is_cancelled(s)) pn_cond_wait(&c->ready, &c->lock);
  bool got = !pn_scope_is_cancelled(s) && c->n > 0;
  if (got) {
    memcpy(item, pn_chan_at(c, 0), c->each);
    c->first = (c->first + 1) % c->cap;
    c->n--;
    pn_cond_wake(&c->room);
  }
  pn_lock_give(&c->lock);
  pn_chan_wait_pop(s, &w);
  return got;
}
PN_FN void pn_chan_close(pn_chan *c) {
  pn_lock_take(&c->lock);
  c->closed = true;
  pn_cond_wake(&c->ready);
  pn_cond_wake(&c->room);
  pn_lock_give(&c->lock);
}
PN_FN int64_t pn_chan_len(pn_chan *c) {
  pn_lock_take(&c->lock);
  int64_t n = c->n;
  pn_lock_give(&c->lock);
  return n;
}
PN_FN void pn_chan_end(pn_chan *c) {
  pn_cond_end(&c->room);
  pn_cond_end(&c->ready);
  pn_lock_end(&c->lock);
  free(c->items);
  free(c);
}
