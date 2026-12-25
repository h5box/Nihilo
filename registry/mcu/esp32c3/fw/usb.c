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
/* How often the computer has begun with the device, as long as nothing says that it came to its end. The chip does not
 * tell a program that it was configured. A computer with Windows 11 resets the bus twice whenever it finds the device,
 * and all is well then; one that gets no answer tries again. */
static uint32_t attempts;
#define TOO_MANY 3u
#define FOUND_MS                                                                                                       \
    1000u /* a computer that got its answers takes less, so frames that go on for longer say that it did               \
           */
static uint32_t begun, seen; /* ms: its last reset of the bus, its last frame */
#define SETTLED_MS 6000u     /* USB 2.0, 9.2.6.1: no request takes more than 5 s */
#define GIVEN_UP_MS 1000u    /* between two attempts of a computer it is quiet for less */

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
    attempts = 0;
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
    if (USB_INT_RAW & USB_BUS_RESET) {
        USB_INT_CLR = USB_BUS_RESET | USB_IN_ASKED;
        uint32_t now = hal_millis();
        if (now - seen > GIVEN_UP_MS) /* it comes back, or is another one */
            attempts = 0;
        attempts++;
        begun = seen = now;
    }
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
    seen = hal_millis();
    /* Asked for data only by a computer whose driver has found the port */
    if ((USB_INT_RAW & USB_IN_ASKED) || seen - begun > SETTLED_MS)
        attempts = 0;
    return true;
}

bool hal_usb_given_up(hal_usb port) {
    /* What hal_usb_connected() has just said needs no other frame to wait for. */
    if (there && hal_millis() - seen < 100)
        return false;
    if (hal_usb_connected(port) || !attempts || hal_millis() - seen <= GIVEN_UP_MS)
        return false;
    return attempts >= TOO_MANY || seen - begun < FOUND_MS;
}
