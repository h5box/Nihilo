/* usb_host.h - the other end of a USB cable, a packet at a time, for a device with this address. */
#ifndef USB_HOST_H
#define USB_HOST_H

#include <string.h>

#include "rig.h"

enum { PORT = NH_CHIP_PORT + 19 };

/* What a test does while a packet is on the way */
static void host_waits(nh_time t);

static void says(uint32_t id, const void *data, int length) {
    nh_msg m = {.id = id, .bit_ps = NH_USB_BIT_PS, .length = (uint8_t)length};
    if (length)
        memcpy(m.data, data, (size_t)length);
    bench_tell(b, PORT, &m);
}
static uint32_t token(uint32_t pid, uint32_t to, uint32_t endpoint) {
    return pid | to << 8 | endpoint << 15;
}
/* What the device answers, 0 for nothing; it is over after that. */
static uint32_t address = 5;
static nh_msg reply;
static uint32_t answer(void) {
    const nh_msg *m = bench_sending(b, PORT);
    if (!m)
        return 0;
    reply = *m;
    host_waits(3 * NH_US);
    bench_over(b, PORT, true);
    return reply.id;
}
static uint32_t gives(uint32_t pid, uint32_t endpoint, bool odd, const void *data, int length) {
    says(token(pid, address, endpoint), NULL, 0);
    says(odd ? NH_USB_DATA1 : NH_USB_DATA0, data, length);
    return answer();
}
static uint32_t fetches(uint32_t endpoint) {
    says(token(NH_USB_IN, address, endpoint), NULL, 0);
    return answer();
}
static void frame(uint32_t number) {
    says(NH_USB_SOF | number << 8, NULL, 0);
}

#endif
