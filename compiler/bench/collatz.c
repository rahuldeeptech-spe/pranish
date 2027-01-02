#include <stdint.h>
#include <stdio.h>
int main(void) {
  int64_t best = 0, at = 0;
  for (int64_t i = 1; i < 3000000; i++) {
    int64_t n = i, steps = 0;
    while (n != 1) {
      if (n % 2 == 0) n = n / 2; else n = 3 * n + 1;
      steps++;
    }
    if (steps > best) { best = steps; at = i; }
  }
  printf("%ld %ld\n", (long)at, (long)best);
}
