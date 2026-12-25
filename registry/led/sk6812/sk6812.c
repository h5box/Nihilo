#include "sk6812.h"

/* Centered in OPSCO SPC/SK6812 Rev. 01 page 5 timing limits:
 * T0H = 300 +/- 150 ns, T1H = 600 +/- 150 ns, TH+TL = 1250 +/- 600 ns, Trst >= 80 us. */
enum { ZERO_NS = 300, ONE_NS = 600, PERIOD_NS = 1250, RESET_US = 100 };

typedef struct {
    const sk6812_color *next;
    uint32_t brightness;
    uint32_t bytes; /* GRB bytes queued for the current pixel; bit 24 marks reload */
} frame;

static uint32_t dimmed(const sk6812_color *color, uint32_t brightness) {
    uint32_t green_blue = color->green | (uint32_t)color->blue << 16;
    uint32_t red = color->red;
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

int sk6812_show(hal_pwm out, const sk6812_color *colors, size_t n, uint8_t brightness) {
    int e = HAL_ELATE;
    for (int i = 0; i < 3 && e == HAL_ELATE; i++) {
        frame f = {colors, brightness, 1};
        e = send(out, &f, 0);
        if (e)
            return e;
        hal_delay_us(RESET_US);
        e = send(out, &f, 3 * n);
    }
    if (e == HAL_OK)
        hal_delay_us(RESET_US);
    return e;
}
