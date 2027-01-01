/* hal_spi.c - hal_spi.h with SPI0 and SPI1 of the RP2350 (DS 12.3) and the RP2040. */
#include "hal_spi.h"
#include <rp2.h>

#define CR0(s) ((s) + 0x00)
#define CR1(s) ((s) + 0x04)
#define DR(s) ((s) + 0x08)
#define SR(s) ((s) + 0x0c)
#define CPSR(s) ((s) + 0x10)
#define SSE BIT(1)
#define RNE BIT(2)
#define BSY BIT(4)
enum { F_SPI = 1, DEEP = 8 };

static const uint32_t bases[HAL_SPI_BUSES] = {SPI0, SPI1};
static uint32_t gaps[HAL_SPI_BUSES]; /* cycles */

/* DS 12.3.4.6.1: clk_peri / (p * (1 + r)), p even from 2 to 254, r up to 255. 0 if there is none that slow. */
static uint32_t settings(uint32_t least) {
    uint32_t found = 0, best = ~0u;
    for (uint32_t p = 2; p < 256; p += 2) {
        uint32_t r = (least + p - 1) / p;
        r = r ? r : 1;
        if (r <= 256 && p * r < best) {
            best = p * r;
            found = p | (r - 1) << 8;
        }
    }
    return found;
}

int hal_spi_init(hal_spi bus, uint32_t hertz, int mode) {
    uint32_t s = bases[bus.unit], found = hertz ? settings((HERTZ - 1) / hertz + 1) : 0;
    if (!found)
        return HAL_ERANGE;
    io_set(RESETS_RESET, BIT(RESET_SPI0 + bus.unit));
    block_on(RESET_SPI0 + bus.unit);
    uint32_t polarity = (uint32_t)mode >> 1 & 1, phase = (uint32_t)mode & 1;
    io_put(CPSR(s), found & 0xff);
    io_put(CR0(s), (found & 0xff00) | phase << 7 | polarity << 6 | 7);
    io_put(CR1(s), SSE);
    gaps[bus.unit] = (found & 0xff) * ((found >> 8) + 1) / 2;
    /* After the port, so that the clock is at rest when the pins begin to drive */
    pin_function(bus.sck, F_SPI, NO_PULL);
    if (bus.mosi != HAL_NO_PIN)
        pin_function(bus.mosi, F_SPI, NO_PULL);
    if (bus.miso != HAL_NO_PIN)
        pin_function(bus.miso, F_SPI, PULL_DOWN); /* nobody drives it while no part is selected */
    return HAL_OK;
}

void hal_spi_gap(hal_spi bus, uint32_t ns) {
    gaps[bus.unit] = (uint32_t)(((uint64_t)ns * PER_US + 999) / 1000);
}

/* In pieces, for the count of an RP2040 has 24 bits. */
static void wait(uint32_t n) {
    for (uint32_t piece; n; n -= piece) {
        piece = n < BIT(22) ? n : BIT(22);
        for (uint32_t since = cycles(); cycles_since(since) < piece;) {
        }
    }
}

static void select_low(hal_spi bus, hal_pin select) {
    if (select == HAL_NO_PIN)
        return;
    hal_pin_write(select, false);
    wait(gaps[bus.unit]);
}
static void select_high(hal_spi bus, hal_pin select) {
    while (io_get(SR(bases[bus.unit])) & BSY) {
    }
    if (select == HAL_NO_PIN)
        return;
    wait(gaps[bus.unit]);
    hal_pin_write(select, true);
    wait(gaps[bus.unit]);
}

void hal_spi_exchange(hal_spi bus, hal_pin select, const uint8_t *out, uint8_t *in, size_t n) {
    uint32_t s = bases[bus.unit];
    select_low(bus, select);
    /* No more are under way than the FIFO for what comes can hold: an interrupt in between loses nothing. */
    for (size_t sent = 0, got = 0; got < n;) {
        if (sent < n && sent - got < DEEP) {
            io_put(DR(s), out ? out[sent] : 0);
            sent++;
        }
        while (got < sent && io_get(SR(s)) & RNE) {
            uint8_t byte = (uint8_t)io_get(DR(s));
            if (in)
                in[got] = byte;
            got++;
        }
    }
    select_high(bus, select);
}

/* Two words of eight bits, so that nothing has to be set up; in modes 0 and 2 the clock pauses between them. */
uint16_t hal_spi_exchange16(hal_spi bus, hal_pin select, uint16_t out) {
    uint32_t s = bases[bus.unit];
    select_low(bus, select);
    io_put(DR(s), out >> 8);
    io_put(DR(s), out & 0xff);
    select_high(bus, select);
    uint32_t high = io_get(DR(s));
    return (uint16_t)(high << 8 | io_get(DR(s)));
}
