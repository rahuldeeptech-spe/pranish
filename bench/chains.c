#include <stdio.h>
int main(void) {
  long best = 0, start = 0;
  for (long i = 1; i < 3000000; i++) {
    long x = i, steps = 1;
    while (x != 1) {
      x = x % 2 == 0 ? x / 2 : 3 * x + 1;
      steps++;
    }
    if (steps > best) {
      best = steps;
      start = i;
    }
  }
  printf("%ld %ld\n", start, best);
}
