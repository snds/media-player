/* Throwaway probe. Plays a file through the public libmpv client + software render API,
 * counts really rendered frames and hashes them.
 * usage: mpvprobe FILE OUT_PREFIX MODE [sid]
 *   MODE play  : play to the end, count frames
 *   MODE still=T : pause at T seconds, render one frame, write OUT_PREFIX.ppm
 *   MODE exact : no clock and no audio, nothing may be dropped. Tests decoding on its own, so a busy machine can't change the result.
 *   sid: "auto" or "no" (default auto)
 * Prints KEY=VALUE lines. Exit 0 if the file ended without an error. */
#include <mpv/client.h>
#include <mpv/render.h>
#include <pthread.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

#define W 1280
#define H 720
static pthread_mutex_t mu = PTHREAD_MUTEX_INITIALIZER;
static pthread_cond_t cv = PTHREAD_COND_INITIALIZER;
static int wake;
static void poke(void *ctx) { (void)ctx; pthread_mutex_lock(&mu); wake = 1; pthread_cond_signal(&cv); pthread_mutex_unlock(&mu); }
static void waitpoke(void) {
    struct timespec ts; clock_gettime(CLOCK_REALTIME, &ts); ts.tv_nsec += 100000000;
    if (ts.tv_nsec >= 1000000000) { ts.tv_sec++; ts.tv_nsec -= 1000000000; }
    pthread_mutex_lock(&mu);
    if (!wake) pthread_cond_timedwait(&cv, &mu, &ts);
    wake = 0; pthread_mutex_unlock(&mu);
}
static uint64_t fnv(const uint8_t *p, size_t stride) {
    uint64_t h = 14695981039346656037ULL;
    for (int y = 0; y < H; y++) { const uint8_t *r = p + y * stride;
        for (int x = 0; x < W * 4; x += 4) { h ^= r[x]; h *= 1099511628211ULL; h ^= r[x+1]; h *= 1099511628211ULL; h ^= r[x+2]; h *= 1099511628211ULL; } }
    return h;
}
static void prop(mpv_handle *m, const char *n) {
    char *s = mpv_get_property_string(m, n);
    printf("%s=%s\n", n, s ? s : "(unavailable)"); if (s) mpv_free(s);
}
#define MAXH 4096
int main(int argc, char **argv) {
    if (argc < 4) return 2;
    const char *file = argv[1], *out = argv[2], *mode = argv[3], *sid = argc > 4 ? argv[4] : "auto";
    int still = !strncmp(mode, "still=", 6);
    mpv_handle *m = mpv_create();
    if (!m) { puts("ERROR=mpv_create"); return 1; }
    mpv_set_option_string(m, "config", "no");
    mpv_set_option_string(m, "vo", "libmpv");
    mpv_set_option_string(m, "ao", "null");
    mpv_set_option_string(m, "hwdec", "no");
    mpv_set_option_string(m, "sid", sid);
    mpv_set_option_string(m, "embeddedfonts", "yes");
    mpv_set_option_string(m, "sub-font-provider", "none");
    if (still) { mpv_set_option_string(m, "start", mode + 6); mpv_set_option_string(m, "pause", "yes"); mpv_set_option_string(m, "hr-seek", "yes"); }
    if (!strcmp(mode, "exact")) { mpv_set_option_string(m, "untimed", "yes"); mpv_set_option_string(m, "framedrop", "no"); mpv_set_option_string(m, "aid", "no"); }
    int rc = mpv_initialize(m);
    if (rc < 0) { printf("ERROR=init %s\n", mpv_error_string(rc)); return 1; }
    mpv_request_log_messages(m, "warn");
    mpv_render_param cp[] = {{MPV_RENDER_PARAM_API_TYPE, (void *)MPV_RENDER_API_TYPE_SW}, {MPV_RENDER_PARAM_INVALID, NULL}};
    mpv_render_context *rcx;
    rc = mpv_render_context_create(&rcx, m, cp);
    if (rc < 0) { printf("ERROR=render_create %s\n", mpv_error_string(rc)); return 1; }
    mpv_render_context_set_update_callback(rcx, poke, NULL);
    mpv_set_wakeup_callback(m, poke, NULL);
    const char *cmd[] = {"loadfile", file, NULL};
    rc = mpv_command(m, cmd);
    if (rc < 0) { printf("ERROR=loadfile %s\n", mpv_error_string(rc)); return 1; }

    size_t stride = W * 4;
    uint8_t *buf = NULL; if (posix_memalign((void **)&buf, 64, stride * H)) return 1;
    int size[2] = {W, H}; const char *fmt = "rgb0";
    mpv_render_param rp[] = {{MPV_RENDER_PARAM_SW_SIZE, size}, {MPV_RENDER_PARAM_SW_FORMAT, (void *)fmt},
        {MPV_RENDER_PARAM_SW_STRIDE, &stride}, {MPV_RENDER_PARAM_SW_POINTER, buf}, {MPV_RENDER_PARAM_INVALID, NULL}};
    double fdrop = -1, vodrop = -1;
    long frames = 0, rerr = 0; int nh = 0, warn = 0, err = 0, done = 0, end_err = 0, ended = 0;
    uint64_t hashes[MAXH]; uint64_t order[MAXH]; int props_done = 0; double t0 = 0;
    struct timespec st; clock_gettime(CLOCK_MONOTONIC, &st);
    while (!done) {
        waitpoke();
        for (;;) {
            mpv_event *e = mpv_wait_event(m, 0);
            if (e->event_id == MPV_EVENT_NONE) break;
            if (e->event_id == MPV_EVENT_LOG_MESSAGE) { mpv_event_log_message *l = e->data;
                if (l->log_level <= MPV_LOG_LEVEL_ERROR) err++; else warn++;
                printf("LOG[%s/%s]: %s", l->level, l->prefix, l->text); }
            if (e->event_id == MPV_EVENT_END_FILE) { mpv_event_end_file *f = e->data; ended = 1;
                if (f->reason == MPV_END_FILE_REASON_ERROR) { end_err = f->error; printf("END_ERROR=%s\n", mpv_error_string(f->error)); }
                done = 1; }
        }
        uint64_t fl = mpv_render_context_update(rcx);
        if (fl & MPV_RENDER_UPDATE_FRAME) {
            rc = mpv_render_context_render(rcx, rp);
            if (rc < 0) { rerr++; continue; }
            frames++;
            /* Read while playing: these properties are gone once the file has ended. */
            mpv_get_property(m, "decoder-frame-drop-count", MPV_FORMAT_DOUBLE, &fdrop);
            mpv_get_property(m, "frame-drop-count", MPV_FORMAT_DOUBLE, &vodrop);
            uint64_t h = fnv(buf, stride); int seen = 0;
            if (frames <= MAXH) order[frames - 1] = h;
            for (int i = 0; i < nh; i++) if (hashes[i] == h) { seen = 1; break; }
            if (!seen && nh < MAXH) hashes[nh++] = h;
            if (!props_done) { props_done = 1;
                prop(m, "mpv-version"); prop(m, "ffmpeg-version"); prop(m, "video-codec");
                prop(m, "current-tracks/video/decoder-desc"); prop(m, "hwdec-current"); prop(m, "video-params/pixelformat");
                prop(m, "track-list/count"); prop(m, "current-tracks/sub/codec"); prop(m, "current-vo"); }
            if (still) {
                double tp = 0; mpv_get_property(m, "time-pos", MPV_FORMAT_DOUBLE, &tp); t0 = tp;
                char path[1024]; snprintf(path, sizeof path, "%s.ppm", out);
                FILE *f = fopen(path, "wb"); if (f) { fprintf(f, "P6\n%d %d\n255\n", W, H);
                    for (int y = 0; y < H; y++) for (int x = 0; x < W; x++) fwrite(buf + y * stride + x * 4, 1, 3, f); fclose(f); }
                printf("STILL_T=%.3f\nSTILL_HASH=%016llx\n", t0, (unsigned long long)h);
                const char *q[] = {"quit", NULL}; mpv_command(m, q);
            }
        }
        struct timespec now; clock_gettime(CLOCK_MONOTONIC, &now);
        if (now.tv_sec - st.tv_sec > 120) { puts("ERROR=timeout"); err++; break; }
    }
    printf("DECODER_DROPS=%.0f\nVO_DROPS=%.0f\n", fdrop, vodrop);
    printf("FRAMES_RENDERED=%ld\nDISTINCT_HASHES=%d\nRENDER_ERRORS=%ld\nLOG_WARN=%d\nLOG_ERROR=%d\nENDED=%d\nEND_ERROR_CODE=%d\n", frames, nh, rerr, warn, err, ended, end_err);
    uint64_t combo = 14695981039346656037ULL; for (int i = 0; i < nh; i++) { combo ^= hashes[i]; combo *= 1099511628211ULL; }
    printf("HASH_OF_DISTINCT=%016llx\n", (unsigned long long)combo);
    printf("FRAME_HASHES=");
    for (long i = 0; i < frames && i < MAXH; i++) printf("%016llx%s", (unsigned long long)order[i], i + 1 < frames ? "," : "");
    printf("\n");
    mpv_render_context_free(rcx);
    mpv_terminate_destroy(m);
    free(buf);
    return (rerr || end_err || frames == 0 || err) ? 1 : 0;
}
