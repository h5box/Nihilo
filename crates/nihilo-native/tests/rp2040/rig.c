#include "rig.h"

#include "../bench/cortex_rig.c"

/* boot2.c, translated: without a compiler for the chip the bytes stand here, and nothing but their sum counts. */
static uint32_t sum_of(const uint8_t *from, int bytes) {
    uint32_t sum = ~0u;
    for (int i = 0; i < 8 * bytes; i++) {
        uint32_t bit = (uint32_t)from[i / 8] >> (7 - i % 8) & 1;
        sum = sum << 1 ^ ((sum >> 31 ^ bit) ? 0x04c11db7u : 0);
    }
    return sum;
}

void rig_surrounds(uint8_t *flash) {
    for (int i = 0; i < 252; i++)
        flash[i] = (uint8_t)(i * 7);
    uint32_t sum = sum_of(flash, 252);
    memcpy(flash + 252, &sum, 4);
    static const int supplies[] = {PIN_IOVDD_1,  PIN_IOVDD_10, PIN_IOVDD_22, PIN_IOVDD_33, PIN_IOVDD_42,
                                   PIN_IOVDD_49, PIN_ADC_AVDD, PIN_VREG_VIN, PIN_USB_VDD};
    for (size_t i = 0; i < sizeof supplies / sizeof *supplies; i++) {
        bench_volts(b, supplies[i], 3.3);
        bench_wire(b, supplies[i], NH_HIGH);
    }
    static const int core_[] = {PIN_DVDD_23, PIN_DVDD_50, PIN_VREG_VOUT};
    for (size_t i = 0; i < sizeof core_ / sizeof *core_; i++)
        bench_volts(b, core_[i], 1.1);
    bench_pull_up(b, PIN_RUN); /* its resistor and that of the select line stand in the package */
    bench_pull_up(b, PIN_QSPI_SS);
    bench_stimulus(b, STIM_CLOCK_ERROR, 0);
    bench_stimulus(b, STIM_ROSC_ERROR, 0);
    bench_param(b, PARAM_CRYSTAL, 12e6);
}

void rig_boots(void) {
    CHECK(core()->cpu.x[14] == 0);
    set(0x18000008, 0);
    set(0x18000014, 2);
    set(0x18000010, 1);
    set(0x180000f0, 1);
    set(0x18000000, 0x3f0300);
    set(0x18000004, 0);
    set(0x180000f4, 0xbb002219);
    set(0x18000008, 1);
    set(0xe000ed08, RIG_FLASH + RIG_TABLE);
    core()->cpu.x[13] = RIG_STACK;
    core()->cpu.pc = RIG_START;
}

void on(uint32_t addr, uint32_t bits) {
    set(addr + 0x2000, bits);
}
void off(uint32_t addr, uint32_t bits) {
    set(addr + 0x3000, bits);
}
void unreset(uint32_t blocks) {
    off(RESETS_RESET, blocks);
    CHECK(wait_bits(RESETS_RESET_DONE, blocks, blocks, NH_US));
}

/* DS 2.18.2: VCO 1500 and 1200 MHz */
static void pll(uint32_t at, uint32_t feedback, uint32_t dividers) {
    set(at + 8, feedback);
    off(at + 4, BIT(0) | BIT(5));
    CHECK(wait_bits(at, BIT(31), BIT(31), NH_MS));
    set(at + 12, dividers);
    off(at + 4, BIT(3));
}

void rig_fast(void) {
    set(XOSC_CTRL, 0xfabaa0);
    CHECK(wait_bits(XOSC_STATUS, BIT(31), BIT(31), 10 * NH_MS));
    set(CLK_REF_CTRL, 2);
    CHECK(wait_bits(CLK_REF_SELECTED, 15, BIT(2), NH_US));
    set(CLK_SYS_CTRL, 0);
    unreset(BIT(12) | BIT(13));
    pll(PLL_SYS_, 125, 6 << 16 | 2 << 12);
    pll(PLL_USB_, 100, 5 << 16 | 5 << 12);
    set(CLK_SYS_CTRL, 1);
    CHECK(wait_bits(CLK_SYS_SELECTED, 3, BIT(1), NH_US));
    set(CLK_PERI_CTRL, BIT(11));
    set(CLK_ADC_CTRL, BIT(11));
    set(WATCHDOG_TICK, BIT(9) | 12);
    CHECK_NEAR(rig_hertz(), RIG_HERTZ, ROUNDED);
}
