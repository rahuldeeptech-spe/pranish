#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
static double **make(int64_t n) {
  double **m = malloc((size_t)n * sizeof *m);
  for (int64_t i = 0; i < n; i++) {
    m[i] = malloc((size_t)n * sizeof(double));
    for (int64_t j = 0; j < n; j++) m[i][j] = (double)((i * j) % 7);
  }
  return m;
}
int main(void) {
  int64_t n = 500;
  double **a = make(n), **b = make(n), sum = 0;
  for (int64_t i = 0; i < n; i++)
    for (int64_t j = 0; j < n; j++) {
      double s = 0;
      for (int64_t k = 0; k < n; k++) s += a[i][k] * b[k][j];
      sum += s;
    }
  printf("%.1f\n", sum);
}
