/* MT6835: its clock waits for 100 ns after CS has fallen, also from a controller that sends whole words. */
#include "bench.h"

extern const nh_model mt6835_model;

/* A frame of 24 bits, so long after CS has fallen and with such bits. */
static int frame(bench *b, nh_time before, nh_time bit) {
    int told = bench_faults(b);
    bench_wire(b, PIN_CSN, NH_LOW);
    bench_spi(b, PORT_SPI, 0, 0);
    bench_run(b, bench_now(b) + before);
    for (int i = 24 - 1; i >= 0; i--)
        bench_word(b, PORT_SPI, 0x300300u >> i & 1, 1, bit);
    bench_wire(b, PIN_CSN, NH_HIGH);
    bench_run(b, bench_now(b) + NH_US);
    return bench_faults(b) - told;
}

/* The same frame as edges, as the runtime makes them for those who read edges: the first one half a bit after the
 * start, the last one with the end. */
static int edges(bench *b, nh_time before, nh_time bit) {
    int told = bench_faults(b);
    bench_wire(b, PIN_CSN, NH_LOW);
    bench_run(b, bench_now(b) + before);
    for (int i = 24 - 1; i >= 0; i--) {
        bench_run(b, bench_now(b) + bit / 2);
        bench_wire(b, PIN_MOSI, 0x300300u >> i & 1 ? NH_HIGH : NH_LOW);
        bench_wire(b, PIN_SCK, NH_LOW);
        bench_run(b, bench_now(b) + bit / 2);
        bench_wire(b, PIN_SCK, NH_HIGH);
    }
    bench_wire(b, PIN_CSN, NH_HIGH);
    bench_run(b, bench_now(b) + NH_US);
    return bench_faults(b) - told;
}

int main(void) {
    bench *b = bench_new(&mt6835_model, BENCH_PINS);
    BENCH_DEFAULTS(b);
    bench_volts(b, PIN_VDD, 5);
    bench_wire(b, PIN_CSN, NH_HIGH);
    bench_wire(b, PIN_SCK, NH_HIGH);
    bench_power(b, true);
    bench_run(b, 50 * NH_MS);
    CHECK(frame(b, 60 * NH_NS, 100 * NH_NS) == 0 && edges(b, 60 * NH_NS, 100 * NH_NS) == 0);
    CHECK(frame(b, 40 * NH_NS, 100 * NH_NS) == 1 && edges(b, 40 * NH_NS, 100 * NH_NS) == 1);
    bench_free(b);
    return 0;
}
