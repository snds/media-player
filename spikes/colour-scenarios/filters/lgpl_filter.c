// Runs one raw frame through a filter graph in the LGPL FFmpeg libraries and writes the raw
// result. Needed because that build has no video encoder at all, so ffmpeg itself can't output
// frames. Input planes are tightly packed. Output is the format the graph ends in.
// usage: lgpl_filter W H IN_FMT TRC PRIM SPACE RANGE "FILTERS" OUT_FMT in.raw out.raw
#include <libavfilter/avfilter.h>
#include <libavfilter/buffersink.h>
#include <libavfilter/buffersrc.h>
#include <libavutil/imgutils.h>
#include <libavutil/mastering_display_metadata.h>
#include <libavutil/opt.h>
#include <libavutil/pixdesc.h>
#include <stdio.h>
#include <stdlib.h>

static void die(const char *what, int err) {
    char b[256] = "";
    if (err) av_strerror(err, b, sizeof b);
    fprintf(stderr, "ERROR %s: %s\n", what, b);
    exit(2);
}

int main(int argc, char **argv) {
    if (argc != 12) { fprintf(stderr, "bad args\n"); return 1; }
    int w = atoi(argv[1]), h = atoi(argv[2]);
    enum AVPixelFormat in_fmt = av_get_pix_fmt(argv[3]), out_fmt = av_get_pix_fmt(argv[9]);
    int trc = av_color_transfer_from_name(argv[4]);
    int prim = av_color_primaries_from_name(argv[5]);
    int space = av_color_space_from_name(argv[6]);
    int range = av_color_range_from_name(argv[7]);
    if (trc < 0 || prim < 0 || space < 0 || range < 0) die("colour names", 0);

    AVFrame *in = av_frame_alloc();
    in->format = in_fmt; in->width = w; in->height = h;
    in->color_trc = trc; in->color_primaries = prim; in->colorspace = space; in->color_range = range;
    if (av_frame_get_buffer(in, 0) < 0) die("frame", 0);
    FILE *f = fopen(argv[10], "rb");
    if (!f) die("open input", 0);
    const AVPixFmtDescriptor *d = av_pix_fmt_desc_get(in_fmt);
    for (int p = 0; p < av_pix_fmt_count_planes(in_fmt); p++) {
        int bytes = av_image_get_linesize(in_fmt, w, p);
        int rows = (p == 1 || p == 2) ? AV_CEIL_RSHIFT(h, d->log2_chroma_h) : h;
        for (int y = 0; y < rows; y++)
            if (fread(in->data[p] + y * in->linesize[p], 1, bytes, f) != (size_t)bytes) die("short input", 0);
    }
    fclose(f);
    // Optional ST 2086 and MaxCLL on the frame, as the decoder would attach them from SEI.
    const char *peak = getenv("MASTER_PEAK");
    if (peak) {
        AVMasteringDisplayMetadata *m = av_mastering_display_metadata_create_side_data(in);
        static const int xy[4][2] = {{34000, 16000}, {13250, 34500}, {7500, 3000}, {15635, 16450}}; // P3 D65
        for (int c = 0; c < 3; c++) { m->display_primaries[c][0] = av_make_q(xy[c][0], 50000); m->display_primaries[c][1] = av_make_q(xy[c][1], 50000); }
        m->white_point[0] = av_make_q(xy[3][0], 50000); m->white_point[1] = av_make_q(xy[3][1], 50000);
        m->max_luminance = av_make_q(atoi(peak), 1); m->min_luminance = av_make_q(1, 10000);
        m->has_primaries = m->has_luminance = 1;
        AVContentLightMetadata *l = av_content_light_metadata_create_side_data(in);
        l->MaxCLL = atoi(peak); l->MaxFALL = 400;
    }

    AVFilterGraph *g = avfilter_graph_alloc();
    AVFilterContext *src = NULL, *sink = NULL;
    char args[512];
    snprintf(args, sizeof args, "video_size=%dx%d:pix_fmt=%d:time_base=1/25:colorspace=%d:range=%d",
             w, h, in_fmt, space, range);
    int e = avfilter_graph_create_filter(&src, avfilter_get_by_name("buffer"), "in", args, NULL, g);
    if (e < 0) die("buffer", e);
    sink = avfilter_graph_alloc_filter(g, avfilter_get_by_name("buffersink"), "out");
    if (!sink) die("sink", 0);
    av_opt_set(sink, "pixel_formats", argv[9], AV_OPT_SEARCH_CHILDREN);
    if ((e = avfilter_init_str(sink, NULL)) < 0) die("sink init", e);
    AVFilterInOut *o = avfilter_inout_alloc(), *i = avfilter_inout_alloc();
    o->name = av_strdup("in"); o->filter_ctx = src;
    i->name = av_strdup("out"); i->filter_ctx = sink;
    if ((e = avfilter_graph_parse_ptr(g, argv[8], &i, &o, NULL)) < 0) die("parse", e);
    if ((e = avfilter_graph_config(g, NULL)) < 0) die("config", e);
    if ((e = av_buffersrc_add_frame(src, in)) < 0) die("add frame", e);
    if ((e = av_buffersrc_add_frame(src, NULL)) < 0) die("flush", e);
    AVFrame *out = av_frame_alloc();
    if ((e = av_buffersink_get_frame(sink, out)) < 0) die("get frame", e);
    f = fopen(argv[11], "wb");
    d = av_pix_fmt_desc_get(out->format);
    for (int p = 0; p < av_pix_fmt_count_planes(out->format); p++) {
        int bytes = av_image_get_linesize(out->format, out->width, p);
        int rows = (p == 1 || p == 2) ? AV_CEIL_RSHIFT(out->height, d->log2_chroma_h) : out->height;
        for (int y = 0; y < rows; y++) fwrite(out->data[p] + y * out->linesize[p], 1, bytes, f);
    }
    fclose(f);
    printf("out %s %dx%d trc=%s prim=%s space=%s range=%s\n", av_get_pix_fmt_name(out->format), out->width, out->height,
           av_color_transfer_name(out->color_trc), av_color_primaries_name(out->color_primaries),
           av_color_space_name(out->colorspace), av_color_range_name(out->color_range));
    return 0;
}
