/* AS5047P: its clock waits for 350 ns after CS has fallen, also from a controller that sends whole words. */
#include "bench.h"

extern const nh_model as5047p_model;

/* A frame of 16 bits, so long after CS has fallen and with such bits. */
static int frame(bench *b, nh_time before, nh_time bit) {
    int told = bench_faults(b);
    bench_wire(b, PIN_CSN, NH_LOW);
    bench_spi(b, PORT_SPI, 0, 0);
    bench_run(b, bench_now(b) + before);
    for (int i = 16 - 1; i >= 0; i--)
        bench_word(b, PORT_SPI, 0u >> i & 1, 1, bit);
    bench_wire(b, PIN_CSN, NH_HIGH);
    bench_run(b, bench_now(b) + NH_US);
    return bench_faults(b) - told;
}

int main(void) {
    bench *b = bench_new(&as5047p_model, BENCH_PINS);
    BENCH_DEFAULTS(b);
    bench_volts(b, PIN_VDD, 5);
    bench_wire(b, PIN_CSN, NH_HIGH);
    bench_wire(b, PIN_CLK, NH_LOW);
    bench_power(b, true);
    bench_run(b, 50 * NH_MS);
    CHECK(frame(b, 360 * NH_NS, NH_US) == 0);
    CHECK(frame(b, 340 * NH_NS, NH_US) == 1);
    bench_free(b);
    return 0;
}
