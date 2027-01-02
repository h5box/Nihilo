/* The first board that joins `nihilo dev`: it says how warm its chip is, and its light has the colour that somebody
 * orders for as long as they hold the button. It writes no flash and drives no pin but that of the light. DS is the
 * datasheet of the RP2040. */
#include "board.h"
#include "hal.h"
#include "hal_usb.h"
#include "live.h"
#include "rp2040.h"
#include "ws2812b.h"

#define REG(address) (*(volatile uint32_t *)(address))
enum {
    /* ADC_CS, DS 4.9.6 */
    ENABLED = 1 << 0,
    SENSOR_ON = 1 << 1,
    ALWAYS = 1 << 3, /* one conversion behind the other */
    READY = 1 << 8,
    SENSOR = 4 << 12,
    AT_ONCE = 64, /* bytes, a packet of USB */
    EVERY_MS = 20,
};

static const live_channel SAYS[] = {
    {"temperature brain.mcu", "degC", 100}, {"lit", "", 1}, {"orders", "", 1}, {"lost", "", 1}};
enum { CHANNELS = sizeof SAYS / sizeof *SAYS };

static uint8_t room[1024];
static live on_cable;

static void put(void *to, const uint8_t *bytes, size_t n) {
    (void)to;
    hal_usb_write(BOARD_HOST, bytes, n);
}

/* 0.706 V at 27 degrees and 1.721 mV less for each more (DS 4.9.5), and 3.3 V for 4096: what the supply is off is
 * wrong here as well, 4 degrees for each percent. In hundredths of a degree. */
static int32_t warmth(void) {
    static int32_t sum = -1; /* 64 times the mean of some 64 conversions */
    int32_t now = (int32_t)REG(ADC_RESULT);
    sum = sum < 0 ? 64 * now : sum + now - sum / 64;
    int32_t uv = (int32_t)((int64_t)sum * 3300000 / (64 * 4096));
    return 2700 - (uv - 706000) * 100 / 1721;
}

/* Red, green and blue as the package has them; some boards have a lamp that takes the first two the other way round. */
static void shows(char colour) {
    ws2812b_color c = {colour == 'r' || colour == 'w' ? 255 : 0, colour == 'g' || colour == 'w' ? 255 : 0,
                       colour == 'b' || colour == 'w' ? 255 : 0};
    ws2812b_show(BOARD_LIGHT, &c, 1, 12); /* it dazzles at more */
}

int main(void) {
    hal_usb_init(BOARD_HOST);
    REG(RESETS_RESET) &= ~(1u << RESET_ADC);
    while (!(REG(RESETS_DONE) & 1u << RESET_ADC))
        ;
    REG(ADC_CS) = ENABLED | SENSOR_ON | SENSOR;
    while (!(REG(ADC_CS) & READY))
        ;
    hal_delay_us(1000); /* the sensor settles */
    REG(ADC_CS) |= ALWAYS;
    shows(0);
    if (!live_begin(&on_cable, &(live_setup){.says = SAYS,
                                             .channels = CHANNELS,
                                             .text = true,
                                             .room = room,
                                             .bytes = sizeof room,
                                             .at_once = AT_ONCE,
                                             .put = put}))
        return 1;
    char colour = 0, shown = 0;
    int32_t orders = 0;
    for (uint32_t next = hal_millis();; hal_idle()) {
        for (int c; (c = hal_usb_get(BOARD_HOST)) >= 0;)
            live_byte(&on_cable, (uint8_t)c);
        for (int c; (c = live_get(&on_cable)) >= 0;) {
            if (c == 'r' || c == 'g' || c == 'b' || c == 'w' || c == '0') {
                colour = c == '0' ? 0 : (char)c;
                orders++;
            } else if (c == '?') {
                live_text(&on_cable, "r g b w: a colour, 0: dark\n", 27);
            }
        }
        /* Nobody holds the button any more. */
        if (!live_ordered(&on_cable))
            colour = 0;
        if (colour != shown)
            shows(shown = colour);
        /* What is said before a computer has found the device would be lost, and with it who this is. */
        if (!hal_usb_connected(BOARD_HOST)) {
            next = hal_millis();
            continue;
        }
        if ((int32_t)(hal_millis() - next) >= 0) {
            next += EVERY_MS;
            live_row(&on_cable, (int32_t[]){warmth(), shown != 0, orders, (int32_t)live_lost(&on_cable)});
        }
        live_beat(&on_cable);
    }
}
