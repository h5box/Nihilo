/* pins.c - ports, EXINT, and what the chip does with PB8 in a reset: chapters 6 to 8 of the reference manual. */
#include "rig.h"

/* 6.3.11 and 6.3.12: registers that an STM32F4 does not have */
TEST(clears_and_toggles) {
    rig_start();
    set(CRM_AHBEN1, 0x27);
    clear_bits(CFGR(B), 2);
    CHECK(bench_drives(b, PIN_PB0) == NH_LOW);
    set(SCR(B), 1);
    CHECK(bench_drives(b, PIN_PB0) == NH_HIGH);
    set(CLR(B), 1);
    CHECK(bench_drives(b, PIN_PB0) == NH_LOW);
    set(TOGR(B), 1);
    CHECK(bench_drives(b, PIN_PB0) == NH_HIGH);
    set(TOGR(B), 1);
    CHECK(get(ODT(B)) == 0);
    no_fault();
}

/* Port F is the number 5 of EXINT (7.2.3). */
TEST(edges) {
    rig_start();
    set(CRM_AHBEN1, 0x27);
    set(CRM_APB2EN, BIT(14));
    bench_wire(b, PIN_PF0, NH_LOW);
    clear_bits(CFGR(F), 3);
    set(SCFG_EXINTC(0), 5);
    set(EXINT_INTEN, 1);
    set(EXINT_POLCFG1, 1);
    bench_wire(b, PIN_PF0, NH_HIGH);
    CHECK(get(EXINT_INTSTS) == 1);
    set(EXINT_INTSTS, 1);
    bench_wire(b, PIN_PF0, NH_LOW);
    CHECK(get(EXINT_INTSTS) == 0);
    no_fault();
}

/* Errata sheet, 1.3.2: a resistor pulls PB8 low until the program begins. */
TEST(pulled_in_a_reset) {
    rig_new();
    bench_power(b, true);
    CHECK(bench_pulls(b, PIN_PB8) == NH_LOW && bench_pulls(b, PIN_PB9) == NH_Z);
    rig_start();
    CHECK(bench_pulls(b, PIN_PB8) == NH_Z);
}

/* The ROM table of the core says who made the chip: page 9 and number 0x3b of JEP106, the list of JEDEC in OpenOCD's
 * jep106.inc, where a debugger finds "ArteryTek". */
TEST(says_who_made_it) {
    rig_start();
    uint32_t pidr1 = get(0xe00fffe4), pidr2 = get(0xe00fffe8), pidr4 = get(0xe00fffd0);
    CHECK((pidr4 & 15) == 9 && pidr2 & 8 && ((pidr2 & 7) << 4 | pidr1 >> 4) == 0x3b);
    CHECK(get(0xe00ffff0) == 0x0d && get(0xe00ffff4) == 0x10 && get(0xe00ffff8) == 0x05 && get(0xe00ffffc) == 0xb1);
    no_fault();
}

int main(void) {
    RUN(clears_and_toggles);
    RUN(edges);
    RUN(pulled_in_a_reset);
    RUN(says_who_made_it);
    return verdict();
}
