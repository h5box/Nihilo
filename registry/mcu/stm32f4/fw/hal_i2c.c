/* hal_i2c.c - the I2C controller of hal.h with I2C1 to I2C3 (RM chapter 27). */
#include <stm32.h>

#define CR1(port) ((port) + 0x00)
#define PE BIT(0)
#define START BIT(8)
#define STOP BIT(9)
#define ACK BIT(10)
#define POS BIT(11)
#define SWRST BIT(15)
#define CR2(port) ((port) + 0x04)
#define DR(port) ((port) + 0x10)
#define SR1(port) ((port) + 0x14)
#define SB BIT(0)
#define ADDR BIT(1)
#define BTF BIT(2)
#define RXNE BIT(6)
#define TXE BIT(7)
#define ARLO BIT(9)
#define AF BIT(10)
#define SR2(port) ((port) + 0x18)
#define CCR(port) ((port) + 0x1c)
#define FAST BIT(15)
#define TRISE(port) ((port) + 0x20)

static const struct {
    uint32_t base, enable;
} units[HAL_I2C_BUSES] = {
#define UNIT(name, base, bit) [HAL_##name] = {base, BIT(bit)},
    I2C_BUSES(UNIT)};

#define STALL_US 5000 /* without a byte: then somebody holds the clock for good */
static struct {
    uint32_t ccr;
    uint32_t half; /* us, rounded up: half a period, for what goes by hand */
} rates[HAL_I2C_BUSES];

/* From the reset of the block on; the edges may last 1000 ns, or 300 above 100 kHz (UM10204 table 10). */
static void configure(uint32_t unit) {
    uint32_t port = units[unit].base, ccr = rates[unit].ccr, mhz = APB1_HERTZ / 1000000;
    io_put(CR1(port), SWRST);
    io_put(CR1(port), 0);
    io_put(CR2(port), mhz);
    io_put(CCR(port), ccr);
    io_put(TRISE(port), (ccr & FAST ? mhz * 300 / 1000 : mhz) + 1);
    io_put(CR1(port), PE);
}

/* Waits until SCL is up, which a target may delay. */
static bool scl_rises(hal_i2c bus) {
    return turns(GPIO_IDR(bus.scl.pin), MASK_OF(bus.scl.pin), MASK_OF(bus.scl.pin), STALL_US);
}

/* The block drops the transfer, and the bus gets a STOP by hand. A target in the middle of a byte may
 * hold SDA low against it; it lets go for an acknowledge, at the latest at the ninth clock. */
static int set_free(hal_i2c bus) {
    uint32_t half = rates[bus.unit].half;
    hal_pin scl = bus.scl.pin, sda = bus.sda.pin;
    io_put(CR1(units[bus.unit].base), 0);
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
    configure(bus.unit);
    return e;
}

/* RM 27.6.8: SCL is high for CCR periods and low for as many, or for twice as many above 100 kHz. */
void hal_i2c_init(hal_i2c bus, uint32_t hertz) {
    hertz = hertz > 400000 ? 400000 : hertz < 21000 ? 21000 : hertz;
#ifdef I2C_STANDARD_MAX
    hertz = hertz > I2C_STANDARD_MAX && hertz <= 100000 ? I2C_STANDARD_MAX : hertz;
#endif
    uint32_t parts = hertz > 100000 ? 3 : 2;
    rates[bus.unit].ccr = (APB1_HERTZ + parts * hertz - 1) / (parts * hertz) | (parts == 3 ? FAST : 0);
    rates[bus.unit].half = 500000 / hertz + 1;
    clocks_on(RCC_APB1ENR, units[bus.unit].enable);
    pin_signal(bus.sda, OPEN_DRAIN, NO_PULL);
    pin_signal(bus.scl, OPEN_DRAIN, NO_PULL);
    configure(bus.unit); /* last: a block that has seen a line low believes that the bus is busy */
#ifdef I2C_FILTER_STICKS
    set_free(bus);
#endif
}

/* Waits for a flag of SR1. BERR is not asked for: the transfer goes on in spite of it (RM 27.3.4). */
static int comes(uint32_t port, uint32_t flag) {
    for (uint32_t since = ticks();;) {
        bool late = ticks() - since > STALL_US * PER_US;
        uint32_t flags = io_get(SR1(port));
        if (flags & ARLO)
            return HAL_EBUS;
        if (flags & AF)
            return HAL_ENACK;
        if (flags & flag)
            return HAL_OK;
        if (late)
            return HAL_ETIMEOUT;
    }
}

