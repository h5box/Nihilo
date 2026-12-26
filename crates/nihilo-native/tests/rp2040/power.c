/* power.c - what resets this chip and what it remembers, and the way to its flash. DS 2.8, 2.12, 4.10. */
#include "rig.h"

enum { HAD_POR = BIT(8), HAD_RUN = BIT(16) };

/* DS 2.12.8 */
TEST(says_why_it_starts) {
    rig_start();
    CHECK(get(CHIP_RESET) == HAD_POR && get(WATCHDOG_REASON) == 0);
    set(WATCHDOG_SCRATCH(0), 5);
    bench_wire(b, PIN_RUN, NH_LOW);
    run_for(NH_US);
    CHECK(!rig_runs());
    bench_wire(b, PIN_RUN, NH_HIGH);
    run_for(20 * NH_MS);
    CHECK(rig_runs());
    CHECK(get(CHIP_RESET) == HAD_RUN && get(WATCHDOG_SCRATCH(0)) == 0);
}

/* DS 2.12.3.1: the detector is at 0.86 V after a reset. */
TEST(browns_out) {
    rig_start();
    for (int volts = 0; volts < 2; volts++) {
        double v = volts ? 0.8 : 0.95;
        bench_volts(b, PIN_DVDD_23, v);
        bench_volts(b, PIN_DVDD_50, v);
        run_for(100 * NH_US);
        CHECK(rig_runs() == !volts);
    }
}

/* What the ROM has let go of, by its source, and what boot2.c needs */
TEST(leaves_the_blocks_as_they_are) {
    rig_start();
    uint32_t held = get(RESETS_RESET);
    CHECK(held & R_UART0 && held & R_PWM && !(held & BIT(6)) && !(held & BIT(9)));
    get(UART0_);
    expect_fault("UART0 is used while it is held in reset");
}

enum {
    SSI = 0x18000000u,
    CTRLR0 = SSI + 0x00,
    SSIENR = SSI + 0x08,
    SER = SSI + 0x10,
    BAUDR = SSI + 0x14,
    RXFLR = SSI + 0x24,
    DR = SSI + 0x60,
};

/* W25Q16JV, 8.1.1: 9Fh answers with the maker, the kind and the size: 2 to the 0x15. */
TEST(the_flash_tells_what_it_is) {
    rig_start();
    set(SSIENR, 0);
    set(BAUDR, 4);
    set(CTRLR0, 7 << 16);
    set(SER, 1);
    set(SSIENR, 1);
    set(DR, 0x9f);
    for (int i = 0; i < 3; i++)
        set(DR, 0);
    CHECK(wait_bits(RXFLR, 0xff, 4, NH_MS));
    get(DR);
    CHECK(get(DR) == 0xef && get(DR) == 0x40 && get(DR) == 0x15);
}

/* DS 2.15.3 and table 624: 1.15 V is allowed, 1.20 V is not. */
TEST(says_what_the_core_cannot_bear) {
    rig_start();
    enum { VREG = 0x40064000u };
    set(VREG, 12 << 4 | 1);
    run_for(NH_US);
    no_fault();
    set(VREG, 13 << 4 | 1);
    run_for(NH_US);
    expect_fault("VSEL in VREG");
}

/* DS 2.8.1.1: the upper scratch registers say where a chip goes on that has not lost its supply, once. */
TEST(goes_on_where_it_is_told) {
    enum { SCRATCH = 0x4005800c, CTRL = 0x40058000, MAGIC = 0xb007c0d3, STACK = 0x20001000, ENTRY = 0x20000201 };
    rig_start();
    set(SCRATCH, 0x1234);
    set(SCRATCH + 16, MAGIC);
    set(SCRATCH + 20, ENTRY ^ (0u - (uint32_t)MAGIC));
    set(SCRATCH + 24, STACK);
    set(SCRATCH + 28, ENTRY);
    set(0x40010008, 0x1fffc);
    set(CTRL, BIT(31));
    run_for(10 * NH_MS);
    CHECK(rig_runs() && core()->cpu.pc == (ENTRY & ~1u) && core()->cpu.x[13] == STACK);
    CHECK(get(SCRATCH) == 0x1234 && get(SCRATCH + 16) == 0 && get(CTRL + 8) == 2);
    /* Not a second time, and not if the second word is wrong */
    set(SCRATCH + 16, MAGIC);
    set(SCRATCH + 20, ENTRY);
    set(0x40010008, 0x1fffc);
    set(CTRL, BIT(31));
    run_for(10 * NH_MS);
    CHECK(rig_runs() && core()->cpu.pc != (ENTRY & ~1u));
    /* REASON has the last one only, and PSM_WDSEL and the pauses stay: rp2040-dog-silicon-b2.txt of examples/truth */
    set(CTRL, 0);
    set(CTRL + 0x2c, BIT(9) | 12);
    set(CTRL + 4, 2000);
    set(CTRL, BIT(30));
    run_for(10 * NH_MS);
    CHECK(rig_runs() && get(CTRL + 8) == 1 && get(0x40010008) == 0x1fffc && !(get(CTRL) & 7u << 24));
}

/* examples/truth/records/rp2040-current-silicon-b2.txt, in the cable of a board: at rest 20.10 mA more at 125 MHz than
 * at 12 MHz, and up to 3.78 mA more with a core that works than without, 1.85 at least. */
TEST(draws_what_a_real_one_draws) {
    rig_start();
    rig_fast();
    double works = bench_load(b, PIN_DVDD_23);
    set(CLK_SYS_DIV, 10 << 8);
    double slowly = bench_load(b, PIN_DVDD_23);
    set(CLK_SYS_DIV, BIT(8));
    wfi();
    double rests = bench_load(b, PIN_DVDD_23);
    CHECK(works - rests > 1.85e-3 && works - rests < 3.78e-3);
    CHECK_NEAR((works - slowly) / 112.5e6 - (works - rests) / 125e6, 20.10e-3 / 113e6, 1e-13);
}

int main(void) {
    RUN(says_why_it_starts);
    RUN(browns_out);
    RUN(leaves_the_blocks_as_they_are);
    RUN(the_flash_tells_what_it_is);
    RUN(says_what_the_core_cannot_bear);
    RUN(goes_on_where_it_is_told);
    RUN(draws_what_a_real_one_draws);
    return verdict();
}
