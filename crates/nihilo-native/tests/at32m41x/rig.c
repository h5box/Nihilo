#include "rig.h"

#include "../bench/cortex_rig.c"

void rig_surrounds(uint8_t *flash) {
    (void)flash;
    bench_volts(b, PIN_VDD, 3.3);
    bench_wire(b, PIN_VDD, NH_HIGH);
    bench_stimulus(b, STIM_CLOCK_ERROR, 0);
    bench_stimulus(b, STIM_SLOW_CLOCK, 35e3);
    bench_stimulus(b, STIM_REFERENCE, 1.2);
}

void rig_start_with(double crystal) {
    rig_new();
    bench_param(b, PARAM_HSE, crystal);
    rig_on();
}

void rig_start_low(double crystal) {
    rig_new();
    bench_param(b, PARAM_LSE, crystal);
    rig_on();
}

void rig_fast(void) {
    enum { PLL = 2 };
    set_bits(CRM_APB1EN, BIT(28));
    set(PWC_LDOOV, 0x13);
    run_for(100 * NH_US);
    set(FLASH_PSR, 0x150 | 5);
    set(CRM_PLLCFG, 1 | 90 << 6 | 2 << 16); /* 8 MHz * 90 / 4 */
    set_bits(CRM_CTRL, BIT(24));
    CHECK(wait_bits(CRM_CTRL, BIT(25), BIT(25), NH_MS));
    set(CRM_CFG, 0x40000000 | PLL);
    CHECK(wait_bits(CRM_CFG, 12, PLL << 2, NH_MS));
    set_bits(CRM_AHBEN1, 0x27);
    set_bits(CRM_APB2EN, BIT(14));
    CHECK_NEAR(rig_hertz(), 180e6, 500);
}

void pin_mode(int port, int bit, uint32_t mode) {
    set(CFGR(port), (get(CFGR(port)) & ~(3u << 2 * bit)) | mode << 2 * bit);
}

void pin_function(int port, int bit, uint32_t iomux) {
    uint32_t reg = MUX(port, bit), shift = 4 * ((uint32_t)bit & 7);
    set(reg, (get(reg) & ~(15u << shift)) | iomux << shift);
    pin_mode(port, bit, 2);
}

void channel(int ch, uint32_t request, uint32_t reg, uint32_t memory, uint32_t count, uint32_t ctrl) {
    set_bits(CRM_AHBEN1, BIT(22));
    set(DMA_MUXSEL, 1);
    set(DMA_CTRL(ch), 0);
    set(DMA_MUXCTRL(ch), request);
    set(DMA_PADDR(ch), reg);
    set(DMA_MADDR(ch), memory);
    set(DMA_DTCNT(ch), count);
    set(DMA_CTRL(ch), ctrl | 1);
}