/* START and the address. ADDR stays set, and SCL low, until SR2 is read. */
static int address(uint32_t port, uint32_t byte) {
    io_set(CR1(port), START);
    int e = comes(port, SB);
    if (e)
        return e;
    io_put(DR(port), byte);
    return comes(port, ADDR);
}

/* RM 27.3.3, figure 243. In the end the last byte is through and SCL is low. */
static int sends(uint32_t port, const uint8_t *data, size_t n) {
    io_get(SR2(port));
    for (size_t i = 0; i < n; i++) {
        int e = comes(port, TXE);
        if (e)
            return e;
        io_put(DR(port), data[i]);
    }
    return n ? comes(port, BTF) : HAL_OK;
}

/* RM 27.3.3: the last byte must not be acknowledged, and the block decides that when it comes in. One byte or
 * two are told before; of more the last but two stays where it is until ACK is off, which stops the clock.
 * In the end STOP is on its way. */
static int receives(uint32_t port, uint8_t *data, size_t n) {
    int e = HAL_OK;
    uint32_t old = irqs_off(); /* between ADDR and the end of the first byte */
    if (n < 2)
        io_clear(CR1(port), ACK);
    io_get(SR2(port));
    if (n < 2)
        io_set(CR1(port), STOP);
    else if (n == 2)
        io_clear(CR1(port), ACK); /* with POS, that is about the second byte */
    irqs_back(old);
    for (; n > 3 && !e; n--)
        if (!(e = comes(port, RXNE)))
            *data++ = (uint8_t)io_get(DR(port));
    if (n == 3 && !e && !(e = comes(port, BTF))) {
        io_clear(CR1(port), ACK);
        *data++ = (uint8_t)io_get(DR(port));
        n--;
    }
    if (n == 2 && !e && !(e = comes(port, BTF))) {
        /* Some of these blocks shift the last byte once too often if the STOP is out before this one is read:
         * ES096 Rev 15, 2.8.2. */
        old = irqs_off();
        io_set(CR1(port), STOP);
        *data++ = (uint8_t)io_get(DR(port));
        irqs_back(old);
        n--;
    }
    if (!e && !(e = comes(port, RXNE))) {
        uint8_t last = (uint8_t)io_get(DR(port)); /* there is always one, also if nobody wants it */
        if (n)
            *data = last;
    }
    return e;
}

/* After a transfer: the STOP goes out, unless it is on its way, or whatever is needed instead. */
static int finish(hal_i2c bus, int e, bool stopping) {
    uint32_t port = units[bus.unit].base;
    if (e == HAL_EBUS || e == HAL_ETIMEOUT)
        return set_free(bus) == HAL_ETIMEOUT ? HAL_ETIMEOUT : e;
    if (e == HAL_ENACK)
        io_put(SR1(port), ~AF & 0xffff);
    if (!stopping)
        io_set(CR1(port), STOP);
    if (turns(CR1(port), STOP, 0, STALL_US))
        return e;
    set_free(bus);
    return HAL_ETIMEOUT;
}

/* Somebody may still hold a line, for example because this chip was reset in the middle of a transfer. */
static int begin(hal_i2c bus) {
    return hal_pin_read(bus.scl.pin) && hal_pin_read(bus.sda.pin) ? HAL_OK : set_free(bus);
}

static int reads(hal_i2c bus, uint8_t to, uint8_t *data, size_t n) {
    uint32_t port = units[bus.unit].base;
    io_change(CR1(port), ACK | POS, ACK | (n == 2 ? POS : 0));
    int e = address(port, (uint32_t)to << 1 | 1);
    return e ? finish(bus, e, false) : finish(bus, receives(port, data, n), true);
}

int hal_i2c_write(hal_i2c bus, uint8_t to, const uint8_t *data, size_t n) {
    uint32_t port = units[bus.unit].base;
    int e = begin(bus);
    if (e)
        return e;
    e = address(port, (uint32_t)to << 1);
    return finish(bus, e ? e : sends(port, data, n), false);
}

int hal_i2c_read(hal_i2c bus, uint8_t from, uint8_t *data, size_t n) {
    int e = begin(bus);
    return e ? e : reads(bus, from, data, n);
}

int hal_i2c_write_read(hal_i2c bus, uint8_t to, const uint8_t *out, size_t n, uint8_t *in, size_t m) {
    uint32_t port = units[bus.unit].base;
    int e = begin(bus);
    if (e)
        return e;
    e = address(port, (uint32_t)to << 1);
    if (!e)
        e = sends(port, out, n);
    return e ? finish(bus, e, false) : reads(bus, to, in, m);
}
