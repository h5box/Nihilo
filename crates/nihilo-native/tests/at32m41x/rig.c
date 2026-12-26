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
