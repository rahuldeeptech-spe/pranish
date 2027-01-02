#define PN_GPU_MOST (1 << 25)
#define PN_GPU_INPUTS 16
#define PN_GPU_KERNELS 16

static struct {
  int32_t (*platforms)(uint32_t, void **, uint32_t *);
  int32_t (*devices)(void *, uint64_t, uint32_t, void **, uint32_t *);
  int32_t (*device_info)(void *, uint32_t, size_t, void *, size_t *);
  void *(*context)(const intptr_t *, uint32_t, void *const *, void *, void *, int32_t *);
  void *(*queue)(void *, void *, uint64_t, int32_t *);
  void *(*program)(void *, uint32_t, const char **, const size_t *, int32_t *);
  int32_t (*build)(void *, uint32_t, void *const *, const char *, void *, void *);
  int32_t (*build_info)(void *, void *, uint32_t, size_t, void *, size_t *);
  void *(*kernel)(void *, const char *, int32_t *);
  int32_t (*kernel_info)(void *, uint32_t, size_t, void *, size_t *);
  int32_t (*arg_info)(void *, uint32_t, uint32_t, size_t, void *, size_t *);
  void *(*buffer)(void *, uint64_t, size_t, void *, int32_t *);
  int32_t (*set_arg)(void *, uint32_t, size_t, const void *);
  int32_t (*enqueue)(void *, void *, uint32_t, const size_t *, const size_t *, const size_t *, uint32_t, void *const *, void **);
  int32_t (*read)(void *, void *, uint32_t, size_t, size_t, void *, uint32_t, void *const *, void **);
  int32_t (*release_buffer)(void *);
  int32_t (*release_kernel)(void *);
  int32_t (*release_program)(void *);
} pn_cl;
typedef struct { char *source, *name; void *kernel; uint32_t args; } pn_gpu_entry;
static struct { void *device, *context, *queue; int next; pn_gpu_entry kept[PN_GPU_KERNELS]; } pn_card;

