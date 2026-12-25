/* usb_wire.h - the computer's end of the USB wires, packet by packet (USB 2.0, chapter 8) */
#ifndef USB_WIRE_H
#define USB_WIRE_H

#include "rig.h"

#include <string.h>

enum { USB_PORT = NH_CHIP_PORT + 11, SILENCE = 0 };

/* The last packet from the device; its PID, or SILENCE */
static nh_msg said;
static int hears(void) {
    const nh_msg *m = bench_sending(b, USB_PORT);
    if (!m)
        return SILENCE;
    said = *m;
    CHECK(said.bit_ps == NH_USB_BIT_PS && !said.flags);
    bench_over(b, USB_PORT, true);
    return (int)(said.id & 0xff);
}

static void says(uint32_t pid, uint32_t token, const void *data, size_t n) {
    nh_msg m = {.id = pid | token << 8, .bit_ps = NH_USB_BIT_PS, .length = (uint8_t)n};
    if (n)
        memcpy(m.data, data, n);
    bench_tell(b, USB_PORT, &m);
}
static uint32_t to(uint32_t address, uint32_t endpoint) {
    return address | endpoint << 7;
}

/* Asks an endpoint for data; an answer is left without an acknowledge. */
static int asks(uint32_t address, uint32_t endpoint) {
    says(NH_USB_IN, to(address, endpoint), NULL, 0);
    return hears();
}
static void agrees(void) {
    says(NH_USB_ACK, 0, NULL, 0);
}
/* Sends data to an endpoint: `pid` is that of the token, NH_USB_OUT or NH_USB_SETUP. */
static int gives(uint32_t pid, uint32_t address, uint32_t endpoint, bool odd, const void *data, size_t n) {
    says(pid, to(address, endpoint), NULL, 0);
    CHECK(hears() == SILENCE);
    says(odd ? NH_USB_DATA1 : NH_USB_DATA0, 0, data, n);
    return hears();
}

static void line(nh_out dp, nh_out dm) {
    bench_wire(b, PIN_PA12, dp);
    bench_wire(b, PIN_PA11, dm);
}

#endif
