#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#define SLOTS (1 << 17)
static char *keys[SLOTS];
static long values[SLOTS];
int main(void) {
  long used = 0;
  for (long i = 0; i < 2000000; i++) {
    char word[32];
    snprintf(word, sizeof word, "w%ld", i * 7 % 50000);
    unsigned long h = 1469598103934665603UL;
    for (char *p = word; *p; p++) h = (h ^ (unsigned char)*p) * 1099511628211UL;
    unsigned long at = h & (SLOTS - 1);
    while (keys[at] && strcmp(keys[at], word)) at = (at + 1) & (SLOTS - 1);
    if (!keys[at]) {
      keys[at] = strdup(word);
      used++;
    }
    values[at]++;
  }
  unsigned long h = 1469598103934665603UL;
  for (char *p = "w7"; *p; p++) h = (h ^ (unsigned char)*p) * 1099511628211UL;
  unsigned long at = h & (SLOTS - 1);
  while (keys[at] && strcmp(keys[at], "w7")) at = (at + 1) & (SLOTS - 1);
  printf("%ld %ld\n", used, values[at]);
  for (long i = 0; i < SLOTS; i++) free(keys[i]);
}