PN_FN bool pn_gpu_load(void) {
  static const char *const names[] = {
#if defined(_WIN32)
    "OpenCL.dll",
#elif defined(__APPLE__)
    "/System/Library/Frameworks/OpenCL.framework/OpenCL",
#else
    "libOpenCL.so.1", "libOpenCL.so",
#endif
    NULL};
  void *m = pn_library(names);
  return m && pn_symbol(m, "clGetPlatformIDs", &pn_cl.platforms)
    && pn_symbol(m, "clGetDeviceIDs", &pn_cl.devices)
    && pn_symbol(m, "clGetDeviceInfo", &pn_cl.device_info)
    && pn_symbol(m, "clCreateContext", &pn_cl.context)
    && pn_symbol(m, "clCreateCommandQueue", &pn_cl.queue)
    && pn_symbol(m, "clCreateProgramWithSource", &pn_cl.program)
    && pn_symbol(m, "clBuildProgram", &pn_cl.build)
    && pn_symbol(m, "clGetProgramBuildInfo", &pn_cl.build_info)
    && pn_symbol(m, "clCreateKernel", &pn_cl.kernel)
    && pn_symbol(m, "clGetKernelInfo", &pn_cl.kernel_info)
    && pn_symbol(m, "clGetKernelArgInfo", &pn_cl.arg_info)
    && pn_symbol(m, "clCreateBuffer", &pn_cl.buffer)
    && pn_symbol(m, "clSetKernelArg", &pn_cl.set_arg)
    && pn_symbol(m, "clEnqueueNDRangeKernel", &pn_cl.enqueue)
    && pn_symbol(m, "clEnqueueReadBuffer", &pn_cl.read)
    && pn_symbol(m, "clReleaseMemObject", &pn_cl.release_buffer)
    && pn_symbol(m, "clReleaseKernel", &pn_cl.release_kernel)
    && pn_symbol(m, "clReleaseProgram", &pn_cl.release_program);
}
PN_FN bool pn_gpu_start(pn_str *why) {
  if (pn_card.queue) return true;
  if (!pn_gpu_load()) return pn_no(why, "OpenCL was not found on this computer");
  void *platforms[8], *device = NULL;
  uint32_t found = 0;
  if (pn_cl.platforms(8, platforms, &found)) found = 0;
  for (uint32_t i = 0; i < found && i < 8 && !device; i++) {
    uint32_t n = 0;
    if (pn_cl.devices(platforms[i], 4, 1, &device, &n) || !n) device = NULL;
  }
  for (uint32_t i = 0; getenv("PRANISH_OPENCL_CPU") && i < found && i < 8 && !device; i++) {
    uint32_t n = 0;
    if (pn_cl.devices(platforms[i], 2, 1, &device, &n) || !n) device = NULL;
  }
  if (!device) return pn_no(why, "no graphics card that OpenCL can use was found");
  int32_t rc = 0;
  void *context = pn_cl.context(NULL, 1, &device, NULL, NULL, &rc);
  if (!context || rc) return pn_no(why, "the graphics card cannot be opened");
  void *queue = pn_cl.queue(context, device, 0, &rc);
  if (!queue || rc) return pn_no(why, "the graphics card cannot be opened");
  pn_card.device = device;
  pn_card.context = context;
  pn_card.queue = queue;
  return true;
}
PN_FN bool pn_gpu_name(pn_str *out, pn_str *why) {
  PN_GUARD();
  bool ok = pn_gpu_start(why);
  PN_UNGUARD();
  if (!ok) return false;
  char t[256] = {0};
  if (pn_cl.device_info(pn_card.device, 0x102B, sizeof t - 1, t, NULL)) return pn_no(why, "the graphics card has no name");
  *out = pn_outside(t, (int64_t)strlen(t));
  return true;
}
PN_FN void *pn_gpu_program(const char *source, pn_str *why) {
  int32_t rc = 0;
  void *program = pn_cl.program(pn_card.context, 1, &source, NULL, &rc);
  if (!program || rc) { pn_no(why, "the kernel text is not accepted"); return NULL; }
  if (pn_cl.build(program, 1, &pn_card.device, "-cl-kernel-arg-info", NULL, NULL)) {
    char log[2000] = {0};
    pn_cl.build_info(program, pn_card.device, 0x1183, sizeof log - 1, log, NULL);
    pn_buf b = {0};
    PN_ADDS(&b, "the kernel does not compile: ");
    pn_add(&b, log, (int64_t)strlen(log));
    pn_str text = pn_done(&b);
    *why = pn_outside(text.p, text.n);
    drop_str(&text);
    pn_cl.release_program(program);
    return NULL;
  }
  return program;
}
PN_FN bool pn_gpu_floats(void *kernel, uint32_t at) {
  uint32_t space = 0;
  char type[16] = {0};
  return !pn_cl.arg_info(kernel, at, 0x1196, sizeof space, &space, NULL) && space == 0x119B
    && !pn_cl.arg_info(kernel, at, 0x1198, sizeof type - 1, type, NULL) && !strcmp(type, "float*");
}
PN_FN pn_gpu_entry *pn_gpu_kernel(const char *source, const char *name, pn_str *why) {
  for (int i = 0; i < PN_GPU_KERNELS; i++) {
    pn_gpu_entry *e = &pn_card.kept[i];
    if (e->kernel && !strcmp(e->source, source) && !strcmp(e->name, name)) return e;
  }
  void *program = pn_gpu_program(source, why);
  if (!program) return NULL;
  int32_t rc = 0;
  void *kernel = pn_cl.kernel(program, name, &rc);
  pn_cl.release_program(program);
  if (!kernel || rc) { pn_no(why, "the kernel text has no kernel with this name"); return NULL; }
  uint32_t args = 0;
  bool floats = !pn_cl.kernel_info(kernel, 0x1191, sizeof args, &args, NULL);
  for (uint32_t i = 0; floats && i < args; i++) floats = pn_gpu_floats(kernel, i);
  if (!floats) {
    pn_cl.release_kernel(kernel);
    pn_no(why, "every argument of the kernel must be a `__global float *`");
    return NULL;
  }
  pn_gpu_entry *e = &pn_card.kept[pn_card.next];
  pn_card.next = (pn_card.next + 1) % PN_GPU_KERNELS;
  if (e->kernel) {
    pn_cl.release_kernel(e->kernel);
    free(e->source);
    free(e->name);
  }
  size_t size = strlen(source) + 1, short_size = strlen(name) + 1;
  *e = (pn_gpu_entry){pn_alloc(size), pn_alloc(short_size), kernel, args};
  memcpy(e->source, source, size);
  memcpy(e->name, name, short_size);
  return e;
}
PN_FN bool pn_gpu_fill(void *kernel, L_f32 data, L_i64 sizes, float *result, int64_t count, pn_str *why) {
  void *held[PN_GPU_INPUTS + 1] = {0};
  bool ok = true;
  int32_t rc = 0;
  int64_t at = 0;
  for (int64_t i = 0; ok && i <= sizes.n; i++) {
    bool last = i == sizes.n;
    int64_t n = last ? count : sizes.p[i];
    held[i] = pn_cl.buffer(pn_card.context, last ? 33 : 36, (size_t)n * sizeof(float), last ? result : data.p + at, &rc);
    if (!held[i] || rc) ok = pn_no(why, "the graphics card does not have enough memory");
    else if (pn_cl.set_arg(kernel, (uint32_t)i, sizeof held[i], &held[i])) ok = pn_no(why, "an argument of the kernel could not be set");
    at += n;
  }
  size_t work = (size_t)count;
  if (ok && pn_cl.enqueue(pn_card.queue, kernel, 1, NULL, &work, NULL, 0, NULL, NULL)) ok = pn_no(why, "the kernel could not be started");
  if (ok && pn_cl.read(pn_card.queue, held[sizes.n], 1, 0, (size_t)count * sizeof(float), result, 0, NULL, NULL)) ok = pn_no(why, "the result could not be read from the graphics card");
  for (int64_t i = 0; i <= sizes.n; i++) if (held[i]) pn_cl.release_buffer(held[i]);
  return ok;
}
PN_FN bool pn_gpu_run_one(pn_str source, pn_str name, L_f32 data, L_i64 sizes, int64_t count, L_f32 *out, pn_str *why) {
  if (memchr(source.p, 0, (size_t)source.n) || memchr(name.p, 0, (size_t)name.n)) return pn_no(why, "the kernel text is not valid");
  if (count < 1 || count > PN_GPU_MOST || data.n > PN_GPU_MOST) return pn_no(why, "a kernel gives from 1 to 33554432 numbers");
  if (sizes.n > PN_GPU_INPUTS) return pn_no(why, "a kernel takes at most 16 inputs");
  int64_t total = 0;
  for (int64_t i = 0; i < sizes.n; i++) {
    if (sizes.p[i] < 1 || sizes.p[i] > data.n - total) return pn_no(why, "an input of the kernel is empty");
    total += sizes.p[i];
  }
  if (total != data.n) return pn_no(why, "the inputs of the kernel do not match their sizes");
  if (!pn_gpu_start(why)) return false;
  char *text = pn_cstr(source), *title = pn_cstr(name);
  pn_gpu_entry *e = pn_gpu_kernel(text, title, why);
  free(text);
  free(title);
  if (!e) return false;
  if (e->args != (uint32_t)sizes.n + 1) return pn_no(why, "the kernel needs one argument for each input and one more for the output");
  float *result = pn_alloc(pn_size(count, sizeof(float)));
  memset(result, 0, (size_t)count * sizeof(float));
  bool ok = pn_gpu_fill(e->kernel, data, sizes, result, count, why);
  if (!ok) { free(result); return false; }
  *out = (L_f32){result, count, count};
  return true;
}
PN_FN bool pn_gpu_run(pn_str source, pn_str name, L_f32 data, L_i64 sizes, int64_t count, L_f32 *out, pn_str *why) {
  PN_GUARD();
  bool ok = pn_gpu_run_one(source, name, data, sizes, count, out, why);
  PN_UNGUARD();
  return ok;
}
