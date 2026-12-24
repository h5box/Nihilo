/* usb.c - the serial port that the chip is to a computer (TRM chapter 30). The hardware talks to the
 * computer by itself; a program has two buffers of 64 bytes. The computer waits while the one with
 * what it has sent is not empty, so nothing gets lost and no interrupt is needed. */
#include "hal.h"
#include "hal_usb.h"
#include "irq.h"

#define PATIENCE_US 20000u
#define FRAME_US 1100u /* one a millisecond, and some room */

static bool deaf; /* the computer did not fetch the last packet in time */
static bool there;

void hal_usb_init(hal_usb port) {
    (void)port; /* there is only this pair of pins */
    /* No reset of the unit: after a restart by the computer it still holds the connection. */
    SYSTEM_PERIP_CLK_EN0 |= PERIP_USB;
    SYSTEM_PERIP_RST_EN0 &= ~PERIP_USB;
    USB_CONF0 = (USB_CONF0 & ~PAD_PULL_OVERRIDE) | DP_PULLUP | USB_PAD_ENABLE;
    deaf = false;
}

/* USB 2.0, 7.1.7.3: 2.5 us without the pull-up and the port takes the device for gone. A true port looks
 * once in some milliseconds. */
void hal_usb_replug(hal_usb port) {
    (void)port;
    USB_CONF0 = (USB_CONF0 & ~DP_PULLUP) | PAD_PULL_OVERRIDE;
    hal_delay_us(10000);
    USB_CONF0 = (USB_CONF0 & ~PAD_PULL_OVERRIDE) | DP_PULLUP;
}

static bool room(void) {
    uint32_t since = hal_micros();
    while (!(USB_EP1_CONF & USB_IN_FREE)) {
        if (deaf || hal_micros() - since > PATIENCE_US) {
            deaf = true;
            return false;
        }
    }
    deaf = false;
    return true;
}

int hal_usb_write(hal_usb port, const void *data, size_t n) {
    (void)port;
    const uint8_t *bytes = data;
    if (!n)
        return 0;
    for (size_t i = 0; i < n; i++) {
        if (!room())
            return HAL_ETIMEOUT;
        USB_EP1 = bytes[i];
    }
    /* A full packet has gone by itself. The computer takes it for the end of a text only after a shorter
     * one, so an empty one follows. */
    if (!room())
        return HAL_ETIMEOUT;
    USB_EP1_CONF = USB_WR_DONE;
    return 0;
}

int hal_usb_puts(hal_usb port, const char *text) {
    size_t n = 0;
    while (text[n])
        n++;
    return hal_usb_write(port, text, n);
}

int hal_usb_get(hal_usb port) {
    (void)port;
    return USB_EP1_CONF & USB_OUT_AVAIL ? (int)(USB_EP1 & 0xff) : -1;
}

/* A computer begins a frame every millisecond, a charger never does. */
bool hal_usb_connected(hal_usb port) {
    (void)port;
    USB_INT_CLR = USB_SOF;
    uint32_t since = hal_micros();
    while (!(USB_INT_RAW & USB_SOF)) {
        if (hal_micros() - since > FRAME_US) {
            there = false;
            return false;
        }
    }
    /* One that has just come has not had the time yet to fetch what waits here from before. */
    deaf = deaf && there;
    there = true;
    return true;
}
