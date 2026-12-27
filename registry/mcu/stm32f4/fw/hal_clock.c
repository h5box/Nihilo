/* hal_clock.c - the clocks of the STM32F405. RM is RM0090 Rev 23. */
#include "board.h"
#include <stm32.h>

#define PPRE1_4 (5u << 10)
#define PPRE2_2 (4u << 13)
#define SW_PLL 2u
#define SWS 0xcu

/* The PLL makes 336 MHz, of which half is SYSCLK and a seventh the 48 MHz that USB needs. Its input behind
 * the divider is 2 MHz where that is possible, which RM 7.3.2 recommends, and 1 MHz otherwise. */
#if BOARD_CHIP_HSE_HERTZ
#define PLL_SOURCE BIT(22)
#define PLL_IN BOARD_CHIP_HSE_HERTZ
#else
#define PLL_SOURCE 0
#define PLL_IN 16000000
#endif
#define PLL_STEP (PLL_IN % 2000000 == 0 ? 2000000 : 1000000)
_Static_assert(PLL_IN % PLL_STEP == 0 && PLL_IN >= 4000000 && PLL_IN <= 26000000,
               "the crystal has to be a multiple of 1 MHz from 4 to 26 MHz");

/* The regulator starts in its scale 1, which 168 MHz need. The flash needs five wait states above
 * 150 MHz and 2.7 V (RM table 11). */
void start_clock(void) {
    io_put(FLASH_ACR, 0x700 | 5);
    if (!turns(FLASH_ACR, 7, 5, 1000))
        io_give_up();
#if BOARD_CHIP_HSE_HERTZ
    io_set(RCC_CR, BIT(16)); /* a crystal takes some ms */
    if (!turns(RCC_CR, BIT(17), BIT(17), 100000))
        io_give_up(); /* CAN and USB would not work, and nobody would know why */
    /* RM 7.2.7: if it stops, the core gets an NMI, for which startup.c starts the program anew: its pins let go of
     * a motor, whose timer and trip input would stand still else. With a trip input the timer has let go before. */
    io_set(RCC_CR, BIT(19));
#endif
    io_put(RCC_PLLCFGR, PLL_SOURCE | PLL_IN / PLL_STEP | (2 * HERTZ / PLL_STEP) << 6 | 7u << 24);
    io_set(RCC_CR, BIT(24));
    if (!turns(RCC_CR, BIT(25), BIT(25), 10000))
        io_give_up();
    /* The buses first, for they must never be too fast. */
    io_put(RCC_CFGR, PPRE1_4 | PPRE2_2);
    io_put(RCC_CFGR, PPRE1_4 | PPRE2_2 | SW_PLL);
    if (!turns(RCC_CFGR, SWS, SW_PLL << 2, 1000))
        io_give_up();
}
