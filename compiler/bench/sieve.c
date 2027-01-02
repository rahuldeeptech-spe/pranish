#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
int main(void) {
  int64_t n = 20000000, count = 0;
  bool *composite = malloc((size_t)n);
  for (int64_t i = 0; i < n; i++) composite[i] = false;
  for (int64_t i = 2; i < n; i++)
    if (!composite[i]) {
      count++;
      for (int64_t k = i * i; k < n; k += i) composite[k] = true;
    }
  printf("%ld\n", (long)count);
}
