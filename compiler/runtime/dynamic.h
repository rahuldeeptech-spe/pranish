#ifndef _WIN32
#include <dlfcn.h>
#endif

PN_FN bool pn_no(pn_str *why, const char *message) {
  *why = pn_outside(message, (int64_t)strlen(message));
  return false;
}
PN_FN void *pn_library(const char *const *names) {
  for (int i = 0; names[i]; i++) {
#ifdef _WIN32
    void *m = (void *)LoadLibraryExA(names[i], NULL, 0x00000800);
#else
    void *m = dlopen(names[i], RTLD_NOW | RTLD_LOCAL);
#endif
    if (m) return m;
  }
  return NULL;
}
PN_FN bool pn_symbol(void *library, const char *name, void *slot) {
#ifdef _WIN32
  FARPROC f = GetProcAddress((HMODULE)library, name);
#else
  void *f = dlsym(library, name);
#endif
  memcpy(slot, &f, sizeof f);
  return f != 0;
}
