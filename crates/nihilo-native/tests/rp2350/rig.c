#include "rig.h"

#include "../bench/cortex_rig.c"

void rig_surrounds(uint8_t *flash) {
    /* DS 5.9.5.1: the shortest block with which the ROM starts what stands at the beginning of the flash */
    static const uint32_t block[] = {0xffffded3, 0x10210142, 0x000001ff, 0, 0xab123579};
    memcpy(flash + 4 * RIG_VECTORS, block, sizeof block);
    static const int supplies[] = {PIN_IOVDD_1,  PIN_IOVDD_11,   PIN_IOVDD_20,   PIN_IOVDD_30,
                                   PIN_IOVDD_38, PIN_IOVDD_45,   PIN_ADC_AVDD,   PIN_VREG_AVDD,
                                   PIN_VREG_VIN, PIN_QSPI_IOVDD, PIN_USB_OTP_VDD};
    for (size_t i = 0; i < sizeof supplies / sizeof *supplies; i++) {
        bench_volts(b, supplies[i], 3.3);
        bench_wire(b, supplies[i], NH_HIGH);
    }
    static const int core_[] = {PIN_DVDD_6, PIN_DVDD_23, PIN_DVDD_39, PIN_VREG_FB, PIN_VREG_LX};
    for (size_t i = 0; i < sizeof core_ / sizeof *core_; i++)
        bench_volts(b, core_[i], 1.1);
    bench_pull_up(b, PIN_RUN); /* its resistor stands in the package */
    bench_stimulus(b, STIM_CLOCK_ERROR, 0);
    bench_stimulus(b, STIM_ROSC_ERROR, 0);
    bench_param(b, PARAM_CRYSTAL, 12e6);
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

/* DS 8.6.3 and 8.6.4: VCO 1500 and 1200 MHz */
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
    set(CLK_REF_DIV, BIT(16));
    set(CLK_SYS_CTRL, 0);
    unreset(BIT(14) | BIT(15));
    pll(PLL_SYS_, 125, 5 << 16 | 2 << 12);
    pll(PLL_USB_, 100, 5 << 16 | 5 << 12);
    set(CLK_SYS_DIV, BIT(16));
    set(CLK_SYS_CTRL, 1);
    CHECK(wait_bits(CLK_SYS_SELECTED, 3, BIT(1), NH_US));
    set(CLK_PERI_CTRL, BIT(11));
    set(CLK_ADC_CTRL, BIT(11));
    for (uint32_t n = 0; n < 6; n++) {
        set(TICKS_CYCLES(n), 12);
        set(TICKS_CTRL(n), 1);
    }
    CHECK_NEAR(rig_hertz(), 150e6, ROUNDED);
}
