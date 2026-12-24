/* hal_i2c.c - for all packages of STM32: the I2C controller of hal.h against what the header promises, and against a
 * target on two wires. */
#include "program.h"

#include "i2c_target.h"

static const struct {
    hal_i2c bus;
    int sda, scl;
} buses[] = {
#ifdef STM32G031
    {HAL_I2C(PB7, PB8, I2C1), PIN_PB7, PIN_PB8},
    {HAL_I2C(PA12, PA11, I2C2), PIN_PA12, PIN_PA11},
#elif defined STM32F405
    {HAL_I2C(PB7, PB8, I2C1), PIN_PB7, PIN_PB8},
    {HAL_I2C(PB11, PB10, I2C2), PIN_PB11, PIN_PB10},
    {HAL_I2C(PC9, PA8, I2C3), PIN_PC9, PIN_PA8},
#else
    {HAL_I2C(PB7, PB8, I2C1), PIN_PB7, PIN_PB8},
    {HAL_I2C(PA8, PA9, I2C2), PIN_PA8, PIN_PA9},
    {HAL_I2C(PB5, PA8, I2C3), PIN_PB5, PIN_PA8},
#ifdef BIG
    {HAL_I2C(PC7, PC6, I2C4), PIN_PC7, PIN_PC6},
#endif
#endif
};
static const hal_i2c bus = HAL_I2C(PB7, PB8, I2C1);

static void starts(uint32_t hertz) {
    program_start();
    t_new(PIN_PB8, PIN_PB7);
    hal_i2c_init(bus, hertz);
}

static void talks(void) {
    static const uint8_t out[] = {0x24, 0x0b, 0xff};
    for (size_t i = 0; i < sizeof buses / sizeof *buses; i++) {
        program_start();
        t_new(buses[i].scl, buses[i].sda);
        hal_i2c_init(buses[i].bus, 400000);
        CHECK(hal_i2c_write(buses[i].bus, TARGET_ADDRESS, out, 3) == HAL_OK);
        HEARD('S', 0x88, 0x24, 0x0b, 0xff, 'P');
        uint8_t in[4] = {0};
        CHECK(hal_i2c_read(buses[i].bus, TARGET_ADDRESS, in, 3) == HAL_OK);
        HEARD('S', 0x89, t_counts(0), t_counts(1), t_counts(2) | REFUSED, 'P');
        CHECK(in[0] == t_counts(0) && in[2] == t_counts(2) && !in[3]);
        CHECK(hal_i2c_write_read(buses[i].bus, TARGET_ADDRESS, out, 1, in, 2) == HAL_OK);
        HEARD('S', 0x88, 0x24, 'S', 0x89, t_counts(3), t_counts(4) | REFUSED, 'P');
        CHECK(in[0] == t_counts(3) && in[1] == t_counts(4) && in[2] == t_counts(2));
        CHECK(hal_i2c_write(buses[i].bus, TARGET_ADDRESS, NULL, 0) == HAL_OK);
        HEARD('S', 0x88, 'P');
    }
}

static void refusals(void) {
    starts(100000);
    uint8_t data[4] = {1, 2, 3, 4};
    CHECK(hal_i2c_write(bus, 0x10, data, 4) == HAL_ENACK);
    HEARD('S', 0x20 | REFUSED, 'P');
    CHECK(hal_i2c_read(bus, 0x10, data, 4) == HAL_ENACK);
    HEARD('S', 0x21 | REFUSED, 'P');
    CHECK(hal_i2c_write_read(bus, 0x10, data, 1, data, 1) == HAL_ENACK);
    HEARD('S', 0x20 | REFUSED, 'P');
    t.refuse = 2;
    CHECK(hal_i2c_write(bus, TARGET_ADDRESS, data, 4) == HAL_ENACK);
    HEARD('S', 0x88, 1, 2 | REFUSED, 'P');
    /* Nothing is left behind for the next one. */
    t.refuse = -1;
    CHECK(hal_i2c_write(bus, TARGET_ADDRESS, data, 2) == HAL_OK);
    HEARD('S', 0x88, 1, 2, 'P');
}

static void long_ones(void) {
    static uint8_t data[600];
    starts(400000);
    for (int i = 0; i < 600; i++)
        data[i] = (uint8_t)(7 * i);
    for (size_t n = 254; n <= 512; n += n == 256 ? 254 : 1) {
        CHECK(hal_i2c_write(bus, TARGET_ADDRESS, data, n) == HAL_OK);
        CHECK(t.count == (int)n + 3 && t.log[n + 1] == data[n - 1] && t.log[n + 2] == 'P');
        t.count = t.said = 0;
        uint8_t in[600] = {0};
        CHECK(hal_i2c_read(bus, TARGET_ADDRESS, in, n) == HAL_OK);
        for (size_t i = 0; i < n; i++)
            CHECK(in[i] == t_counts((int)i));
        CHECK(!in[n] && t.count == (int)n + 3 && t.log[n + 1] == (t_counts((int)n - 1) | REFUSED));
        t.count = 0;
    }
}

