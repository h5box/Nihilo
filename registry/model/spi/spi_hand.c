#include "spi_hand.h"

void spi_hand_init(const spi_hand *s) {
    hal_pin_write(s->cs, true);
    hal_pin_mode(s->cs, HAL_OUT);
    hal_pin_write(s->sck, s->rests_high);
    hal_pin_mode(s->sck, HAL_OUT);
    if (!s->no_mosi)
        hal_pin_mode(s->mosi, HAL_OUT);
    hal_pin_mode(s->miso, HAL_IN);
}

static uint8_t swap(const spi_hand *s, uint8_t out) {
    uint8_t in = 0;
    for (int bit = 7; bit >= 0; bit--) {
        if (s->second)
            hal_pin_write(s->sck, !s->rests_high);
        if (!s->no_mosi)
            hal_pin_write(s->mosi, out >> bit & 1);
        hal_delay_us(1);
        in = (uint8_t)(in << 1 | hal_pin_read(s->miso));
        hal_pin_write(s->sck, s->second == s->rests_high);
        hal_delay_us(1);
        if (!s->second)
            hal_pin_write(s->sck, s->rests_high);
    }
    return in;
}

static void words(const spi_hand *s, const uint8_t *out, uint8_t *in, size_t n) {
    for (size_t i = 0; i < n; i++) {
        uint8_t got = swap(s, out ? out[i] : 0);
        if (in)
            in[i] = got;
    }
}

void spi_hand_exchange_two(const spi_hand *s, const uint8_t *head, size_t n, const uint8_t *out, uint8_t *in,
                           size_t m) {
    hal_pin_write(s->cs, false);
    hal_delay_us(1);
    words(s, head, NULL, n);
    words(s, out, in, m);
    hal_delay_us(1);
    hal_pin_write(s->cs, true);
    hal_delay_us(1);
}

void spi_hand_exchange(const spi_hand *s, const uint8_t *out, uint8_t *in, size_t n) {
    spi_hand_exchange_two(s, NULL, 0, out, in, n);
}
