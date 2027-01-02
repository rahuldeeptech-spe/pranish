#include <stddef.h>
#include <stdint.h>

typedef struct counter counter;

counter *counter_new(const char *name);
void counter_add(counter *c, int by);
int counter_total(const counter *c);
const char *counter_name(const counter *c);
void counter_free(counter *c);
int counter_open(const char *name, counter **out);
void split(int total, int *half, int *rest);
int64_t sum_bytes(const uint8_t *p, size_t n);
void fill(uint8_t *p, size_t n);
