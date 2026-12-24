/* power.c - how the chip starts, what resets it, and what the ROM wants to see. DS chapters 5 to 7. */
#include "rig.h"

#include <string.h>

static void wait_start(void) {
    run_for(NH_MS / 10);
    CHECK(!rig_runs());
    run_for(6 * NH_MS);
    CHECK(rig_runs());
}

TEST(power_on) {
    rig_start();
    CHECK(get(POWMAN_CHIP_RESET) & BIT(16));
    CHECK(get(WATCHDOG_REASON) == 0);
    /* What the ROM lets go of, from its source */
    CHECK((get(RESETS_RESET) & (BIT(0) | BIT(16) | BIT(26))) == (BIT(0) | BIT(16) | BIT(26)));
}

/* DS 7.6.3: RUN restarts the whole chip. */
TEST(run_pin) {
    rig_start();
    rig_fast();
    set(WATCHDOG_SCRATCH(0), 5);
    bench_wire(b, PIN_RUN, NH_LOW);
    run_for(10 * NH_MS);
    CHECK(!rig_runs());
    bench_wire(b, PIN_RUN, NH_Z);
    wait_start();
    CHECK(get(POWMAN_CHIP_RESET) & BIT(18));
    CHECK(get(WATCHDOG_SCRATCH(0)) == 0);
    CHECK(!(get(XOSC_STATUS) & BIT(31)));
}

/* DS 7.6.2: the brown-out detector looks at DVDD. */
TEST(core_voltage) {
    rig_start();
    bench_volts(b, PIN_DVDD_6, 0.9);
    run_for(60 * NH_US);
    CHECK(!rig_runs());
    bench_volts(b, PIN_DVDD_6, 0.95); /* above the one, below the other */
    run_for(10 * NH_MS);
    CHECK(!rig_runs());
    bench_volts(b, PIN_DVDD_6, 1.1);
    wait_start();
    CHECK(get(POWMAN_CHIP_RESET) & BIT(17));
}

/* DS 3.7.2 and 7.4: SYSRESETREQ starts the core again; the clocks and all blocks stay as they are. */
TEST(core_resets_itself) {
    rig_start();
    rig_fast();
    set(0xe000ed0c, 0x05fa0004);
    wait_start();
    CHECK(rig_hertz() > 149e6);
    CHECK(get(CLK_SYS_CTRL) == 1);
}

/* A program without the block that DS 5.9 describes */
TEST(needs_a_block) {
    rig_new();
    const nh_firmware *f = nh_firmware_of(NULL);
    uint8_t *flash = (uint8_t *)(uintptr_t)f->flash;
    memset(flash + 4 * RIG_VECTORS, 0, 20);
    bench_power(b, true);
    run_for(20 * NH_MS);
    expect_fault("the ROM finds no image");
}

/* DS 5.9.5.2: a second block at the end of the program, as the maker's own tools write it */
TEST(finds_a_loop_of_two_blocks) {
    enum { FIRST = 4 * RIG_VECTORS, LAST = 0x12340 };
    rig_new();
    uint8_t *flash = (uint8_t *)(uintptr_t)nh_firmware_of(NULL)->flash;
    const uint32_t first[] = {0xffffded3, 0x10210142, 0x000001ff, LAST - FIRST, 0xab123579};
    const uint32_t last[] = {0xffffded3, 0x000001fe, 0x000001ff, (uint32_t)(FIRST - LAST), 0xab123579};
    memcpy(flash + FIRST, first, sizeof first);
    memcpy(flash + LAST, last, sizeof last);
    rig_on();
    rig_new(); /* the same with a loop that does not close */
    flash = (uint8_t *)(uintptr_t)nh_firmware_of(NULL)->flash;
    memcpy(flash + FIRST, first, sizeof first);
    bench_power(b, true);
    run_for(20 * NH_MS);
    expect_fault("the ROM finds no image");
}

int main(void) {
    RUN(power_on);
    RUN(run_pin);
    RUN(core_voltage);
    RUN(core_resets_itself);
    RUN(needs_a_block);
    RUN(finds_a_loop_of_two_blocks);
    return verdict();
}
