/* Sets the operational amplifiers of an STM32G4 up with their outputs at pins. RM0440 25.5.1, tables 186 and 204. */
#include "board.h"
#include "hal.h"

#define REG(at) (*(volatile uint32_t *)(at))
#define RCC_AHB2ENR REG(0x4002104cu)
#define RCC_APB2ENR REG(0x40021060u)
#define OPAMP_CSR(n) REG(0x40010300u + 4 * ((n) - 1))
#define DAC3 0x50001000u

enum { OPAEN = 1, OWN_GAIN = 2 << 5, FOLLOWS = 3 << 5, BIASED = 8 << 14, FILTERED = 16 << 14 };
#define VP(n) ((uint32_t)(n) << 2)
#define GAIN(code) ((uint32_t)(code) << 14) /* 2 << code */

static void on(int n, uint32_t set) {
    OPAMP_CSR(n) = set;
    OPAMP_CSR(n) = set | OPAEN;
}

int main(void) {
    RCC_APB2ENR |= 1; /* SYSCFG, whose clock they have. The pins are analog after a reset. */
    RCC_AHB2ENR |= 3; /* and GPIOA and GPIOB */
#ifndef IS_BIG
    on(1, OWN_GAIN | BIASED | GAIN(3));
    on(2, 0);
    on(3, OWN_GAIN | FILTERED | GAIN(2));
#else
    RCC_AHB2ENR |= 1u << 18;
    REG(DAC3 + 0x3c) = 2u << 14 | 3; /* DAC_MCR: channel 1 goes to the units inside */
    REG(DAC3) = 1;
    hal_delay_us(5);
    REG(DAC3 + 0x08) = 1024;
    on(1, FOLLOWS | VP(3));
    for (int n = 2; n <= 5; n++)
        on(n, OWN_GAIN | GAIN(0));
    on(6, OWN_GAIN | VP(2) | GAIN(1));
    while (hal_millis() < 10)
        ;
    REG(DAC3 + 0x08) = 2048;
#endif
    for (;;)
        hal_sleep_ms(100);
}
