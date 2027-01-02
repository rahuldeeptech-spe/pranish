#include <stdlib.h>
#include <string.h>
#include "ffi.h"

struct counter { char name[32]; int total; };

counter *counter_new(const char *name) {
  if (!name[0]) return NULL;
  counter *c = calloc(1, sizeof *c);
  strncpy(c->name, name, sizeof c->name - 1);
  return c;
}

void counter_add(counter *c, int by) { c->total += by; }
int counter_total(const counter *c) { return c->total; }
const char *counter_name(const counter *c) { return c ? c->name : NULL; }
void counter_free(counter *c) { free(c); }
int counter_open(const char *name, counter **out) { *out = counter_new(name); return *out != NULL; }
void split(int total, int *half, int *rest) { *half = total / 2; *rest = total - *half; }
int64_t sum_bytes(const uint8_t *p, size_t n) { int64_t s = 0; for (size_t i = 0; i < n; i++) s += p[i]; return s; }
void fill(uint8_t *p, size_t n) { for (size_t i = 0; i < n; i++) p[i] = (uint8_t)(i + 1); }
