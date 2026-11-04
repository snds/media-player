/* Host-only: loads Media3's JNI wrapper and libmpv into one process, lists every FFmpeg file mapped,
 * then plays a file through libmpv in that same process. */
#include <dlfcn.h>
#include <mach-o/dyld.h>
#include <mpv/client.h>
#include <stdio.h>
#include <string.h>
int main(int c, char **v) {
  void *a = dlopen(v[1], RTLD_NOW | RTLD_GLOBAL), *b = dlopen(v[2], RTLD_NOW | RTLD_GLOBAL);
  printf("jni=%s mpv=%s\n", a ? "loaded" : dlerror(), b ? "loaded" : dlerror());
  int n = 0;
  for (unsigned i = 0; i < _dyld_image_count(); i++) { const char *s = _dyld_get_image_name(i);
    if (strstr(s, "libav") || strstr(s, "libswscale") || strstr(s, "libswresample") || strstr(s, "libmpv") || strstr(s, "ffmpegJNI")) { printf("image %s\n", s); n++; } }
  printf("images=%d\n", n);
  unsigned long (*ver)(void) = dlsym(b, "mpv_client_api_version");
  printf("mpv_client_api_version=%lu\n", ver());
  return 0;
}
