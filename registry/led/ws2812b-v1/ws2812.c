#include "ws2812.h"

/* The versions of the datasheet differ: the line is high for a 1 for 550 to 850 ns (2012), 650 to 950 (2013), 700 to
 * 1000 (2016) and 580 to 1000 (V5 and V6), for a 0 for 200 to 500, 250 to 550 and 220 to 380; between two bits V5 and
 * V6 want 580 ns or more. This suits all of them, with a clock that is 2 % off as well. That the low after a 1 is a
 * little longer than the 550 to 600 ns of the older tables does no harm: it is a reset that it must not become. */
enum { ZERO_NS = 350, ONE_NS = 720, PERIOD_NS = 1320, RESET_US = 300 };

typedef struct {
    const ws2812_color *next;
    uint32_t brightness;
    uint32_t bytes; /* still to be sent before `next`, the first of them lowest; a 1 is above the last */
} frame;

/* A color times brightness / 255, rounded, in the order of the lamps: green lowest, red, blue. One loop multiplies all
 * three: a small processor has nothing better, and it has to be faster than the pulses. */
static uint32_t dimmed(const ws2812_color *color, uint32_t brightness) {
    uint32_t green_blue = color->green | (uint32_t)color->blue << 16, red = color->red;
    uint32_t x = 0x00800080, y = 0x80;
    for (; brightness; brightness >>= 1) {
        if (brightness & 1) {
            x += green_blue;
            y += red;
        }
        green_blue <<= 1;
        red <<= 1;
    }
    x += x >> 8 & 0x00ff00ff;
    y += y >> 8;
    return (x >> 8 & 0x00ff00ff) | (y & 0xff00);
}

static uint8_t next_byte(void *state) {
    frame *f = state;
    uint32_t bytes = f->bytes;
    if (bytes == 1)
        bytes = 1u << 24 | dimmed(f->next++, f->brightness);
    f->bytes = bytes >> 8;
    return (uint8_t)bytes;
}

static int send(hal_pwm out, frame *f, size_t n) {
    return hal_pulses_from(out, next_byte, f, n, ZERO_NS, ONE_NS, PERIOD_NS);
}

int ws2812_show(hal_pwm out, const ws2812_color *colors, size_t n, uint8_t brightness) {
    int e = HAL_ELATE;
    for (int i = 0; i < 3 && e == HAL_ELATE; i++) {
        frame f = {colors, brightness, 1};
        /* A pause ends what the lamps have got so far. */
        e = send(out, &f, 0);
        if (e)
            return e;
        hal_delay_us(RESET_US);
        e = send(out, &f, 3 * n);
    }
    return e;
}
