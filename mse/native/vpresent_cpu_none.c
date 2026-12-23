#include "vpresent_impl.h"

/* Android: pictures reach the Surface from MediaCodec only. */
void vp_cpu_destroy(VpCpu *cpu)
{
    (void)cpu;
}

int vp_cpu_show(VPresenter *presenter, const struct AVFrame *frame, VpColor color)
{
    (void)presenter;
    (void)frame;
    (void)color;
    return VP_FAIL;
}

void vp_cpu_flush(VPresenter *presenter)
{
    (void)presenter;
}

int vp_cpu_snapshot(VPresenter *presenter, uint32_t *xrgb, int cap_px, int *width, int *height)
{
    (void)presenter;
    (void)xrgb;
    (void)cap_px;
    (void)width;
    (void)height;
    return 0;
}
