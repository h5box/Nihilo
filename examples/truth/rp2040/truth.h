/* truth.h - what the parts of this program share. DS is the datasheet of the RP2040. */
#ifndef TRUTH_H
#define TRUTH_H

#include <stdbool.h>
#include <stdint.h>

#include "board.h"
#include "rp2040.h"

#define COUNT(a) (sizeof(a) / sizeof *(a))
#define REG(address) (*(volatile uint32_t *)(address))
#define SET(address) REG((address) + 0x2000)
#define CLEAR(address) REG((address) + 0x3000)

/* SysTick counts the cycles of the core downwards, 24 bits of them. */
__attribute__((always_inline)) static inline uint32_t now(void) {
    return REG(SYST_CVR);
}
__attribute__((always_inline)) static inline uint32_t between(uint32_t first, uint32_t second) {
    return (first - second) & 0xffffff;
}

/* main.c: a line of the result. */
void say(const char *name, uint32_t value);
void say2(const char *group, const char *name, uint32_t value);
/* The least and the most of some values */
void say_range(const char *name, const uint32_t *values, uint32_t n);
/* Something never came that has to come: it is noted, and the light will say so. */
void stuck(const char *what);

/* Waits for 100 ms at the most. */
#define UNTIL(what, condition)                                                                                         \
    for (uint32_t began_ = now(); !(condition);)                                                                       \
        if (between(began_, now()) > 12500000) {                                                                       \
            stuck(what);                                                                                               \
            break;                                                                                                     \
        }

void ask_core(void);   /* core.c: instructions, interrupts, SysTick and TIMER */
void ask_clocks(void); /* blocks.c */
void ask_converter(void);
void ask_uart(void);
void ask_spi(void);
void ask_i2c(void);
void ask_pwm(void);
void ask_pio(void);
void ask_dma(void);
void ask_watchdog(void);
void ask_flash(void);
void ask_exactly(void); /* exact.c */

#endif
