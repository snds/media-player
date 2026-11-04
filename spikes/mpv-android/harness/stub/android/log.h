/* Host-only stand-in so Media3's JNI wrapper compiles on macOS. Not used on Android. */
#include <stdio.h>
#define ANDROID_LOG_ERROR 6
#define ANDROID_LOG_DEBUG 3
#define __android_log_print(prio, tag, ...) (fprintf(stderr, __VA_ARGS__), fputc('\n', stderr))
