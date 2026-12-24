/* hal_i2c.c - the I2C controller of hal.h with I2C1 to I2C4 (RM chapter 39, RM0444 chapter 32). */
#include "stm32.h"

#define CR1(port) ((port) + 0x00)
#define PE BIT(0)
#define CR2(port) ((port) + 0x04)
#define RD_WRN BIT(10)
#define START BIT(13)
#define RELOAD BIT(24)
#define AUTOEND BIT(25)
#define NBYTES(n) ((uint32_t)(n) << 16)
#define TIMINGR(port) ((port) + 0x10)
#define ISR(port) ((port) + 0x18)
#define TXE BIT(0)
#define TXIS BIT(1)
#define RXNE BIT(2)
#define NACKF BIT(4)
#define STOPF BIT(5)
#define TC BIT(6)
#define TCR BIT(7)
#define BERR BIT(8)
#define ARLO BIT(9)
#define ICR(port) ((port) + 0x1c)
#define RXDR(port) ((port) + 0x24)
#define TXDR(port) ((port) + 0x28)

static const struct {
    uint32_t base, enable;
    uint8_t bit;
} units[HAL_I2C_BUSES] = {
    [HAL_I2C1] = {0x40005400, RCC_APB1ENR1, 21},
    [HAL_I2C2] = {0x40005800, RCC_APB1ENR1, 22},
#ifndef STM32G031
    [HAL_I2C3] = {0x40007800, RCC_APB1ENR1, 30},
#endif
#ifdef STM32G474
    [HAL_I2C4] = {0x40008400, RCC_APB1ENR2, 1},
#endif
};

#define STALL_US 5000                  /* without a byte: then somebody holds the clock for good */
static uint32_t halves[HAL_I2C_BUSES]; /* us, rounded up: half a period, for what goes by hand */

/* TIMINGR counts in steps of PRESC + 1 periods of the clock of the bus. UM10204 table 10 wants data
 * to stay for 300 ns behind the falling edge and to be there before the rising one by 100 ns and the
 * time of an edge, 300 ns, or 250 and 1000 ns up to 100 kHz (RM 39.4.5). SCL is low for 1.3 us or, up
 * to 100 kHz, for half the period, which is more than 4.7. To the two times that are counted the
 * block adds at least 2 * (2 periods of its clock + 50 ns of the filter) (RM 39.4.9, DS12589 table 82),
 * so the bus is never faster than asked for. */
static uint32_t timing(uint32_t hertz) {
    bool slow = hertz <= 100000;
    uint32_t presc = slow ? 16 : 6;
#define STEPS(ns) (((ns) * PER_US / 1000 + presc - 1) / presc)
    uint32_t period = (HERTZ / hertz + presc) / presc, low = (period + 1) / 2;
    if (low < STEPS(1300))
        low = STEPS(1300);
    uint32_t high = period - low - (4 + 100 * PER_US / 1000) / presc;
    return (presc - 1) << 28 | (STEPS(slow ? 1250u : 400u) - 1) << 20 | STEPS(300) << 16 | (high - 1) << 8 | (low - 1);
}

void hal_i2c_init(hal_i2c bus, uint32_t hertz) {
    uint32_t port = units[bus.unit].base;
    hertz = hertz > 400000 ? 400000 : hertz < 21000 ? 21000 : hertz;
    halves[bus.unit] = 500000 / hertz + 1;
    io_set(units[bus.unit].enable, BIT(units[bus.unit].bit));
    io_get(units[bus.unit].enable);
    io_put(CR1(port), 0);
    io_put(TIMINGR(port), timing(hertz));
    io_get(CR1(port)); /* PE stays 0 for three cycles, RM 39.9.1 */
    io_put(CR1(port), PE);
    pin_signal(bus.sda, OPEN_DRAIN, NO_PULL);
    pin_signal(bus.scl, OPEN_DRAIN, NO_PULL);
}

/* Waits until SCL is up, which a target may delay. */
static bool scl_rises(hal_i2c bus) {
    return turns(GPIO_IDR(bus.scl.pin), MASK_OF(bus.scl.pin), MASK_OF(bus.scl.pin), STALL_US);
}

