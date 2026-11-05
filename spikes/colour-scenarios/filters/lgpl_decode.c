// Decodes the first frame of a file with the LGPL FFmpeg libraries, writes its planes raw and
// prints the colour tags and side data the decoder attached. usage: lgpl_decode in out.raw
#include <libavcodec/avcodec.h>
#include <libavformat/avformat.h>
#include <libavutil/imgutils.h>
#include <libavutil/pixdesc.h>
#include <stdio.h>

int main(int argc, char **argv) {
    AVFormatContext *fc = NULL;
    if (avformat_open_input(&fc, argv[1], NULL, NULL) < 0 || avformat_find_stream_info(fc, NULL) < 0) return 2;
    int si = av_find_best_stream(fc, AVMEDIA_TYPE_VIDEO, -1, -1, NULL, 0);
    AVStream *st = fc->streams[si];
    const AVCodec *c = avcodec_find_decoder(st->codecpar->codec_id);
    AVCodecContext *cc = avcodec_alloc_context3(c);
    avcodec_parameters_to_context(cc, st->codecpar);
    cc->thread_count = 1;
    if (avcodec_open2(cc, c, NULL) < 0) return 3;
    AVPacket *pkt = av_packet_alloc();
    AVFrame *f = av_frame_alloc();
    int got = 0;
    while (!got && av_read_frame(fc, pkt) >= 0) {
        if (pkt->stream_index == si && avcodec_send_packet(cc, pkt) >= 0)
            got = avcodec_receive_frame(cc, f) >= 0;
        av_packet_unref(pkt);
    }
    if (!got) { avcodec_send_packet(cc, NULL); got = avcodec_receive_frame(cc, f) >= 0; }
    if (!got) return 4;
    printf("frame %s %dx%d trc=%s prim=%s space=%s range=%s\n", av_get_pix_fmt_name(f->format), f->width, f->height,
           av_color_transfer_name(f->color_trc), av_color_primaries_name(f->color_primaries),
           av_color_space_name(f->colorspace), av_color_range_name(f->color_range));
    for (int i = 0; i < f->nb_side_data; i++) printf("frame side data: %s\n", av_frame_side_data_name(f->side_data[i]->type));
    FILE *o = fopen(argv[2], "wb");
    const AVPixFmtDescriptor *d = av_pix_fmt_desc_get(f->format);
    for (int p = 0; p < av_pix_fmt_count_planes(f->format); p++) {
        int bytes = av_image_get_linesize(f->format, f->width, p);
        int rows = (p == 1 || p == 2) ? AV_CEIL_RSHIFT(f->height, d->log2_chroma_h) : f->height;
        for (int y = 0; y < rows; y++) fwrite(f->data[p] + y * f->linesize[p], 1, bytes, o);
    }
    fclose(o);
    return 0;
}
