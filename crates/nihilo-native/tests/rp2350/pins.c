/* pins.c - pads, their latches, their interrupts, and SIO. DS 3.1, 9. */
#include "rig.h"

#include <stdio.h>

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

static const int pin_of[] = {PIN_GPIO0,  PIN_GPIO1,  PIN_GPIO2,  PIN_GPIO3,  PIN_GPIO4,  PIN_GPIO5,
                             PIN_GPIO6,  PIN_GPIO7,  PIN_GPIO8,  PIN_GPIO9,  PIN_GPIO10, PIN_GPIO11,
                             PIN_GPIO12, PIN_GPIO13, PIN_GPIO14, PIN_GPIO15, PIN_GPIO16, PIN_GPIO17,
                             PIN_GPIO18, PIN_GPIO19, PIN_GPIO20, PIN_GPIO21, PIN_GPIO22, PIN_GPIO23,
                             PIN_GPIO24, PIN_GPIO25, PIN_GPIO26, PIN_GPIO27, PIN_GPIO28, PIN_GPIO29};
enum { F_UART = 2, F_PWM = 4, F_UART_DATA = 11 };
static bool exists(uint32_t pad, uint32_t function) {
    return function != F_UART_DATA || pad % 4 > 1;
}
static uint32_t pads(uint32_t function, nh_out level) {
    uint32_t which = 0;
    for (uint32_t n = 0; n < 30; n++)
        set(IO_CTRL(n), exists(n, function) ? function : 31);
    run_for(NH_US);
    for (int n = 0; n < 30; n++)
        which |= (uint32_t)(bench_drives(b, pin_of[n]) == level) << n;
    return which;
}
static uint32_t mask(const char *list) {
    uint32_t which = 0;
    for (int n, used; sscanf(list, "%d%n", &n, &used) == 1; list += used)
        which |= BIT(n);
    return which;
}
/* Which pad has which output, as src/rp2350/rp2350a_interface_pins.json of the maker's SDK lists them. */
TEST(functions) {
    static const char *const tx[] = {"0 2 12 14 16 18 28", "4 6 8 10 20 22 24 26"};
    static const char *const rts[] = {"3 15 19", "7 11 23 27"};
    static const char *const channels[] = {"0 16", "1 17", "2 18",  "3 19",  "4 20",  "5 21",  "6 22", "7 23",
                                           "8 24", "9 25", "10 26", "11 27", "12 28", "13 29", "14",   "15"};
    enum { IBRD = 0x24, LCR_H = 0x2c, CR = 0x30, UARTEN = 1, TXE = 1 << 8 };
    enum { WLEN8 = 3 << 5, FEN = 16, RTS = 1 << 11, TOP = 9, ALWAYS = TOP + 1 };
    rig_start();
    rig_fast();
    unreset(BIT(6) | BIT(9) | BIT(16) | BIT(26) | BIT(27));
    for (uint32_t n = 0; n < 30; n++)
        set(PADS_GPIO(n), IE);
    static const uint32_t uart[] = {UART0_, UART1_};
    for (uint32_t n = 0; n < 2; n++) {
        set(uart[n] + IBRD, 9);
        set(uart[n] + LCR_H, WLEN8 | FEN);
    }
    for (uint32_t n = 0; n < 2; n++) {
        set(uart[n] + CR, UARTEN | TXE);
        set(uart[!n] + CR, UARTEN | TXE);
        uint32_t sends = 0;
        for (uint32_t pad = 0; pad < 60; pad++) {
            if (!exists(pad % 30, pad < 30 ? F_UART : F_UART_DATA))
                continue;
            set(IO_CTRL(pad % 30), pad < 30 ? F_UART : F_UART_DATA);
            CHECK(bench_drives(b, pin_of[pad % 30]) != NH_LOW || (pad < 30 && pad % 4 == 3));
            set(uart[n], 0);
            run_for(5 * NH_US);
            if (pad % 4 != 3 || pad >= 30)
                sends |= (uint32_t)(bench_drives(b, pin_of[pad % 30]) == NH_LOW) << pad % 30;
            run_for(10 * NH_US);
            set(IO_CTRL(pad % 30), 31);
        }
        CHECK(sends == mask(tx[n]));
        set(uart[n] + CR, UARTEN | TXE | RTS);
        CHECK(pads(F_UART, NH_LOW) == mask(rts[n]));
        CHECK(!pads(F_UART_DATA, NH_LOW));
    }
    for (uint32_t n = 0; n < 16; n++) {
        for (uint32_t slice = 0; slice < 8; slice++) {
            set(PWM_CSR(slice), 0);
            set(PWM_CTR(slice), 0);
            set(PWM_TOP(slice), TOP);
            set(PWM_CC(slice), slice == n / 2 ? ALWAYS << 16 * (n % 2) : 0);
            set(PWM_CSR(slice), 1);
        }
        run_for(500 * NH_US); /* the first period has the TOP of the reset, 65535 */
        CHECK(pads(F_PWM, NH_HIGH) == mask(channels[n]));
    }
}

TEST(says_what_is_wrong) {
    ready();
    set(RESETS_RESET + 0x2000, BIT(6));
    set(IO_CTRL(0), F_SIO);
    expect_fault("IO_BANK0 is used while it is held in reset");
    unreset(BIT(6));
    set(IO_CTRL(0), 12);
    expect_fault("GPIO0 has no function 12");
    set(IO_CTRL(12), 0); /* HSTX */
    expect_fault("is not modelled");
    get(0x50200000);
    expect_fault("PIO0");
    unreset(BIT(5));
    get(0x400c0000);
    expect_fault("HSTX");
}

int main(void) {
    RUN(starts);
    RUN(output);
    RUN(overrides);
    RUN(input);
    RUN(interrupts);
    RUN(bus);
    RUN(functions);
    RUN(says_what_is_wrong);
    return verdict();
}
