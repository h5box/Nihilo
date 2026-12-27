/* hal_clock.c - the clocks of an AT32M41x. RM is the reference manual, V2.02, DS the datasheet, V2.03. */
#include "board.h"
#include <stm32.h>

#define HEXTEN BIT(16)
#define HEXTSTBL BIT(17)
#define CFDEN BIT(19)
#define PLLEN BIT(24)
#define PLLSTBL BIT(25)
#define APB1DIV_2 (4u << 10)
#define APB2DIV_2 (4u << 13)
#define SCLK_PLL 2u
#define SCLKSTS 0xcu
#define CFG_RESERVED BIT(30) /* RM 4.3.3 */
#define AUTO_STEP (3u << 4)
#define LDO_1V3 3u
#define VREXLPEN BIT(4)
#define DEEPSLEEP_DEBUG BIT(1)

/* The PLL makes 720 MHz, of which a quarter is SCLK. Behind PLL_MS its input has to have 2 to 16 MHz (RM 4.1.1): the
 * largest of these steps that goes into the crystal. HICK gives it 8 MHz (RM figure 4-1). */
#if BOARD_CHIP_HSE_HERTZ
#define PLL_SOURCE BIT(22)
#define PLL_IN BOARD_CHIP_HSE_HERTZ
#else
#define PLL_SOURCE 0
#define PLL_IN 8000000
#endif
#define DIVIDES(step) (PLL_IN % (step) == 0)
#define PLL_STEP                                                                                                       \
    (DIVIDES(8000000)   ? 8000000                                                                                      \
     : DIVIDES(5000000) ? 5000000                                                                                      \
     : DIVIDES(4000000) ? 4000000                                                                                      \
     : DIVIDES(3000000) ? 3000000                                                                                      \
                        : 2000000)
_Static_assert(DIVIDES(PLL_STEP) && PLL_IN >= 4000000 && PLL_IN <= 25000000,
               "the crystal has to be a multiple of 2, 3 or 5 MHz from 4 to 25 MHz");

/* SCLK is HICK with 8 MHz, after a reset and after Deepsleep. */
void start_clock(void) {
    /* Errata sheet 1.1.3: with a debugger that keeps the clock in Deepsleep, HEXT and PLL need three periods of LICK
     * after a wake-up, 120 us, before they can be switched on. */
    if (io_get(DEBUG_CTRL) & DEEPSLEEP_DEBUG)
        wait_cycles(io_get(DWT_CYCCNT), 8 * 120);
    clocks_on(RCC_APB1ENR, BIT(28)); /* PWC */
    /* 1.3 V for 180 MHz, chosen while the clock is slow (RM 3.7.4); in Deepsleep the lowest mode of the regulator */
    if ((io_get(PWC_LDOOV) & 3) != LDO_1V3) {
        io_put(PWC_LDOOV, 0x10 | VREXLPEN | LDO_1V3);
        wait_cycles(io_get(DWT_CYCCNT), 8 * 120);
    }
    /* A wait state for each 32 MHz, and both buffers that read ahead (RM 5.9.1) */
    io_put(FLASH_PSR, BIT(8) | BIT(6) | BIT(4) | (HERTZ - 1) / 32000000);
#if BOARD_CHIP_HSE_HERTZ
    io_set(RCC_CR, HEXTEN); /* a crystal takes some ms */
    if (!turns(RCC_CR, HEXTSTBL, HEXTSTBL, 100000))
        io_give_up(); /* CAN would not work, and nobody would know why */
    /* RM 4.1.4: if it stops, the core gets an NMI, for which startup.c starts the program anew: its pins let go of
     * a motor, whose timer and trip input would stand still else. */
    io_set(RCC_CR, CFDEN);
#endif
    /* PLL_FR: 2 divides by 4 */
    io_put(RCC_PLLCFGR, PLL_SOURCE | 2u << 16 | (4 * HERTZ / PLL_STEP) << 6 | PLL_IN / PLL_STEP);
    io_set(RCC_CR, PLLEN);
    if (!turns(RCC_CR, PLLSTBL, PLLSTBL, 10000))
        io_give_up();
    /* RM 4.1.3: above 108 MHz the clock gets faster in steps, and none is left out before the first instruction. */
    io_set(CRM_MISC2, AUTO_STEP);
    io_put(RCC_CFGR, CFG_RESERVED | APB1DIV_2 | APB2DIV_2);
    io_put(RCC_CFGR, CFG_RESERVED | APB1DIV_2 | APB2DIV_2 | SCLK_PLL);
    if (!turns(RCC_CFGR, SCLKSTS, SCLK_PLL << 2, 1000))
        io_give_up();
    io_clear(CRM_MISC2, AUTO_STEP);
}
