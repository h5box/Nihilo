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

int main(void) {
    RUN(clears_and_toggles);
    RUN(edges);
    RUN(pulled_in_a_reset);
    return verdict();
}
