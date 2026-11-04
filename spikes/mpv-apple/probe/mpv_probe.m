// Headless libmpv probe. Written for this spike against libmpv's public headers only.
// Usage: mpv_probe <mode> <file> [seconds] [ppm path]
//   info   prints versions, licence and whether decoders exist. Plays nothing.
//   sw     vo=libmpv with the software render API. Real pixels land in our buffer and get checked.
//   gles   vo=libmpv with the OpenGL render API on an OpenGL ES 3 offscreen framebuffer. Pixels read back and checked.
//   metal  vo=gpu-next, Vulkan through MoltenVK, drawing to a CAMetalLayer that's on no screen. Counts drawables
//          acquired, and checks the pixels of every twelfth one. Those are the counts this mode reports.
// Software decoding (hwdec=no) and a null audio output in every mode.
#import <Foundation/Foundation.h>
#import <QuartzCore/QuartzCore.h>
#import <Metal/Metal.h>
#import <OpenGLES/EAGL.h>
#import <OpenGLES/ES3/gl.h>
#include <dlfcn.h>
#include <mpv/client.h>
#include <mpv/render.h>
#include <mpv/render_gl.h>
#include <pthread.h>

extern const char *avcodec_configuration(void);
extern const char *avcodec_license(void);

static pthread_mutex_t lock = PTHREAD_MUTEX_INITIALIZER;
static pthread_cond_t cond = PTHREAD_COND_INITIALIZER;
static int wake;
static void signal_main(void *unused) {
    pthread_mutex_lock(&lock); wake = 1; pthread_cond_signal(&cond); pthread_mutex_unlock(&lock);
}
static double now(void) {
    struct timespec t; clock_gettime(CLOCK_MONOTONIC, &t); return t.tv_sec + t.tv_nsec / 1e9;
}
static void check(int rc, const char *what) {
    if (rc < 0) { printf("ERROR %s: %s\n", what, mpv_error_string(rc)); exit(3); }
}
static void print_prop(mpv_handle *m, const char *name) {
    char *v = mpv_get_property_string(m, name);
    printf("%s: %s\n", name, v ? v : "(unavailable)");
    if (v) mpv_free(v);
}

// Pixel checks: a frame counts as "real" only if it isn't flat. "changed" counts frames that differ from the one before.
typedef struct { long frames, real, changed; uint64_t last; double luma_sum; } stats_t;
static void look_at(stats_t *s, const uint8_t *px, int w, int h, size_t stride) {
    uint64_t hash = 1469598103934665603ULL; long sum = 0, n = 0; int lo = 255, hi = 0;
    for (int y = 0; y < h; y += 7) {
        const uint8_t *row = px + y * stride;
        for (int x = 0; x < w; x += 3) {
            int g = row[x * 4 + 1];
            hash = (hash ^ row[x * 4]) * 1099511628211ULL;
            hash = (hash ^ g) * 1099511628211ULL;
            hash = (hash ^ row[x * 4 + 2]) * 1099511628211ULL;
            sum += g; n++; if (g < lo) lo = g; if (g > hi) hi = g;
        }
    }
    s->frames++;
    if (hi - lo > 32) s->real++;
    if (s->frames > 1 && hash != s->last) s->changed++;
    s->last = hash; s->luma_sum += (double)sum / n;
}
static void write_ppm(const char *path, const uint8_t *px, int w, int h, size_t stride, int flip) {
    FILE *f = fopen(path, "wb"); if (!f) return;
    fprintf(f, "P6\n%d %d\n255\n", w, h);
    for (int y = 0; y < h; y++) {
        const uint8_t *row = px + (flip ? h - 1 - y : y) * stride;
        for (int x = 0; x < w; x++) fwrite(row + x * 4, 1, 3, f);
    }
    fclose(f);
}
// Metal path: MoltenVK asks this layer for each drawable, so we count them. When the next one is requested the last has
// been handed to the display, so a sample of them gets blitted into our own shared buffer and checked.
@interface CountingLayer : CAMetalLayer
@property (atomic) long drawables;
@property (atomic) stats_t pixels;
@property (atomic) id<CAMetalDrawable> previous;
@property (nonatomic) id<MTLCommandQueue> queue;
@property (nonatomic) const char *ppm;
@end
@implementation CountingLayer
- (id<CAMetalDrawable>)nextDrawable {
    id<CAMetalDrawable> prev = self.previous;
    long n = self.drawables;
    if (prev && n % 12 == 0) [self sample:prev.texture];
    id<CAMetalDrawable> d = [super nextDrawable];
    self.previous = d;
    self.drawables = n + 1;
    return d;
}
- (void)sample:(id<MTLTexture>)t {
    static int told;
    if (!told++) printf("drawable: %lux%lu pixelFormat=%lu framebufferOnly=%d\n", (unsigned long)t.width, (unsigned long)t.height, (unsigned long)t.pixelFormat, self.framebufferOnly);
    int ten = t.pixelFormat == MTLPixelFormatBGR10A2Unorm;
    if (self.framebufferOnly || (!ten && t.pixelFormat != MTLPixelFormatBGRA8Unorm && t.pixelFormat != MTLPixelFormatBGRA8Unorm_sRGB)) return;
    size_t stride = t.width * 4;
    id<MTLBuffer> b = [t.device newBufferWithLength:stride * t.height options:MTLResourceStorageModeShared];
    id<MTLCommandBuffer> cb = [self.queue commandBuffer];
    id<MTLBlitCommandEncoder> e = [cb blitCommandEncoder];
    [e copyFromTexture:t sourceSlice:0 sourceLevel:0 sourceOrigin:MTLOriginMake(0, 0, 0) sourceSize:MTLSizeMake(t.width, t.height, 1)
              toBuffer:b destinationOffset:0 destinationBytesPerRow:stride destinationBytesPerImage:stride * t.height];
    [e endEncoding]; [cb commit]; [cb waitUntilCompleted];
    if (cb.status != MTLCommandBufferStatusCompleted) { printf("blit failed: %s\n", cb.error.description.UTF8String); return; }
    uint32_t *p = b.contents;  // to 8-bit red, green, blue for the check; the top 8 bits of each channel are enough
    for (size_t i = 0; i < t.width * t.height; i++) {
        uint32_t v = p[i], r, g, bl;
        if (ten) { r = (v >> 22) & 255; g = (v >> 12) & 255; bl = (v >> 2) & 255; }
        else { bl = v & 255; g = (v >> 8) & 255; r = (v >> 16) & 255; }
        p[i] = r | g << 8 | bl << 16;
    }
    stats_t st = self.pixels;
    look_at(&st, b.contents, (int)t.width, (int)t.height, stride);
    self.pixels = st;
    if (self.ppm && st.frames == 8) write_ppm(self.ppm, b.contents, (int)t.width, (int)t.height, stride, 0);
}
@end
static void *gl_addr(void *ctx, const char *name) { return dlsym(RTLD_DEFAULT, name); }

