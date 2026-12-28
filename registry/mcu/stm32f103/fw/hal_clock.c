/* hal_clock.c - the clocks of the STM32F103. RM is RM0008 Rev 9, DS the datasheet DS5319 Rev 20. */
#include "board.h"
#include <stm32.h>

#define PPRE1_2 (4u << 8)
#define ADCPRE_6 (2u << 14) /* 12 MHz of the 14 that the converters bear (DS table 47), 10.7 without a crystal */
#define PLLSRC BIT(16)
#define PLLXTPRE BIT(17)
#define SW_PLL 2u
#define SWS 0xcu

/* The PLL takes the crystal, or half of it, 2 to 16 times (RM figure 8); of the internal oscillator only half. */
#if BOARD_CHIP_HSE_HERTZ
#define HALF (HERTZ % BOARD_CHIP_HSE_HERTZ != 0)
#define TIMES (HERTZ * (1 + HALF) / BOARD_CHIP_HSE_HERTZ)
#define PLL (PLLSRC | (HALF ? PLLXTPRE : 0) | (TIMES - 2) << 18)
_Static_assert(
    HERTZ * (1 + HALF) % BOARD_CHIP_HSE_HERTZ == 0 && TIMES >= 2 && TIMES <= 16 && BOARD_CHIP_HSE_HERTZ >= 4000000 &&
        BOARD_CHIP_HSE_HERTZ <= 16000000,
    "72 MHz come from a crystal of 4.5, 4.8, 6, 7.2, 8, 9, 12, 14.4 or 16 MHz: `hse: 8MHz` is the usual one");
#else
#define PLL (14u << 18)
#endif

/* RM 2.3.3: two wait states above 48 MHz, and the buffer that reads ahead */
void start_clock(void) {
    /* The PLL runs already if the boot loader of the maker has started a program in the RAM, at 24 MHz (AN2606 table
     * 46), or if a program calls hal_init() once more. It takes other factors only while it is off, and until the core
     * has left it the buses need their dividers: so the switch goes first, and alone. */
    io_set(RCC_CR, BIT(0));
    if (!turns(RCC_CR, BIT(1), BIT(1), 1000))
        io_give_up();
    io_clear(RCC_CFGR, 3);
    if (!turns(RCC_CFGR, SWS, 0, 1000))
        io_give_up();
    io_clear(RCC_CR, BIT(24));
    if (!turns(RCC_CR, BIT(25), 0, 1000))
        io_give_up();
    io_put(FLASH_ACR, BIT(4) | 2);
    if (!turns(FLASH_ACR, 7, 2, 1000))
        io_give_up();
#if BOARD_CHIP_HSE_HERTZ
    io_set(RCC_CR, BIT(16)); /* a crystal takes some ms */
    if (!turns(RCC_CR, BIT(17), BIT(17), 100000))
        io_give_up(); /* the clock would be another one than what the program was built for */
    /* RM 6.2.7: if it stops, the core gets an NMI, for which startup.c starts the program anew. */
    io_set(RCC_CR, BIT(19));
#endif
    io_put(RCC_CFGR, PPRE1_2 | ADCPRE_6 | PLL);
    io_set(RCC_CR, BIT(24));
    if (!turns(RCC_CR, BIT(25), BIT(25), 10000))
        io_give_up();
    io_put(RCC_CFGR, PPRE1_2 | ADCPRE_6 | PLL | SW_PLL);
    if (!turns(RCC_CFGR, SWS, SW_PLL << 2, 1000))
        io_give_up();
}
