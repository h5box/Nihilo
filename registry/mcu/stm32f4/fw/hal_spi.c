/* hal_spi.c - hal_spi.h with SPI1 to SPI3 (RM chapter 28). */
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
#define DFF BIT(11) /* 16 bits */
#define RXNE BIT(0)
#define TXE BIT(1)
#define BSY BIT(7)

static const struct {
    uint32_t base, enable, hertz;
    uint8_t bit;
} units[HAL_SPI_BUSES] = {
    [HAL_SPI1] = {0x40013000, RCC_APB2ENR, APB2_HERTZ, 12},
    [HAL_SPI2] = {0x40003800, RCC_APB1ENR, APB1_HERTZ, 14},
    [HAL_SPI3] = {0x40003c00, RCC_APB1ENR, APB1_HERTZ, 15},
};

static uint32_t gaps[HAL_SPI_BUSES]; /* cycles */
static bool wide[HAL_SPI_BUSES];     /* whether a frame has 16 bits now */

int hal_spi_init(hal_spi bus, uint32_t hertz, int mode) {
    /* RM 28.5.1: the clock of its bus divided by 2 to 256. Half of it is the most that DS8626 table 55 allows. */
    uint32_t br = 0;
    while (units[bus.unit].hertz >> (br + 1) > hertz)
        if (++br > 7)
            return HAL_ERANGE;
    uint32_t s = units[bus.unit].base;
    io_set(units[bus.unit].enable, BIT(units[bus.unit].bit));
    io_get(units[bus.unit].enable);
    io_put(CR1(s), 0);
    io_put(CR2(s), 0);
    io_put(CR1(s), (uint32_t)(mode & 3) | MSTR | SSM | SSI | br << 3);
    io_set(CR1(s), SPE);
    wide[bus.unit] = false;
    gaps[bus.unit] = HERTZ / units[bus.unit].hertz << br;
    /* After the port, so that the clock is at rest when the pins begin to drive */
    pin_signal(bus.sck, PUSH_PULL, NO_PULL);
    pin_signal(bus.mosi, PUSH_PULL, NO_PULL);
    pin_signal(bus.miso, PUSH_PULL, PULL_DOWN); /* nobody drives it while no part is selected */
    return HAL_OK;
}

void hal_spi_gap(hal_spi bus, uint32_t ns) {
    gaps[bus.unit] = cycles_of_ns(ns);
}

/* RM 28.3.1: the length changes only while the port is off. Its lines are free for that moment, in which
 * nobody is selected. */
static inline void select_low(hal_spi bus, hal_pin select, bool words) {
    if (wide[bus.unit] != words) {
        uint32_t cr1 = CR1(units[bus.unit].base), value = io_get(cr1) & ~(SPE | DFF);
        io_put(cr1, value);
        io_put(cr1, value | (words ? DFF : 0));
        io_put(cr1, value | (words ? DFF : 0) | SPE);
        wide[bus.unit] = words;
    }
    if (select == HAL_NO_PIN)
        return;
    hal_pin_write(select, false);
    wait_cycles(io_get(DWT_CYCCNT), gaps[bus.unit]);
}

static inline void select_high(hal_spi bus, hal_pin select) {
    while (io_get(SR(units[bus.unit].base)) & BSY) {
    }
    if (select == HAL_NO_PIN)
        return;
    wait_cycles(io_get(DWT_CYCCNT), gaps[bus.unit]);
    hal_pin_write(select, true);
    wait_cycles(io_get(DWT_CYCCNT), gaps[bus.unit]);
}

void hal_spi_exchange(hal_spi bus, hal_pin select, const uint8_t *out, uint8_t *in, size_t n) {
    uint32_t s = units[bus.unit].base;
    select_low(bus, select, false);
    /* The port keeps one received frame, so the next one waits until it has been fetched: an interrupt in
     * between can lose nothing. */
    for (size_t i = 0; i < n; i++) {
        io_put(DR(s), out ? out[i] : 0);
        while (!(io_get(SR(s)) & RXNE)) {
        }
        uint8_t byte = (uint8_t)io_get(DR(s));
        if (in)
            in[i] = byte;
    }
    select_high(bus, select);
}

uint16_t hal_spi_exchange16(hal_spi bus, hal_pin select, uint16_t out) {
    uint32_t s = units[bus.unit].base;
    select_low(bus, select, true);
    io_put(DR(s), out);
    while (!(io_get(SR(s)) & RXNE)) {
    }
    uint16_t in = (uint16_t)io_get(DR(s));
    select_high(bus, select);
    return in;
}
