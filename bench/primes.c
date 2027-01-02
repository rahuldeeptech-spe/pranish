#include <stdio.h>
#include <stdlib.h>
int main(void) {
  long n = 20000000, count = 0;
  char *crossed = calloc(n, 1);
  for (long i = 2; i < n; i++)
    if (!crossed[i]) {
      count++;
      for (long j = i * i; j < n; j += i) crossed[j] = 1;
    }
  printf("%ld\n", count);
  free(crossed);
}