int main(int argc, char **argv) { @autoreleasepool {
    setvbuf(stdout, NULL, _IOLBF, 0);
    if (argc < 3) { puts("usage: mpv_probe info|sw|gles|metal file [seconds] [ppm]"); return 2; }
    const char *mode = argv[1], *file = argv[2];
    double limit = argc > 3 ? atof(argv[3]) : 12;
    const char *ppm = argc > 4 ? argv[4] : NULL;
    int sw = !strcmp(mode, "sw"), gles = !strcmp(mode, "gles"), metal = !strcmp(mode, "metal");

    setlocale(LC_NUMERIC, "C");
    mpv_handle *m = mpv_create();
    if (!m) { puts("ERROR mpv_create failed"); return 3; }
    mpv_set_option_string(m, "config", "no");
    mpv_set_option_string(m, "terminal", "no");
    mpv_set_option_string(m, "hwdec", "no");
    mpv_set_option_string(m, "ao", "null");
    mpv_set_option_string(m, "pause", "no");

    CountingLayer *layer = nil;
    if (metal) {
        id<MTLDevice> dev = MTLCreateSystemDefaultDevice();
        printf("metal device: %s\n", dev ? dev.name.UTF8String : "(none)");
        if (!dev) { puts("RESULT mode=metal no Metal device"); return 4; }
        layer = [CountingLayer layer];
        layer.queue = [dev newCommandQueue]; layer.ppm = ppm;
        layer.device = dev; layer.frame = CGRectMake(0, 0, 1280, 720); layer.drawableSize = CGSizeMake(1280, 720);
        layer.pixelFormat = MTLPixelFormatBGRA8Unorm;
        int64_t wid = (int64_t)(intptr_t)layer;
        mpv_set_option(m, "wid", MPV_FORMAT_INT64, &wid);
        mpv_set_option_string(m, "vo", "gpu-next");
        mpv_set_option_string(m, "gpu-api", "vulkan");
        mpv_set_option_string(m, "gpu-context", "moltenvk");
    } else if (sw || gles) {
        mpv_set_option_string(m, "vo", "libmpv");
    } else {
        mpv_set_option_string(m, "vo", "null");
    }
    mpv_request_log_messages(m, getenv("PROBE_LOG") ? getenv("PROBE_LOG") : "warn");
    check(mpv_initialize(m), "mpv_initialize");

    print_prop(m, "mpv-version");
    print_prop(m, "ffmpeg-version");
    print_prop(m, "libass-version");
    print_prop(m, "mpv-configuration");
    printf("avcodec_license: %s\n", avcodec_license());
    printf("avcodec_configuration has --enable-gpl: %s\n", strstr(avcodec_configuration(), "--enable-gpl") ? "YES" : "no");
    printf("avcodec_configuration has --enable-nonfree: %s\n", strstr(avcodec_configuration(), "--enable-nonfree") ? "YES" : "no");
    printf("avcodec_configuration has --enable-version3: %s\n", strstr(avcodec_configuration(), "--enable-version3") ? "yes" : "no");
    char *dl = mpv_get_property_string(m, "decoder-list");
    if (dl) {
        const char *want[] = {"\"codec\":\"vc1\"", "\"codec\":\"wmv3\"", "\"codec\":\"mpeg2video\"", "\"codec\":\"truehd\""};
        for (int i = 0; i < 4; i++) printf("decoder-list contains %s: %s\n", want[i], strstr(dl, want[i]) ? "yes" : "no");
        mpv_free(dl);
    }
    if (!strcmp(mode, "info")) { mpv_terminate_destroy(m); return 0; }

    mpv_render_context *rc = NULL;
    EAGLContext *gl = nil; GLuint fbo = 0, rb = 0;
    if (sw) {
        mpv_render_param p[] = {{MPV_RENDER_PARAM_API_TYPE, (void *)MPV_RENDER_API_TYPE_SW}, {0}};
        check(mpv_render_context_create(&rc, m, p), "render context (software)");
    } else if (gles) {
        gl = [[EAGLContext alloc] initWithAPI:kEAGLRenderingAPIOpenGLES3];
        if (!gl || ![EAGLContext setCurrentContext:gl]) { puts("RESULT mode=gles could not create OpenGL ES 3 context"); return 4; }
        printf("gl renderer: %s, %s\n", glGetString(GL_RENDERER), glGetString(GL_VERSION));
        glGenFramebuffers(1, &fbo); glBindFramebuffer(GL_FRAMEBUFFER, fbo);
        glGenRenderbuffers(1, &rb); glBindRenderbuffer(GL_RENDERBUFFER, rb);
        glRenderbufferStorage(GL_RENDERBUFFER, GL_RGBA8, 1280, 720);
        glFramebufferRenderbuffer(GL_FRAMEBUFFER, GL_COLOR_ATTACHMENT0, GL_RENDERBUFFER, rb);
        mpv_opengl_init_params ip = {.get_proc_address = gl_addr};
        mpv_render_param p[] = {{MPV_RENDER_PARAM_API_TYPE, (void *)MPV_RENDER_API_TYPE_OPENGL},
                                {MPV_RENDER_PARAM_OPENGL_INIT_PARAMS, &ip}, {0}};
        check(mpv_render_context_create(&rc, m, p), "render context (OpenGL ES)");
    }
    if (rc) mpv_render_context_set_update_callback(rc, signal_main, NULL);
    mpv_set_wakeup_callback(m, signal_main, NULL);

    const char *cmd[] = {"loadfile", file, NULL};
    check(mpv_command(m, cmd), "loadfile");

    const int W = 1280, H = 720; size_t stride = W * 4;
    uint8_t *buf = calloc(H, stride);
    stats_t s = {0};
    int warns = 0, errors = 0, ended = 0, end_reason = -1, end_err = 0, started = 0, wrote = 0;
    double t0 = now(), tstart = 0;
    char *codec = NULL, *hw = NULL, *pf = NULL, *vo = NULL; double last_pos = -1;
    int64_t dw = 0, dh = 0, vo_drop = -1, dec_drop = -1, delayed = -1, mistimed = -1, frame_no = -1;
    double est_fps = 0;

    while (!ended && now() - t0 < limit) {
        pthread_mutex_lock(&lock);
        if (!wake) {
            struct timespec ts; clock_gettime(CLOCK_REALTIME, &ts);
            ts.tv_nsec += 50000000; if (ts.tv_nsec >= 1000000000) { ts.tv_sec++; ts.tv_nsec -= 1000000000; }
            pthread_cond_timedwait(&cond, &lock, &ts);
        }
        wake = 0;
        pthread_mutex_unlock(&lock);

        while (1) {
            mpv_event *e = mpv_wait_event(m, 0);
            if (e->event_id == MPV_EVENT_NONE) break;
            if (e->event_id == MPV_EVENT_LOG_MESSAGE) {
                mpv_event_log_message *l = e->data;
                if (l->log_level <= MPV_LOG_LEVEL_ERROR) errors++; else warns++;
                printf("mpv[%s/%s]: %s", l->level, l->prefix, l->text);
            } else if (e->event_id == MPV_EVENT_FILE_LOADED) {
                started = 1; tstart = now();
            } else if (e->event_id == MPV_EVENT_END_FILE) {
                mpv_event_end_file *ef = e->data;
                end_reason = ef->reason; end_err = ef->error; ended = 1;
            }
        }
        if (started) {
            double pos = 0;
            if (mpv_get_property(m, "time-pos", MPV_FORMAT_DOUBLE, &pos) >= 0 && pos >= 0) last_pos = pos;
#define KEEP(var, prop) if (!var) var = mpv_get_property_string(m, prop)
            mpv_get_property(m, "frame-drop-count", MPV_FORMAT_INT64, &vo_drop);
            mpv_get_property(m, "decoder-frame-drop-count", MPV_FORMAT_INT64, &dec_drop);
            mpv_get_property(m, "vo-delayed-frame-count", MPV_FORMAT_INT64, &delayed);
            mpv_get_property(m, "mistimed-frame-count", MPV_FORMAT_INT64, &mistimed);
            { double f = 0; if (mpv_get_property(m, "estimated-vf-fps", MPV_FORMAT_DOUBLE, &f) >= 0 && f > 0) est_fps = f; }
            { int64_t n = 0; if (mpv_get_property(m, "estimated-frame-number", MPV_FORMAT_INT64, &n) >= 0 && n > frame_no) frame_no = n; }
            KEEP(codec, "video-codec"); KEEP(hw, "hwdec-current"); KEEP(pf, "video-params/pixelformat"); KEEP(vo, "current-vo");
            mpv_get_property(m, "video-params/w", MPV_FORMAT_INT64, &dw);
            mpv_get_property(m, "video-params/h", MPV_FORMAT_INT64, &dh);
        }
        if (rc && (mpv_render_context_update(rc) & MPV_RENDER_UPDATE_FRAME)) {
            if (sw) {
                int size[2] = {W, H};
                mpv_render_param p[] = {{MPV_RENDER_PARAM_SW_SIZE, size}, {MPV_RENDER_PARAM_SW_FORMAT, "rgb0"},
                                        {MPV_RENDER_PARAM_SW_STRIDE, &stride}, {MPV_RENDER_PARAM_SW_POINTER, buf}, {0}};
                int r = mpv_render_context_render(rc, p);
                if (r < 0) { printf("render error: %s\n", mpv_error_string(r)); errors++; }
            } else {
                mpv_opengl_fbo f = {.fbo = (int)fbo, .w = W, .h = H};
                int flip = 0;
                mpv_render_param p[] = {{MPV_RENDER_PARAM_OPENGL_FBO, &f}, {MPV_RENDER_PARAM_FLIP_Y, &flip}, {0}};
                int r = mpv_render_context_render(rc, p);
                if (r < 0) { printf("render error: %s\n", mpv_error_string(r)); errors++; }
                glBindFramebuffer(GL_FRAMEBUFFER, fbo);
                glReadPixels(0, 0, W, H, GL_RGBA, GL_UNSIGNED_BYTE, buf);
                GLenum ge = glGetError(); if (ge) { printf("gl error 0x%x\n", ge); errors++; }
            }
            look_at(&s, buf, W, H, stride);
            if (ppm && !wrote && s.frames >= 24) { write_ppm(ppm, buf, W, H, stride, 0); wrote = 1; }
        }
    }

    if (metal) { s = layer.pixels; printf("drawables_acquired=%ld sampled_pixels: checked=%ld not_flat=%ld changed=%ld\n", layer.drawables, s.frames, s.real, s.changed); }
    printf("RESULT mode=%s file=%s vo=%s codec=\"%s\" hwdec=%s pixfmt=%s size=%lldx%lld "
           "frames_rendered=%ld frames_not_flat=%ld frames_changed=%ld mean_luma=%.1f "
           "highest_frame_number=%lld last_time_pos=%.3f wall=%.2fs vo_drops=%lld decoder_drops=%lld vo_delayed=%lld mistimed=%lld est_fps=%.3f "
           "warnings=%d errors=%d ended=%d end_reason=%d end_error=\"%s\"\n",
           mode, file, vo ? vo : "?", codec ? codec : "?", hw ? hw : "?", pf ? pf : "?", dw, dh,
           s.frames, s.real, s.changed, s.frames ? s.luma_sum / s.frames : 0.0,
           frame_no, last_pos, started ? now() - tstart : 0.0, vo_drop, dec_drop, delayed, mistimed, est_fps,
           warns, errors, ended, end_reason, end_err < 0 ? mpv_error_string(end_err) : "none");
    if (rc) mpv_render_context_free(rc);
    mpv_terminate_destroy(m);
    return 0;
}}
