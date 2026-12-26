/* hal_buses.c - the ports of hal_spi.h against what the header promises. */
#include "program.h"

#include "hal_spi.h"

#include <string.h>

/* A target in mode 0 or 3 that answers with the complement of what came one byte earlier */
static struct {
    int bit;
    uint8_t in, out, heard[32];
    size_t n;
    bool selected;
    nh_time fall, rise, first, last;
} target;
enum { SELECT = PIN_GPIO13 };
static void show(void *level) {
    bench_wire(b, PIN_GPIO12, level ? NH_HIGH : NH_LOW);
}
static void target_sees(int pin, bool high) {
    if (pin == SELECT) {
        target.selected = !high;
        *(high ? &target.rise : &target.fall) = bench_now(b);
        target.bit = 0;
        target.out = 0xa5;
        target.first = 0;
        at(bench_now(b), show, (void *)1);
    } else if (pin == PIN_GPIO10 && target.selected && high) {
        target.first = target.first ? target.first : bench_now(b);
        target.last = bench_now(b);
        target.in = (uint8_t)(target.in << 1 | bench_level(b, PIN_GPIO11));
        if (++target.bit == 8) {
            target.heard[target.n++] = target.in;
            target.out = (uint8_t)~target.in;
            target.bit = 0;
        }
    } else if (pin == PIN_GPIO10 && target.selected) {
        at(bench_now(b), show, (void *)(uintptr_t)(target.out >> (7 - target.bit) & 1));
    }
}

#define SLOWEST (RIG_HERTZ / (254 * 256) + 1)

static void spi_exchanges(void) {
    static const hal_spi bus = HAL_SPI(GPIO10, GPIO11, GPIO12, SPI1);
    static const hal_pin select = HAL_PIN(GPIO13);
    static const struct {
        uint32_t asked, made;
        int mode;
    } rows[] = {{RIG_HERTZ / 14, RIG_HERTZ / 14, 0},
                {1000000, 1000000, 3},
                {RIG_HERTZ / 2 - 1, RIG_HERTZ / 4, 0},
                {RIG_HERTZ / 7, RIG_HERTZ / 8, 3}};
    for (size_t i = 0; i < sizeof rows / sizeof *rows; i++) {
        program_start();
        memset(&target, 0, sizeof target);
        hal_pin_write(select, true);
        hal_pin_mode(select, HAL_OUT);
        watch(target_sees);
        CHECK(hal_spi_init(bus, rows[i].asked, rows[i].mode) == HAL_OK);
        CHECK(bench_level(b, PIN_GPIO10) == (rows[i].mode == 3));
        hal_spi_gap(bus, 100);
        static const uint8_t out[9] = "register";
        uint8_t in[9];
        double bit = 1e12 / rows[i].made;
        hal_spi_exchange(bus, select, out, in, 9);
        CHECK(target.n == 9 && !memcmp(target.heard, out, 9));
        CHECK(in[0] == 0xa5);
        for (int k = 1; k < 9; k++)
            CHECK(in[k] == (uint8_t)~out[k - 1]);
        CHECK(target.first - target.fall >= 100 * NH_NS && target.rise - target.last >= 100 * NH_NS);
        CHECK((double)(target.last - target.first) >= 71 * bit * 0.999);
        target.n = 0;
        CHECK(hal_spi_exchange16(bus, select, 0x1234) == (0xa500 | (uint8_t)~0x12));
        CHECK(target.n == 2 && target.heard[0] == 0x12 && target.heard[1] == 0x34);
        hal_spi_exchange(bus, select, NULL, in, 1);
        CHECK(target.heard[2] == 0 && in[0] == 0xa5);
    }
    /* The slowest: clk_peri / 254 / 256 */
    CHECK(hal_spi_init(bus, SLOWEST, 0) == HAL_OK && hal_spi_init(bus, SLOWEST - 1, 0) == HAL_ERANGE);
    CHECK(hal_spi_init(bus, 0, 0) == HAL_ERANGE);
#define HERTZ_IN_MODE_1 (RIG_HERTZ / 100)
    CHECK(hal_spi_init(bus, HERTZ_IN_MODE_1, 1) == HAL_OK);
    uint8_t many[40];
    nh_time from = bench_now(b);
    hal_spi_exchange(bus, HAL_NO_PIN, NULL, many, sizeof many);
    CHECK_NEAR((double)(bench_now(b) - from), 321 * 1e12 / HERTZ_IN_MODE_1, 2e6);
}

int main(void) {
    RUN(spi_exchanges);
    return verdict();
}