/* Table 10 of UM10204, with the slowest edges that it allows taken off: 300 ns, or 1000 ns up to
 * 100 kHz; never faster than asked for, and not much slower. */
static void times(void) {
    static const uint32_t rates[] = {21000, 50000, 100000, 100001, 250000, 384000, 400000};
    for (size_t i = 0; i < sizeof rates / sizeof *rates; i++) {
        starts(rates[i]);
        bool slow = rates[i] <= 100000;
        uint8_t data[2] = {0x55, 0};
        CHECK(hal_i2c_write_read(bus, TARGET_ADDRESS, data, 1, data, 2) == HAL_OK);
        CHECK(hal_i2c_write(bus, TARGET_ADDRESS, data, 1) == HAL_OK);
        double period = (double)t.period / 1e12;
        CHECK(period * rates[i] >= 1 && period * rates[i] < 1.1);
#define NOT_LESS(what, fast, slowly) CHECK(t.what >= (slow ? slowly : fast) * NH_NS)
        NOT_LESS(low, 1300u, 4700u);
        NOT_LESS(high, 600u, 4000u);
        NOT_LESS(setup, 400u, 1250u);
        NOT_LESS(hold, 300u, 300u);
        NOT_LESS(start_hold, 600u, 4000u);
        NOT_LESS(restart_setup, 600u, 4700u);
        NOT_LESS(stop_setup, 600u, 4000u);
        NOT_LESS(idle, 1300u, 4700u);
    }
}

static void slow_targets(void) {
    starts(400000);
    t.stretch = 2 * NH_MS;
    uint8_t in[2];
    CHECK(hal_i2c_read(bus, TARGET_ADDRESS, in, 2) == HAL_OK && in[1] == t_counts(1));
    t.count = 0;
    t.stretch = 60 * NH_MS; /* too long */
    t.others = true;
    nh_time began = bench_now(b);
    CHECK(hal_i2c_read(bus, TARGET_ADDRESS, in, 2) == HAL_ETIMEOUT);
    CHECK(bench_now(b) - began < 20 * NH_MS);
    CHECK(hal_i2c_write(bus, TARGET_ADDRESS, in, 1) == HAL_ETIMEOUT);
    /* When it has let go, everything is as before. */
    t.stretch = 0;
    program_runs(60 * NH_MS);
    CHECK(hal_i2c_write(bus, TARGET_ADDRESS, in, 1) == HAL_OK);
}

static uint8_t zeros(int n) {
    (void)n;
    return 0;
}

/* The chip was reset while a target sent a byte, and the target still waits for the clock. */
static void held(void) {
    for (int bit = 0; bit < 8; bit++) {
        starts(100000);
        t.others = true;
        t.says = zeros;
        t.in = t.addressed = t.reads = true;
        t.byte = 1;
        t.bit = bit;
        t_sda(T_LOW);
        uint8_t byte = 0x5a;
        t.count = 0;
        CHECK(hal_i2c_write(bus, TARGET_ADDRESS, &byte, 1) == HAL_OK);
        static const int last[] = {'P', 'S', 0x88, 0x5a, 'P'};
        CHECK(t.count >= 5 && !memcmp(t.log + t.count - 5, last, sizeof last));
    }
    /* Not to be freed */
    starts(100000);
    t.others = true;
    bench_wire(b, PIN_PB7, NH_LOW);
    CHECK(hal_i2c_write(bus, TARGET_ADDRESS, NULL, 0) == HAL_EBUS);
    bench_wire(b, PIN_PB7, NH_Z);
    bench_wire(b, PIN_PB8, NH_LOW);
    CHECK(hal_i2c_write(bus, TARGET_ADDRESS, NULL, 0) == HAL_ETIMEOUT);
    bench_wire(b, PIN_PB8, NH_Z);
    program_runs(NH_US);
    CHECK(hal_i2c_write(bus, TARGET_ADDRESS, NULL, 0) == HAL_OK);
}

int main(void) {
    RUN(talks);
    RUN(refusals);
    RUN(long_ones);
    RUN(times);
    RUN(slow_targets);
    RUN(held);
    return verdict();
}
