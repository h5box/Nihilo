/* TM1637 against its datasheet V2.6: the diagrams of page 4, the commands of page 5, the table of the keys. */
#include "bench.h"

extern const nh_model tm1637;

static bench *b;

static void line(int pin, bool high) {
    bench_wire(b, pin, high ? NH_HIGH : NH_LOW);
    bench_run(b, bench_now(b) + 2 * NH_US);
}
static void start(void) {
    line(PIN_DIO, true);
    line(PIN_CLK, true);
    line(PIN_DIO, false);
    line(PIN_CLK, false);
}
static void stop(void) {
    line(PIN_DIO, false);
    line(PIN_CLK, true);
    line(PIN_DIO, true);
}
static void put(uint8_t v) {
    for (int i = 0; i < 8; i++) {
        line(PIN_DIO, v >> i & 1);
        line(PIN_CLK, true);
        CHECK(bench_drives(b, PIN_DIO) == NH_Z);
        line(PIN_CLK, false);
    }
    /* From the eighth falling edge to the end of the ninth clock. */
    CHECK(bench_drives(b, PIN_DIO) == NH_LOW);
    line(PIN_CLK, true);
    CHECK(bench_drives(b, PIN_DIO) == NH_LOW);
    line(PIN_CLK, false);
}
static void command(uint8_t v) {
    start();
    put(v);
    CHECK(bench_drives(b, PIN_DIO) == NH_Z);
    stop();
}
static uint8_t key(void) {
    uint8_t in = 0;
    start();
    put(0x42);
    for (int i = 0; i < 8; i++) {
        line(PIN_CLK, true);
        in |= (uint8_t)((bench_drives(b, PIN_DIO) != NH_LOW) << i);
        line(PIN_CLK, false);
    }
    line(PIN_CLK, true);
    line(PIN_CLK, false);
    stop();
    return in;
}

/* Which segments are on at that grid, looked for during a frame; and for how long. */
static int seen(int grid, double *time) {
    int what = 0, n = 0;
    for (int i = 0; i < 3500; i++) {
        bench_run(b, bench_now(b) + NH_US);
        if (bench_tuned(b, ELEM_GRID1_CLOSED + (ELEM_GRID2_CLOSED - ELEM_GRID1_CLOSED) * grid) != 1)
            continue;
        n++;
        what = 0;
        for (int k = 0; k < 8; k++)
            if (bench_tuned(b, ELEM_SEG1_AMPS + (ELEM_SEG2_AMPS - ELEM_SEG1_AMPS) * k) > 0)
                what |= 1 << k;
    }
    if (time)
        *time = n * 1e-6;
    return n ? what : -1;
}

/* A key between this segment and a K, held for two frames. */
static uint8_t press(int segment, int k) {
    for (int i = 0; i < 7000; i++) {
        bool other = false;
        for (int n = 1; n <= 6; n++)
            other |= bench_tuned(b, ELEM_GRID1_CLOSED + (ELEM_GRID2_CLOSED - ELEM_GRID1_CLOSED) * (n - 1)) == 1;
        bool low = bench_tuned(b, ELEM_SEG1_AMPS + (ELEM_SEG2_AMPS - ELEM_SEG1_AMPS) * segment) > 0;
        bench_wire(b, k, low && !other ? NH_LOW : NH_HIGH);
        bench_run(b, bench_now(b) + NH_US);
    }
    bench_wire(b, k, NH_HIGH);
    return key();
}

int main(void) {
    double t;
    b = bench_new(&tm1637, BENCH_PINS);
    BENCH_DEFAULTS(b);
    bench_volts(b, PIN_VDD, 5);
    bench_wire(b, PIN_CLK, NH_HIGH);
    bench_wire(b, PIN_DIO, NH_HIGH);
    bench_wire(b, PIN_K1, NH_HIGH);
    bench_wire(b, PIN_K2, NH_HIGH);
    bench_power(b, true);
    CHECK(seen(0, NULL) == -1); /* dark until it is told */
    /* The address counts up. */
    command(0x40);
    start();
    put(0xc0);
    for (int i = 1; i <= 7; i++)
        put((uint8_t)(0x11 * i)); /* the seventh is lost */
    stop();
    command(0x8f);
    for (int i = 0; i < 6; i++)
        CHECK(seen(i, &t) == 0x11 * (i + 1));
    /* 14/16 of a digit; the length of a digit is an estimate. */
    CHECK_NEAR(t, 500e-6 * 14 / 16, 3e-6);
    command(0x88);
    seen(5, &t);
    CHECK_NEAR(t, 500e-6 / 16, 3e-6);
    /* The address stays. */
    command(0x44);
    start();
    put(0xc3);
    put(0x0f);
    put(0xf0);
    stop();
    CHECK(seen(3, NULL) == 0xf0);
    CHECK(seen(4, NULL) == 0x55);
    /* Interrupted within a byte: nothing of it counts. */
    start();
    line(PIN_DIO, true);
    line(PIN_CLK, true);
    line(PIN_CLK, false);
    stop();
    CHECK(seen(4, NULL) == 0x55);
    /* The keys, page 2: 1110_1111 at K1 and 1111_0111 at K2 for SG1, 0000_1111 for SG8, first bit first. */
    CHECK(key() == 0xff);
    CHECK(press(0, PIN_K1) == 0xf7);
    CHECK(press(0, PIN_K2) == 0xef);
    CHECK(press(1, PIN_K1) == 0xf6);
    CHECK(press(7, PIN_K1) == 0xf0);
    CHECK(press(7, PIN_K2) == 0xe8);
    bench_run(b, bench_now(b) + 4 * NH_MS);
    CHECK(key() == 0xff);
    command(0x80);
    CHECK(seen(0, NULL) == -1);
    CHECK(bench_faults(b) == 0);
    bench_free(b);
    return 0;
}
