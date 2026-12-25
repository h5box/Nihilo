/* A clock at OSC1 that comes edge by edge, and ends without a word. */
#include "bench.h"

#include <stddef.h>

#define HALF ((nh_time)62500) /* of a period of 8 MHz, in ps */

extern const nh_model mcp2515;

static void ticks(bench *b, int count) {
    for (int i = 0; i < count; i++) {
        bench_wire(b, PIN_OSC1, i & 1 ? NH_LOW : NH_HIGH);
        bench_run(b, bench_now(b) + HALF);
    }
}

static void write(bench *b, uint8_t address, uint8_t value) {
    const uint8_t bytes[] = {2, address, value};
    bench_wire(b, PIN_CS, NH_LOW);
    for (int i = 0; i < 3; i++) {
        bench_spi(b, PORT_SPI, bytes[i], 8);
        ticks(b, 20);
    }
    bench_wire(b, PIN_CS, NH_HIGH);
    ticks(b, 20);
}

int main(void) {
    bench *b = bench_new(&mcp2515, BENCH_PINS);
    BENCH_DEFAULTS(b);
    bench_volts(b, PIN_VDD, 5);
    bench_wire(b, PIN_CS, NH_HIGH);
    bench_wire(b, PIN_RESET, NH_HIGH);
    bench_power(b, true);
    bench_wire(b, PIN_RESET, NH_LOW);
    ticks(b, 100);
    bench_wire(b, PIN_RESET, NH_HIGH);
    ticks(b, 80000); /* 5 ms: the crystal of the catalog would have started, too */

    write(b, 0x2a, 0x00); /* CNF1: 500 kbit/s from 8 MHz */
    write(b, 0x29, 0x90); /* CNF2 */
    write(b, 0x28, 0x02); /* CNF3 */
    write(b, 0x60, 0x60); /* RXB0CTRL and RXB1CTRL: whatever comes, without a filter */
    write(b, 0x70, 0x60);
    write(b, 0x0f, 0x00); /* CANCTRL: normal */
    ticks(b, 2000);
    CHECK(bench_listens(b, PORT_CAN) != NULL);

    /* Without a clock nothing counts the bits on the bus. */
    bench_run(b, bench_now(b) + 50 * NH_US);
    CHECK(bench_listens(b, PORT_CAN) == NULL);

    /* It comes back, and so does the chip after its 128 periods. */
    ticks(b, 4000);
    CHECK(bench_listens(b, PORT_CAN) != NULL);
    CHECK(bench_faults(b) == 0);
    bench_free(b);
    return 0;
}
