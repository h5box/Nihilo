/* hal_watchdog.c - the independent watchdog of hal.h (RM chapter 35, RM0444 chapter 28). */
#include "stm32.h"

#define IWDG_KR 0x40003000u
#define IWDG_PR 0x40003004u
#define IWDG_RLR 0x40003008u
#define IWDG_SR 0x4000300cu

#define LONGEST_MS 30000

void hal_watchdog_start(uint32_t ms) {
    uint32_t periods =
        (ms < LONGEST_MS ? ms : LONGEST_MS) * 34; /* kHz: LSI at its fastest, DS12589 table 44, DS12992 */
    uint32_t divider = 0;
    while (periods >> (divider + 2) > 4095)
        divider++;
    io_put(IWDG_KR, 0xcccc); /* on, and with it the oscillator that the next steps need */
    turns(IWDG_SR, 7, 0, 1000);
    io_put(IWDG_KR, 0x5555);
    io_put(IWDG_PR, divider);
    io_put(IWDG_RLR, periods >> (divider + 2));
    turns(IWDG_SR, 7, 0, 1000); /* 130 us until LSI is there and five of its periods, RM 35.4.4 */
    hal_watchdog_feed();
}

void hal_watchdog_feed(void) {
    io_put(IWDG_KR, 0xaaaa);
}
