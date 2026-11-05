// Prints the licence each FFmpeg library reports about itself, and its configuration.
#include <libavcodec/avcodec.h>
#include <libavdevice/avdevice.h>
#include <libavfilter/avfilter.h>
#include <libavformat/avformat.h>
#include <libavutil/avutil.h>
#include <libswresample/swresample.h>
#include <libswscale/swscale.h>
#include <stdio.h>
#include <string.h>
int main(void) {
    printf("libavutil: %s\nlibavcodec: %s\nlibavformat: %s\nlibavfilter: %s\nlibavdevice: %s\nlibswscale: %s\nlibswresample: %s\n",
           avutil_license(), avcodec_license(), avformat_license(), avfilter_license(), avdevice_license(), swscale_license(), swresample_license());
    const char *conf = avcodec_configuration();
    printf("contains --enable-gpl: %s\ncontains --enable-nonfree: %s\ncontains --enable-version3: %s\n",
           strstr(conf, "--enable-gpl") ? "YES" : "no", strstr(conf, "--enable-nonfree") ? "YES" : "no", strstr(conf, "--enable-version3") ? "YES" : "no");
    return 0;
}
