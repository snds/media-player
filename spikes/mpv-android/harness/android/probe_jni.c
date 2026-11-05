/* Throwaway. Runs the same probe as the Mac dry run (mpvprobe.c) inside an Android app, and reports what is mapped. */
#include <dlfcn.h>
#include <jni.h>
#include <link.h>
#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <libavcodec/avcodec.h>
#include <libavfilter/avfilter.h>
#include <libavformat/avformat.h>
#include <libavutil/avutil.h>
#include <libswresample/swresample.h>
#include <libswscale/swscale.h>
/* Same probe source as the Mac. Its output goes to a per-run file. Never freopen(stdout) here: that frees fd 1 for a moment,
 * another thread can take it, and Android's fdsan then aborts the process (seen in a test run). */
static __thread FILE *probe_out;
#define main mpvprobe_main
#define printf(...) fprintf(probe_out, __VA_ARGS__)
#define puts(s) fprintf(probe_out, "%s\n", (s))
#include "../mpvprobe.c"
#undef puts
#undef printf
#undef main

#define J(n) Java_design_snds_spike_mpv_Native_##n

JNIEXPORT jint JNICALL J(probe)(JNIEnv *e, jclass c, jstring file, jstring pre, jstring mode, jstring sid, jstring log) {
    const char *f = (*e)->GetStringUTFChars(e, file, 0), *p = (*e)->GetStringUTFChars(e, pre, 0),
               *m = (*e)->GetStringUTFChars(e, mode, 0), *s = (*e)->GetStringUTFChars(e, sid, 0), *l = (*e)->GetStringUTFChars(e, log, 0);
    probe_out = fopen(l, "w");
    if (!probe_out) return -100;
    setvbuf(probe_out, NULL, _IOLBF, 0);
    char *argv[] = {"mpvprobe", (char *)f, (char *)p, (char *)m, (char *)s, NULL};
    int rc = mpvprobe_main(5, argv);
    fclose(probe_out);
    return rc;
}

JNIEXPORT jstring JNICALL J(licences)(JNIEnv *e, jclass c) {
    char b[4096];
    snprintf(b, sizeof b, "LICENCE libavutil %u: %s\nLICENCE libavcodec %u: %s\nLICENCE libavformat %u: %s\nLICENCE libavfilter %u: %s\n"
        "LICENCE libswscale %u: %s\nLICENCE libswresample %u: %s\nCONFIGURATION %.1500s\nFFMPEG_VERSION %s\nMPV_API %lu",
        avutil_version(), avutil_license(), avcodec_version(), avcodec_license(), avformat_version(), avformat_license(),
        avfilter_version(), avfilter_license(), swscale_version(), swscale_license(), swresample_version(), swresample_license(),
        avcodec_configuration(), av_version_info(), mpv_client_api_version());
    return (*e)->NewStringUTF(e, b);
}

JNIEXPORT jstring JNICALL J(decoders)(JNIEnv *e, jclass c) {
    static const char *n[] = {"vc1", "wmv3", "mpeg2video", "h264", "ac3", "eac3", "truehd", "dca", NULL};
    char b[512]; int p = 0;
    p += snprintf(b + p, sizeof b - p, "DECODERS");
    for (int i = 0; n[i]; i++) p += snprintf(b + p, sizeof b - p, " %s=%s", n[i], avcodec_find_decoder_by_name(n[i]) ? "present" : "absent");
    return (*e)->NewStringUTF(e, b);
}

static int want(const char *s) {
    return s && (strstr(s, "libav") || strstr(s, "libsw") || strstr(s, "libmpv") || strstr(s, "libffmpegJNI") || strstr(s, "libmpvprobe"));
}
struct out { char *b; size_t n, cap; };
static void add(struct out *o, const char *fmt, ...) {
    va_list a; va_start(a, fmt); int w = vsnprintf(o->b + o->n, o->cap - o->n, fmt, a); va_end(a);
    if (w > 0 && (size_t)w < o->cap - o->n) o->n += w;
}
static int phdr(struct dl_phdr_info *i, size_t sz, void *d) {
    if (want(i->dlpi_name)) add(d, "DL %s base=%p\n", i->dlpi_name, (void *)i->dlpi_addr);
    return 0;
}
JNIEXPORT jstring JNICALL J(mapped)(JNIEnv *e, jclass c) {
    struct out o = {malloc(65536), 0, 65536};
    dl_iterate_phdr(phdr, &o);
    /* Library files in the APK show as base.apk at an offset, so count executable mappings per name and per offset. */
    FILE *m = fopen("/proc/self/maps", "r"); char line[1024];
    while (m && fgets(line, sizeof line, m))
        if (strstr(line, "r-xp") && (want(line) || strstr(line, "base.apk"))) add(&o, "MAP %s", line);
    if (m) fclose(m);
    /* Which file answers for an FFmpeg name, asked of each user. Each search covers that library and what it depends on. */
    static const char *lib[] = {"libffmpegJNI.so", "libmpv.so", NULL};
    static const char *sym[] = {"avcodec_send_packet", "avcodec_receive_frame", "av_malloc", "swr_convert", NULL};
    for (int i = 0; lib[i]; i++) {
        void *h = dlopen(lib[i], RTLD_NOW | RTLD_NOLOAD);
        add(&o, "HANDLE %s %s\n", lib[i], h ? "loaded" : dlerror());
        for (int j = 0; h && sym[j]; j++) {
            void *a = dlsym(h, sym[j]); Dl_info inf = {0};
            if (a) dladdr(a, &inf);
            add(&o, "SYM %s %s addr=%p file=%s\n", lib[i], sym[j], a, inf.dli_fname ? inf.dli_fname : "?");
        }
    }
    jstring r = (*e)->NewStringUTF(e, o.b);
    free(o.b);
    return r;
}