/* The block drops the transfer, and the bus gets a STOP by hand. A target in the middle of a byte may
 * hold SDA low against it; it lets go for an acknowledge, at the latest at the ninth clock. */
static int set_free(hal_i2c bus) {
    uint32_t port = units[bus.unit].base, half = halves[bus.unit];
    hal_pin scl = bus.scl.pin, sda = bus.sda.pin;
    io_put(CR1(port), 0);
    hal_pin_write(scl, true);
    hal_pin_write(sda, true);
    hal_pin_mode(scl, HAL_OUT_OPEN_DRAIN);
    hal_pin_mode(sda, HAL_OUT_OPEN_DRAIN);
    hal_delay_us(half);
    int e = scl_rises(bus) ? HAL_EBUS : HAL_ETIMEOUT;
    for (int clock = 0; e == HAL_EBUS && clock < 9; clock++) {
        hal_pin_write(scl, false);
        hal_delay_us(half);
        hal_pin_write(sda, false);
        hal_delay_us(half);
        hal_pin_write(scl, true);
        if (!scl_rises(bus))
            e = HAL_ETIMEOUT;
        hal_delay_us(half);
        hal_pin_write(sda, true);
        hal_delay_us(half); /* free for that long before the next START */
        if (e == HAL_EBUS && hal_pin_read(sda))
            e = HAL_OK;
    }
    hal_pin_write(sda, true);
    pin_signal(bus.sda, OPEN_DRAIN, NO_PULL);
    pin_signal(bus.scl, OPEN_DRAIN, NO_PULL);
    io_put(CR1(port), PE);
    return e;
}

/* START, the address and n bytes, and then STOP if `ends`; if not, SCL stays low. */
static int transfer(hal_i2c bus, uint32_t command, const uint8_t *out, uint8_t *in, size_t n, bool ends) {
    uint32_t port = units[bus.unit].base, since = cycles(), isr;
    command |= START;
    do {
        uint32_t part = n > 255 ? 255 : (uint32_t)n;
        n -= part;
        uint32_t over = n ? TCR : ends ? STOPF : TC;
        io_put(CR2(port), command | NBYTES(part) | (n ? RELOAD : ends ? AUTOEND : 0));
        command &= ~START;
        while (isr = io_get(ISR(port)), (isr & (RXNE | TXIS)) || !(isr & (over | STOPF | BERR | ARLO))) {
            if (isr & RXNE)
                *in++ = (uint8_t)io_get(RXDR(port));
            else if (isr & TXIS)
                io_put(TXDR(port), *out++);
            else if (cycles() - since > STALL_US * PER_US)
                return set_free(bus), HAL_ETIMEOUT;
            else
                continue;
            since = cycles();
        }
        io_put(ICR(port), STOPF | NACKF | BERR | ARLO);
        if (isr & (BERR | ARLO))
            return set_free(bus) == HAL_ETIMEOUT ? HAL_ETIMEOUT : HAL_EBUS;
        if (isr & NACKF) {
            io_put(ISR(port), TXE); /* throws away what would be the first byte of the next transfer */
            return HAL_ENACK;
        }
    } while (n);
    return HAL_OK;
}

/* Somebody may still hold a line, for example because this chip was reset in the middle of a transfer. */
static int begin(hal_i2c bus) {
    return hal_pin_read(bus.scl.pin) && hal_pin_read(bus.sda.pin) ? HAL_OK : set_free(bus);
}

int hal_i2c_write(hal_i2c bus, uint8_t address, const uint8_t *data, size_t n) {
    int e = begin(bus);
    return e ? e : transfer(bus, (uint32_t)address << 1, data, NULL, n, true);
}

int hal_i2c_read(hal_i2c bus, uint8_t address, uint8_t *data, size_t n) {
    int e = begin(bus);
    return e ? e : transfer(bus, (uint32_t)address << 1 | RD_WRN, NULL, data, n, true);
}

int hal_i2c_write_read(hal_i2c bus, uint8_t address, const uint8_t *out, size_t n, uint8_t *in, size_t m) {
    int e = begin(bus);
    if (!e)
        e = transfer(bus, (uint32_t)address << 1, out, NULL, n, false);
    return e ? e : transfer(bus, (uint32_t)address << 1 | RD_WRN, NULL, in, m, true);
}
