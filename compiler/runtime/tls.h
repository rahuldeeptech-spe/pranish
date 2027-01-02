struct pn_secured {
  void *ssl;
  pn_sock f;
  int users;
  bool closed;
#ifdef PN_THREADS
  pn_lock lock;
#endif
};
static struct {
  void *(*method)(void);
  void *(*context_new)(const void *);
  void (*context_free)(void *);
  long (*context_ctrl)(void *, int, long, void *);
  int (*default_paths)(void *);
  int (*locations)(void *, const char *, const char *);
  void (*verify)(void *, int, void *);
  void *(*make)(void *);
  void (*release)(void *);
  long (*ctrl)(void *, int, long, void *);
  int (*set_fd)(void *, int);
  int (*connect)(void *);
  void *(*param)(void *);
  int (*set_ip)(void *, const char *);
  int (*set_host)(void *, const char *, size_t);
  int (*read)(void *, void *, int);
  int (*peek)(void *, void *, int);
  int (*write)(void *, const void *, int);
  int (*error)(const void *, int);
  long (*verified)(const void *);
  void (*forget)(void);
  void *context;
  bool ready;
} pn_ssl;

PN_FN bool pn_ssl_load(void) {
  static const char *const tls[] = {
#ifdef _WIN32
    "libssl-3-x64.dll", "libssl-3-arm64.dll", "libssl-3.dll",
#elif defined(__APPLE__)
    "/usr/lib/libssl.48.dylib", "/usr/lib/libssl.46.dylib",
#else
    "libssl.so.3", "libssl.so.1.1",
#endif
    NULL};
  static const char *const base[] = {
#ifdef _WIN32
    "libcrypto-3-x64.dll", "libcrypto-3-arm64.dll", "libcrypto-3.dll",
#endif
    NULL};
  if (pn_ssl.ready) return true;
  void *s = pn_library(tls);
  if (!s) return false;
  void *c = pn_library(base);
  if (!c) c = s;
#define PN_SSL(field, from, name) if (!pn_symbol(from, name, &pn_ssl.field)) return false
  PN_SSL(method, s, "TLS_client_method");
  PN_SSL(context_new, s, "SSL_CTX_new");
  PN_SSL(context_free, s, "SSL_CTX_free");
  PN_SSL(context_ctrl, s, "SSL_CTX_ctrl");
  PN_SSL(default_paths, s, "SSL_CTX_set_default_verify_paths");
  PN_SSL(locations, s, "SSL_CTX_load_verify_locations");
  PN_SSL(verify, s, "SSL_CTX_set_verify");
  PN_SSL(make, s, "SSL_new");
  PN_SSL(release, s, "SSL_free");
  PN_SSL(ctrl, s, "SSL_ctrl");
  PN_SSL(set_fd, s, "SSL_set_fd");
  PN_SSL(connect, s, "SSL_connect");
  PN_SSL(param, s, "SSL_get0_param");
  PN_SSL(set_ip, c, "X509_VERIFY_PARAM_set1_ip_asc");
  PN_SSL(set_host, c, "X509_VERIFY_PARAM_set1_host");
  PN_SSL(forget, c, "ERR_clear_error");
  PN_SSL(read, s, "SSL_read");
  PN_SSL(peek, s, "SSL_peek");
  PN_SSL(write, s, "SSL_write");
  PN_SSL(error, s, "SSL_get_error");
  PN_SSL(verified, s, "SSL_get_verify_result");
#undef PN_SSL
  pn_ssl.ready = true;
  return true;
}
PN_FN void *pn_ssl_context(void) {
  if (pn_ssl.context) return pn_ssl.context;
  void *ctx = pn_ssl.context_new(pn_ssl.method());
  if (!ctx) return NULL;
  const char *file = getenv("SSL_CERT_FILE");
  int found = file && *file ? pn_ssl.locations(ctx, file, NULL) : pn_ssl.default_paths(ctx);
  if (found != 1 || pn_ssl.context_ctrl(ctx, 123, 0x0303, NULL) != 1) {
    pn_ssl.context_free(ctx);
    return NULL;
  }
  pn_ssl.verify(ctx, 1, NULL);
  return pn_ssl.context = ctx;
}
PN_FN void pn_tls_free(struct pn_secured *s) {
  pn_ssl.release(s->ssl);
  PN_SHUT(s->f);
#ifdef PN_THREADS
  pn_lock_end(&s->lock);
#endif
  free(s);
}
PN_FN void pn_tls_hold(void *t) { ((struct pn_secured *)t)->users++; }
PN_FN void pn_tls_drop(void *t) {
  struct pn_secured *s = t;
  if (--s->users == 0 && s->closed) pn_tls_free(s);
}
PN_FN void pn_tls_end(void *t) {
  struct pn_secured *s = t;
  s->closed = true;
  if (s->users == 0) pn_tls_free(s);
}
PN_FN int pn_tls_move(void *t, char *to, const char *from, int n, bool peek) {
  struct pn_secured *s = t;
#ifdef PN_THREADS
  pn_lock_take(&s->lock);
#endif
  pn_ssl.forget();
  errno = 0;
  int k = from ? pn_ssl.write(s->ssl, from, n) : peek ? pn_ssl.peek(s->ssl, to, n) : pn_ssl.read(s->ssl, to, n);
  if (k <= 0) k = !from && pn_ssl.error(s->ssl, k) == 6 ? 0 : -1;
#ifdef PN_THREADS
  pn_lock_give(&s->lock);
#endif
  return k;
}
PN_FN struct pn_open_sock *pn_plain_socket(int64_t id) {
  for (int i = 0; id > 0 && i < PN_OPEN_MAX; i++) if (pn_socks[i].id == id && !pn_socks[i].tls) return &pn_socks[i];
  return NULL;
}
PN_FN bool pn_handshake(struct pn_secured *s, const char *host, pn_str *why) {
  void *p = pn_ssl.param(s->ssl);
  bool named = pn_ssl.set_ip(p, host) == 1;
  if (!named) named = pn_ssl.set_host(p, host, 0) == 1 && pn_ssl.ctrl(s->ssl, 55, 0, (void *)host) == 1;
  if (!named || pn_ssl.set_fd(s->ssl, (int)s->f) != 1) return pn_no(why, "the server name is not valid");
  pn_ssl.forget();
  if (pn_ssl.connect(s->ssl) == 1) return true;
  if (pn_ssl.verified(s->ssl) != 0) return pn_no(why, "the server certificate cannot be trusted");
  return pn_no(why, "the server does not speak TLS correctly");
}
PN_FN bool pn_secure_name(int64_t id, const char *host, pn_str *why) {
  static const struct pn_tls_hooks hooks = {pn_tls_hold, pn_tls_drop, pn_tls_end, pn_tls_move};
  PN_GUARD();
  bool loaded = pn_ssl_load();
  void *ctx = loaded ? pn_ssl_context() : NULL;
  struct pn_open_sock *o = pn_plain_socket(id);
  pn_sock f = o ? o->f : PN_NONE;
  PN_UNGUARD();
  if (!loaded) return pn_no(why, "no TLS library was found on this computer");
  if (!ctx) return pn_no(why, "the trusted certificates could not be read");
  if (f == PN_NONE) return pn_no(why, "this connection cannot be secured");
  struct pn_secured *s = pn_alloc(sizeof *s);
  memset(s, 0, sizeof *s);
  s->f = f;
  s->ssl = pn_ssl.make(ctx);
  if (!s->ssl || !pn_handshake(s, host, why)) {
    bool silent = !s->ssl;
    if (s->ssl) pn_ssl.release(s->ssl);
    free(s);
    return silent ? pn_no(why, "the secure connection could not be set up") : false;
  }
  PN_GUARD();
  o = pn_plain_socket(id);
  if (o) {
#ifdef PN_THREADS
    pn_lock_init(&s->lock);
#endif
    o->tls = s;
    pn_tls = &hooks;
  }
  PN_UNGUARD();
  if (o) return true;
  pn_ssl.release(s->ssl);
  free(s);
  return pn_no(why, "the connection was closed");
}
PN_FN bool pn_secure(int64_t id, pn_str host, pn_str *why) {
  if (!host.n || memchr(host.p, 0, (size_t)host.n)) return pn_no(why, "the server name is not valid");
  char *name = pn_cstr(host);
  bool ok = pn_secure_name(id, name, why);
  free(name);
  return ok;
}
