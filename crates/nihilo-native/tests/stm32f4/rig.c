#include "rig.h"

#include "../bench/cortex_rig.c"

void rig_surrounds(uint8_t *flash) {
    (void)flash;
    static const int supplies[] = {PIN_VDD, PIN_VDDA, PIN_VBAT};
    for (int i = 0; i < 3; i++) {
        bench_volts(b, supplies[i], 3.3);
        bench_wire(b, supplies[i], NH_HIGH);
    }
    bench_stimulus(b, STIM_CLOCK_ERROR, 0);
    bench_stimulus(b, STIM_SLOW_CLOCK, 32e3);
    bench_stimulus(b, STIM_REFERENCE, 1.21);
}

void rig_start_with(double crystal) {
    rig_new();
    bench_param(b, PARAM_HSE, crystal);
    rig_on();
}

void rig_fast(void) {
    rig_fast_off(0);
}
void rig_fast_off(double error) {
    enum { DIVIDED = 5 << 10 | 4 << 13, PLL = 2 };
    set(FLASH_ACR, 0x700 | 5);
    set(RCC_PLLCFGR, 8 | 168 << 6 | 7 << 24); /* 16 MHz / 8 * 168 / 2 */
    set_bits(RCC_CR, BIT(24));
    CHECK(wait_bits(RCC_CR, BIT(25), BIT(25), NH_MS));
    set(RCC_CFGR, DIVIDED);
    set(RCC_CFGR, DIVIDED | PLL);
    CHECK(wait_bits(RCC_CFGR, 12, PLL << 2, NH_MS));
    set_bits(RCC_AHB1ENR, 0x1ff);
    set_bits(RCC_APB2ENR, BIT(14));
    CHECK_NEAR(rig_hertz(), 168e6 * (1 + error), 500);
}
