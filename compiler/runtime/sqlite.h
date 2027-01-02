#define PN_DB_MAX 64
#define PN_ROWS_MAX 1000000

static struct {
  int (*open)(const char *, void **);
  int (*close)(void *);
  int (*prepare)(void *, const char *, int, void **, const char **);
  int (*step)(void *);
  int (*finalize)(void *);
  int (*bind_int64)(void *, int, long long);
  int (*bind_double)(void *, int, double);
  int (*bind_text)(void *, int, const char *, int, void (*)(void *));
  int (*bind_null)(void *, int);
  int (*parameters)(void *);
  int (*columns)(void *);
  const char *(*column_name)(void *, int);
  int (*column_type)(void *, int);
  const unsigned char *(*column_text)(void *, int);
  int (*column_bytes)(void *, int);
  double (*column_double)(void *, int);
  const char *(*errmsg)(void *);
  int (*busy_timeout)(void *, int);
} pn_sq;
static struct { int64_t id; void *h; } pn_dbs[PN_DB_MAX];
static int64_t pn_last_db;

PN_FN pn_str pn_sql_whole(int64_t v) {
  char t[24];
  int n = snprintf(t, sizeof t, "%" PRId64, v);
  return pn_outside(t, n);
}
PN_FN pn_str pn_sql_real(double v) {
  char t[40];
  int n = snprintf(t, sizeof t, "%.17g", v);
  return pn_outside(t, n);
}
PN_FN bool pn_db_load(void) {
  static int state;
  if (state) return state > 0;
  state = -1;
  static const char *const names[] = {
#if defined(_WIN32)
    "winsqlite3.dll",
#elif defined(__APPLE__)
    "/usr/lib/libsqlite3.dylib",
#else
    "libsqlite3.so.0", "libsqlite3.so",
#endif
    NULL};
  void *m = pn_library(names);
  if (!m) return false;
  bool all = pn_symbol(m, "sqlite3_open", &pn_sq.open)
    && pn_symbol(m, "sqlite3_close", &pn_sq.close)
    && pn_symbol(m, "sqlite3_prepare_v2", &pn_sq.prepare)
    && pn_symbol(m, "sqlite3_step", &pn_sq.step)
    && pn_symbol(m, "sqlite3_finalize", &pn_sq.finalize)
    && pn_symbol(m, "sqlite3_bind_int64", &pn_sq.bind_int64)
    && pn_symbol(m, "sqlite3_bind_double", &pn_sq.bind_double)
    && pn_symbol(m, "sqlite3_bind_text", &pn_sq.bind_text)
    && pn_symbol(m, "sqlite3_bind_null", &pn_sq.bind_null)
    && pn_symbol(m, "sqlite3_bind_parameter_count", &pn_sq.parameters)
    && pn_symbol(m, "sqlite3_column_count", &pn_sq.columns)
    && pn_symbol(m, "sqlite3_column_name", &pn_sq.column_name)
    && pn_symbol(m, "sqlite3_column_type", &pn_sq.column_type)
    && pn_symbol(m, "sqlite3_column_text", &pn_sq.column_text)
    && pn_symbol(m, "sqlite3_column_bytes", &pn_sq.column_bytes)
    && pn_symbol(m, "sqlite3_column_double", &pn_sq.column_double)
    && pn_symbol(m, "sqlite3_errmsg", &pn_sq.errmsg)
    && pn_symbol(m, "sqlite3_busy_timeout", &pn_sq.busy_timeout);
  if (all) state = 1;
  return all;
}
PN_FN void *pn_db_held(int64_t id) {
  void *h = NULL;
  PN_GUARD();
  for (int i = 0; id > 0 && i < PN_DB_MAX; i++) if (pn_dbs[i].id == id) h = pn_dbs[i].h;
  PN_UNGUARD();
  return h;
}
PN_FN void pn_db_close(int64_t id) {
  PN_GUARD();
  for (int i = 0; id > 0 && i < PN_DB_MAX; i++) {
    if (pn_dbs[i].id != id) continue;
    pn_sq.close(pn_dbs[i].h);
    pn_dbs[i].id = 0;
    break;
  }
  PN_UNGUARD();
}
PN_FN int pn_db_first(void *h, const char *text) {
  void *st = NULL;
  int rc = pn_sq.prepare(h, text, -1, &st, NULL);
  if (rc) return rc;
  rc = pn_sq.step(st);
  pn_sq.finalize(st);
  return rc == 100 || rc == 101 ? 0 : rc;
}
PN_FN bool pn_db_open_one(pn_str path, int64_t *id, pn_str *why) {
  if (memchr(path.p, 0, (size_t)path.n)) return pn_no(why, "the file name is not valid");
  if (!pn_db_load()) return pn_no(why, "SQLite was not found on this computer");
  int slot = 0;
  while (slot < PN_DB_MAX && pn_dbs[slot].id) slot++;
  if (slot == PN_DB_MAX) return pn_no(why, "too many open databases");
  char *name = pn_cstr(path);
  void *h = NULL;
  int rc = pn_sq.open(name, &h);
  free(name);
  if (!rc) {
    pn_sq.busy_timeout(h, 5000);
    rc = pn_db_first(h, "PRAGMA foreign_keys = ON");
  }
  if (!rc && pn_db_first(h, "PRAGMA journal_mode = WAL") == 26) rc = 26;
  if (rc) {
    pn_no(why, h ? pn_sq.errmsg(h) : "cannot open the database");
    if (h) pn_sq.close(h);
    return false;
  }
  pn_dbs[slot].h = h;
  pn_dbs[slot].id = ++pn_last_db;
  *id = pn_last_db;
  return true;
}
PN_FN bool pn_db_open(pn_str path, int64_t *id, pn_str *why) {
  PN_GUARD();
  bool ok = pn_db_open_one(path, id, why);
  PN_UNGUARD();
  return ok;
}
PN_FN void pn_db_cell(L_str *out, void *st, int column) {
  int type = pn_sq.column_type(st, column);
  if (type == 2) {
    char t[40];
    int n = snprintf(t, sizeof t, "%.17g", pn_sq.column_double(st, column));
    L_str_push(out, pn_outside(t, n));
    return;
  }
  const unsigned char *p = type == 5 ? NULL : pn_sq.column_text(st, column);
  int n = p ? pn_sq.column_bytes(st, column) : 0;
  L_str_push(out, pn_outside(p ? (const char *)p : "", n));
}
PN_FN bool pn_db_bind(void *st, pn_str kinds, L_str values) {
  if (pn_sq.parameters(st) != (int)values.n || kinds.n != values.n) return false;
  for (int64_t i = 0; i < values.n; i++) {
    if (values.p[i].n > INT32_MAX) return false;
    int at = (int)i + 1, rc = 0;
    char *text = pn_cstr(values.p[i]);
    switch (kinds.p[i]) {
      case 'i': rc = pn_sq.bind_int64(st, at, strtoll(text, NULL, 10)); break;
      case 'f': rc = pn_sq.bind_double(st, at, strtod(text, NULL)); break;
      case 't': rc = pn_sq.bind_text(st, at, values.p[i].p, (int)values.p[i].n, (void (*)(void *))(intptr_t)-1); break;
      default: rc = pn_sq.bind_null(st, at);
    }
    free(text);
    if (rc) return false;
  }
  return true;
}
PN_FN bool pn_db_run(int64_t id, pn_str text, pn_str kinds, L_str values, L_str *out, pn_str *why) {
  void *h = pn_db_held(id), *st = NULL;
  if (!h) return pn_no(why, "this database is closed");
  if (memchr(text.p, 0, (size_t)text.n) || text.n > INT32_MAX) return pn_no(why, "the sql text is not valid");
  const char *rest = NULL;
  if (pn_sq.prepare(h, text.p, (int)text.n, &st, &rest)) return pn_no(why, pn_sq.errmsg(h));
  if (!st) return pn_no(why, "the sql text holds no statement");
  bool ok = pn_db_bind(st, kinds, values);
  if (!ok) pn_no(why, "the sql text and its values do not match");
  int wide = ok ? pn_sq.columns(st) : 0;
  if (wide) {
    char t[16];
    int n = snprintf(t, sizeof t, "%d", wide);
    L_str_push(out, pn_outside(t, n));
    for (int i = 0; i < wide; i++) {
      const char *name = pn_sq.column_name(st, i);
      L_str_push(out, pn_outside(name ? name : "", name ? (int64_t)strlen(name) : 0));
    }
  }
  int rc = 101;
  for (int64_t rows = 0; ok && (rc = pn_sq.step(st)) == 100; rows++) {
    if (rows >= PN_ROWS_MAX) { ok = pn_no(why, "the answer has too many rows; use LIMIT"); break; }
    pn_buf b = {0};
    for (int i = 0; i < wide; i++) {
      int type = pn_sq.column_type(st, i);
      if (type == 4) ok = pn_no(why, "a blob column cannot be read yet");
      pn_add(&b, type == 5 ? "n" : "v", 1);
    }
    if (!ok) { pn_str dropped = pn_done(&b); drop_str(&dropped); break; }
    L_str_push(out, pn_done(&b));
    for (int i = 0; i < wide; i++) pn_db_cell(out, st, i);
  }
  if (ok && rc != 101) ok = pn_no(why, pn_sq.errmsg(h));
  pn_sq.finalize(st);
  return ok;
}
