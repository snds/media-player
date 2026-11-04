/* Prints what each FFmpeg library and libmpv report about themselves. */
#include <libavcodec/avcodec.h>
#include <libavfilter/avfilter.h>
#include <libavformat/avformat.h>
#include <libavutil/avutil.h>
#include <libswresample/swresample.h>
#include <libswscale/swscale.h>
#include <mpv/client.h>
#include <stdio.h>
int main(void) {
  printf("libavutil %u: %s\nlibavcodec %u: %s\nlibavformat %u: %s\nlibavfilter %u: %s\nlibswscale %u: %s\nlibswresample %u: %s\n",
    avutil_version(), avutil_license(), avcodec_version(), avcodec_license(), avformat_version(), avformat_license(),
    avfilter_version(), avfilter_license(), swscale_version(), swscale_license(), swresample_version(), swresample_license());
  printf("configuration: %s\n", avcodec_configuration());
  printf("mpv_client_api_version: %lu (libmpv has no licence call; see mpv-options.txt)\n", mpv_client_api_version());
  return 0;
}
