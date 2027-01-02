#include <stdio.h>
#include <stdlib.h>
#include <string.h>
typedef struct { long id; char *name; } Item;
int main(void) {
  long total = 0;
  for (long round = 0; round < 200; round++) {
    Item *items = malloc(10000 * sizeof *items);
    for (long i = 0; i < 10000; i++) {
      char text[32];
      snprintf(text, sizeof text, "item %ld", i);
      items[i] = (Item){i + round, strdup(text)};
    }
    for (long i = 0; i < 10000; i++) total += items[i].id + (long)strlen(items[i].name);
    for (long i = 0; i < 10000; i++) free(items[i].name);
    free(items);
  }
  printf("%ld\n", total);
}
