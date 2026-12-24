/* hal_spi.c - hal_spi.h with SPI1 to SPI3 (RM chapter 42, RM0444 chapter 35). */
#include "hal_spi.h"
#include "stm32.h"

#define CR1(port) ((port) + 0x00)
#define CR2(port) ((port) + 0x04)
#define SR(port) ((port) + 0x08)
#define DR(port) ((port) + 0x0c)
#define MSTR BIT(2)
#define SPE BIT(6)
#define SSI BIT(8)
#define SSM BIT(9)
#define BYTES (7u << 8)
#define FRXTH BIT(12) /* RXNE at one byte */
#define RXNE BIT(0)
#define TXE BIT(1)
#define BSY BIT(7)

static const struct {
    uint32_t base, enable;
    uint8_t bit;
} units[HAL_SPI_BUSES] = {
    [HAL_SPI1] = {0x40013000, RCC_APB2ENR, 12},
    [HAL_SPI2] = {0x40003800, RCC_APB1ENR1, 14},
#ifndef STM32G031
    [HAL_SPI3] = {0x40003c00, RCC_APB1ENR1, 15},
#endif
};

static uint32_t gaps[HAL_SPI_BUSES]; /* cycles */

int hal_spi_init(hal_spi bus, uint32_t hertz, int mode) {
    /* RM 42.9.1: HCLK / 2 to HCLK / 256. Of an STM32G4 half of it would be 85 MHz, and 75 are allowed
     * (DS12589 table 83); of an STM32G031 it is the 32 MHz that are allowed (DS12992 table 70). */
    uint32_t br = HERTZ / 2 > 75000000;
    while (HERTZ >> (br + 1) > hertz)
        if (++br > 7)
            return HAL_ERANGE;
    uint32_t s = units[bus.unit].base;
    io_set(units[bus.unit].enable, BIT(units[bus.unit].bit));
    io_get(units[bus.unit].enable);
    io_put(CR1(s), 0);
    io_put(CR2(s), BYTES | FRXTH);
    io_put(CR1(s), (uint32_t)(mode & 3) | MSTR | SSM | SSI | br << 3);
    io_set(CR1(s), SPE);
    gaps[bus.unit] = 1u << br;
    /* After the port, so that the clock is at rest when the pins begin to drive */
    pin_signal(bus.sck, PUSH_PULL, NO_PULL);
    pin_signal(bus.mosi, PUSH_PULL, NO_PULL);
    pin_signal(bus.miso, PUSH_PULL, PULL_DOWN); /* nobody drives it while no part is selected */
    return HAL_OK;
}

void hal_spi_gap(hal_spi bus, uint32_t ns) {
    gaps[bus.unit] = cycles_of_ns(ns);
}

static inline void select_low(hal_spi bus, hal_pin select) {
    if (select == HAL_NO_PIN)
        return;
    hal_pin_write(select, false);
    wait_cycles(cycles(), gaps[bus.unit]);
}

static inline void select_high(hal_spi bus, hal_pin select) {
    while (io_get(SR(units[bus.unit].base)) & BSY) {
    }
    if (select == HAL_NO_PIN)
        return;
    wait_cycles(cycles(), gaps[bus.unit]);
    hal_pin_write(select, true);
    wait_cycles(cycles(), gaps[bus.unit]);
}

void hal_spi_exchange(hal_spi bus, hal_pin select, const uint8_t *out, uint8_t *in, size_t n) {
    uint32_t s = units[bus.unit].base;
    select_low(bus, select);
    for (size_t sent = 0, got = 0; got < n;) {
        uint32_t sr = io_get(SR(s));
        /* No more on their way than the receiving FIFO holds, so that an interrupt can lose nothing */
        if (sent < n && sent - got < 4 && (sr & TXE)) {
            io_put8(DR(s), out ? out[sent] : 0);
            sent++;
        }
        if (sr & RXNE) {
            uint8_t byte = (uint8_t)io_get8(DR(s));
            if (in)
                in[got] = byte;
            got++;
        }
    }
    select_high(bus, select);
}

uint16_t hal_spi_exchange16(hal_spi bus, hal_pin select, uint16_t out) {
    uint32_t s = units[bus.unit].base;
    select_low(bus, select);
    io_put16(DR(s), __builtin_bswap16(out)); /* two bytes, the lower one goes first (RM 42.5.9) */
    while (!(io_get(SR(s)) & RXNE)) {
    }
    uint16_t in = (uint16_t)(io_get8(DR(s)) << 8);
    while (!(io_get(SR(s)) & RXNE)) {
    }
    in |= io_get8(DR(s));
    select_high(bus, select);
    return in;
}
