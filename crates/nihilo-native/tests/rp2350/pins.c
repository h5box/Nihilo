/* pins.c - pads, their latches, their interrupts, and SIO. DS 3.1, 9. */
#include "rig.h"

enum { IRQ_IO_BANK0 = 21, ISO = BIT(8), OD = BIT(7), IE = BIT(6), PUE = BIT(3), PDE = BIT(2), SCHMITT = 2, F_SIO = 5 };

static void ready(void) {
    rig_start();
    rig_fast();
    unreset(BIT(6) | BIT(9));
}

/* DS table 659: GPIO0 to 25 begin with their pull-down resistors, isolated and with the input off. */
TEST(starts) {
    rig_start();
    CHECK(get(PADS_GPIO(0)) == 0x116);
    CHECK((get(IO_CTRL(0)) & 31) == 31);
    CHECK(bench_drives(b, PIN_GPIO0) == NH_Z && bench_pulls(b, PIN_GPIO0) == NH_LOW);
}

TEST(output) {
    ready();
    set(SIO_GPIO_OUT_SET, BIT(7));
    set(SIO_GPIO_OE_SET, BIT(7));
    set(IO_CTRL(7), F_SIO);
    CHECK(bench_drives(b, PIN_GPIO7) == NH_Z); /* DS 9.7: isolated, it stays as it was */
    set(PADS_GPIO(7), IE | SCHMITT);
    CHECK(bench_drives(b, PIN_GPIO7) == NH_HIGH && bench_pulls(b, PIN_GPIO7) == NH_Z);
    set(SIO_GPIO_OUT_XOR, BIT(7));
    CHECK(bench_drives(b, PIN_GPIO7) == NH_LOW);
    /* Once latched it holds its level, whatever becomes of the registers. */
    on(PADS_GPIO(7), ISO);
    set(SIO_GPIO_OUT_SET, BIT(7));
    CHECK(bench_drives(b, PIN_GPIO7) == NH_LOW);
    off(PADS_GPIO(7), ISO);
    CHECK(bench_drives(b, PIN_GPIO7) == NH_HIGH);
    on(PADS_GPIO(7), OD);
    CHECK(bench_drives(b, PIN_GPIO7) == NH_Z);
    off(PADS_GPIO(7), OD);
    set(SIO_GPIO_OE_CLR, BIT(7));
    CHECK(bench_drives(b, PIN_GPIO7) == NH_Z);
}

/* DS 9.11.1: OUTOVER, OEOVER and INOVER invert a signal or replace it. */
TEST(overrides) {
    ready();
    set(PADS_GPIO(3), IE);
    set(IO_CTRL(3), F_SIO | 3 << 12 | 3 << 14);
    CHECK(bench_drives(b, PIN_GPIO3) == NH_HIGH);
    set(IO_CTRL(3), F_SIO | 1 << 12 | 3 << 14);
    set(SIO_GPIO_OUT_SET, BIT(3));
    CHECK(bench_drives(b, PIN_GPIO3) == NH_LOW);
}

TEST(input) {
    ready();
    bench_wire(b, PIN_GPIO9, NH_HIGH);
    set(IO_CTRL(9), F_SIO);
    CHECK(!(get(SIO_GPIO_IN) & BIT(9))); /* DS 9.11.3: IE is off */
    set(PADS_GPIO(9), IE | PDE);
    CHECK(get(SIO_GPIO_IN) & BIT(9));
    bench_wire(b, PIN_GPIO9, NH_Z);
    CHECK(!(get(SIO_GPIO_IN) & BIT(9)));
    set(PADS_GPIO(9), IE | PUE);
    CHECK(get(SIO_GPIO_IN) & BIT(9));
}

static void rises(void *arg) {
    (void)arg;
    bench_wire(b, PIN_GPIO12, NH_HIGH);
}

/* DS 9.5: four events for each pin, the two edges until somebody clears them. */
TEST(interrupts) {
    ready();
    bench_wire(b, PIN_GPIO12, NH_LOW);
    set(PADS_GPIO(12), IE);
    set(IO_CTRL(12), F_SIO);
    enable(IRQ_IO_BANK0);
    set(IO_INTR0 + 4, 0xf << 16);
    set(IO_PROC0_INTE0 + 4, BIT(19)); /* EDGE_HIGH of pin 12 */
    at(bench_now(b) + 10 * NH_US, rises, NULL);
    run_for(9 * NH_US);
    CHECK(entered() == NO_HANDLER);
    run_for(2 * NH_US);
    CHECK(entered() == IRQ_IO_BANK0);
    CHECK(get(IO_PROC0_INTS0 + 4) == BIT(19));
    set(IO_INTR0 + 4, BIT(19));
    leave();
    CHECK(entered() == NO_HANDLER);
    /* A level asks as long as it is there. */
    set(IO_PROC0_INTE0 + 4, BIT(17));
    CHECK(entered() == IRQ_IO_BANK0);
    bench_wire(b, PIN_GPIO12, NH_LOW);
    leave();
    CHECK(entered() == NO_HANDLER);
}

/* DS 2.1.3 and 2.1.5 */
TEST(bus) {
    ready();
    set(PADS_GPIO(1), 0);
    on(PADS_GPIO(1), IE | PUE);
    set(PADS_GPIO(1) + 0x1000, PUE | PDE);
    CHECK(get(PADS_GPIO(1)) == (IE | PDE));
    set8(PADS_GPIO(1), 0x55); /* a byte is written over the whole word: bit 8 as well */
    CHECK(get(PADS_GPIO(1)) == 0x155);
    CHECK(get8(PADS_GPIO(1) + 1) == 1);
}

TEST(says_what_is_wrong) {
    ready();
    set(RESETS_RESET + 0x2000, BIT(6));
    set(IO_CTRL(0), F_SIO);
    expect_fault("IO_BANK0 is used while it is held in reset");
    unreset(BIT(6));
    set(IO_CTRL(0), 12);
    expect_fault("GPIO0 has no function 12");
    set(IO_CTRL(0), 6);
    expect_fault("is not modelled");
    get(0x50200000);
    expect_fault("PIO0");
}

int main(void) {
    RUN(starts);
    RUN(output);
    RUN(overrides);
    RUN(input);
    RUN(interrupts);
    RUN(bus);
    RUN(says_what_is_wrong);
    return verdict();
}
