/* How long the core waits for its program, and what becomes of a change of that by a program in flash. */
#include "board.h"
#include "esp32c3.h"
#include "hal.h"

static void say(const char *text) {
    hal_uart_puts(BOARD_SERIAL, text);
}

static uint32_t now(void) {
    uint32_t count;
    __asm__ volatile("csrr %0, 0x7e2" : "=r"(count));
    return count;
}

/* 64 lines of the cache that nobody has fetched before, and nearly nothing to do in each */
__attribute__((noinline, aligned(32))) static void lines(void) {
    __asm__ volatile(".option push\n .option norvc\n .rept 64\n j 1f\n .balign 32\n 1:\n .endr\n .option pop");
}

int main(void) {
    hal_uart_init(BOARD_SERIAL, 115200);
    say(hal_flash_is_fast() ? "fast\r\n" : "slow\r\n");
    lines();
    uint32_t from = now();
    lines();
    uint32_t there = now() - from;
    /* 32 KiB of others in between: none of the lines is left, nor the one to which they come back. */
    __asm__ volatile(".option push\n .option norvc\n .rept 1024\n j 1f\n .balign 32\n 1:\n .endr\n .option pop");
    from = now();
    lines();
    uint32_t each = (now() - from - there) / 65;
    char text[] = "0000 cycles\r\n";
    for (int i = 3; i >= 0; i--, each /= 10)
        text[i] = (char)('0' + each % 10);
    say(text);
#ifdef CARELESS
    SPI0_CLOCK = SPI0_CLOCK;
#endif
    for (;;)
        hal_idle();
}
