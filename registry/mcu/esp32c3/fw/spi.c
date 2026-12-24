/* spi.c - hal_spi.h for the ESP32-C3 with GP-SPI2, whose buffer holds 64 bytes (TRM 27.5.5.1). The core
 * waits for the end; DMA would not make a transfer shorter that somebody waits for. */
#include "hal_spi.h"
#include "irq.h"

enum { BUFFER = 64, SOURCE_HERTZ = 80000000, CYCLES_PER_US = 80 };

static struct {
    uint32_t gap;    /* cycles */
    uint32_t period; /* of the clock, in cycles */
    uint32_t rose;   /* when a select line went high last */
    bool asked;      /* the gap is one that the program has asked for */
} spi;

static void synchronise(void) {
    SPI2_CMD = SPI_UPDATE;
    while (SPI2_CMD & SPI_UPDATE) {
    }
}

int hal_spi_init(hal_spi bus, uint32_t hertz, int mode) {
    if (hertz < SOURCE_HERTZ / 1024 + 1 || mode < 0 || mode > 3)
        return HAL_ERANGE;
    /* TRM 27.7: 80 MHz / (n * before); of those not above `hertz` the fastest */
    uint32_t least = (SOURCE_HERTZ + hertz - 1) / hertz, n = 0, before = 0;
    least = least < 2 ? 2 : least;
    for (uint32_t b = 1; b <= 16; b++) {
        uint32_t m = (least + b - 1) / b;
        m = m < 2 ? 2 : m;
        if (m <= 64 && (!n || m * b < n * before)) {
            n = m;
            before = b;
        }
    }
    hal_unit_on(PERIP_SPI2);
    SPI2_CLK_GATE = SPI_CLK_EN | SPI_MST_CLK_ACTIVE | SPI_MST_CLK_PLL;
    SPI2_CLOCK = (before - 1) << 18 | (n - 1) << 12 | (n / 2 - 1) << 6 | (n - 1);
    SPI2_MISC = (SPI2_MISC & ~SPI_CK_IDLE_EDGE) | (mode > 1 ? SPI_CK_IDLE_EDGE : 0);
    /* TRM table 27.7-1 */
    SPI2_USER = SPI_DOUTDIN | SPI_USR_MOSI | SPI_USR_MISO | (mode == 1 || mode == 2 ? SPI_CK_OUT_EDGE : 0);
    synchronise();
    spi.period = n * before;
    if (!spi.asked)
        spi.gap = (spi.period + 1) / 2;
    spi.rose = cycles_now() - spi.gap;
    hal_pin_output(bus.sck, SIGNAL_FSPICLK_OUT);
    if (bus.mosi != HAL_NO_PIN)
        hal_pin_output(bus.mosi, SIGNAL_FSPID_OUT);
    if (bus.miso != HAL_NO_PIN)
        hal_pin_input(bus.miso, SIGNAL_FSPIQ_IN);
    return HAL_OK;
}

void hal_spi_gap(hal_spi bus, uint32_t ns) {
    (void)bus;
    spi.gap = (uint32_t)(((uint64_t)ns * CYCLES_PER_US + 999) / 1000);
    spi.asked = true;
}

static void wait_since(uint32_t since, uint32_t cycles) {
    while (cycles_now() - since < cycles) {
    }
}

static void begin(hal_pin select) {
    if (select == HAL_NO_PIN)
        return;
    wait_since(spi.rose, spi.gap);
    hal_pin_write(select, false);
    wait_since(cycles_now(), spi.gap);
}

static void end(hal_pin select) {
    if (select == HAL_NO_PIN)
        return;
    wait_since(cycles_now(), spi.gap);
    hal_pin_write(select, true);
    spi.rose = cycles_now();
}

/* What lies in the buffer goes out, and what came lies there then. */
static void run(uint32_t bytes) {
    SPI2_MS_DLEN = 8 * bytes - 1;
    synchronise();
    SPI2_CMD = SPI_USR;
    while (SPI2_CMD & SPI_USR) {
    }
}

/* Whole words at a time, or the clock would rest longer between two parts than it runs. */
static void fill(const uint8_t *from, size_t n) {
    size_t i = 0;
    for (; i + 4 <= n; i += 4, from += 4)
        SPI2_W(i / 4) = from[0] | (uint32_t)from[1] << 8 | (uint32_t)from[2] << 16 | (uint32_t)from[3] << 24;
    if (i == n)
        return;
    uint32_t word = 0;
    for (size_t k = 0; i + k < n; k++)
        word |= (uint32_t)from[k] << 8 * k;
    SPI2_W(i / 4) = word;
}

static void take(uint8_t *to, size_t n) {
    size_t i = 0;
    for (; i + 4 <= n; i += 4, to += 4) {
        uint32_t word = SPI2_W(i / 4);
        to[0] = (uint8_t)word;
        to[1] = (uint8_t)(word >> 8);
        to[2] = (uint8_t)(word >> 16);
        to[3] = (uint8_t)(word >> 24);
    }
    if (i == n)
        return;
    uint32_t word = SPI2_W(i / 4);
    for (; i < n; i++, word >>= 8)
        *to++ = (uint8_t)word;
}

void hal_spi_exchange(hal_spi bus, hal_pin select, const uint8_t *out, uint8_t *in, size_t n) {
    (void)bus;
    begin(select);
    for (size_t part; n; n -= part) {
        part = n < BUFFER ? n : BUFFER;
        if (out) {
            fill(out, part);
            out += part;
        } else {
            for (size_t i = 0; i < part; i += 4)
                SPI2_W(i / 4) = 0;
        }
        run((uint32_t)part);
        if (in) {
            take(in, part);
            in += part;
        }
    }
    end(select);
}

uint16_t hal_spi_exchange16(hal_spi bus, hal_pin select, uint16_t out) {
    (void)bus;
    begin(select);
    SPI2_W(0) = __builtin_bswap16(out);
    run(2);
    uint32_t in = SPI2_W(0);
    end(select);
    return __builtin_bswap16((uint16_t)in);
}
