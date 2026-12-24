/* Runs alike on Espressif's emulator and on the model: clocks, time, interrupts, a
 * reset. Whatever depends on the speed of the core is judged here, so the output is the same. */
#include "board.h"
#include "hal.h"

#define STORE (*(volatile uint32_t *)0x60008050) /* RTC_CNTL_STORE0_REG, which outlives a reset */
#define OPTIONS0 (*(volatile uint32_t *)0x60008000)

static void say(const char *text) {
    hal_uart_puts(BOARD_SERIAL, text);
}

static void number(uint32_t value) {
    char text[11];
    int at = sizeof text - 1;
    text[at] = 0;
    do {
        text[--at] = (char)('0' + value % 10);
        value /= 10;
    } while (value);
    say(text + at);
}

static void judge(const char *what, uint32_t value, uint32_t low, uint32_t high) {
    say(what);
    if (value >= low && value <= high) {
        say(" right\r\n");
        return;
    }
    say(" is ");
    number(value);
    say("\r\n");
}

static const uint8_t table[] = {3, 1, 4, 1, 5, 9, 2, 6};
static uint32_t copied[] = {2, 7, 1, 8};
static uint8_t cleared[300];

/* Constants, initialized and cleared data are where the program expects them. */
static void memory(void) {
    uint32_t sum = 0;
    for (size_t i = 0; i < sizeof table; i++)
        sum = sum * 10 + table[i];
    for (int i = 0; i < 4; i++)
        sum += copied[i]++;
    for (size_t i = 0; i < sizeof cleared; i++)
        sum += cleared[i];
    judge("memory", sum, 31415926 + 18, 31415926 + 18);
}

HAL_IN_RAM static void time(void) { /* the time of the drivers, not of the flash */
    uint32_t from = hal_micros();
    hal_delay_us(1000);
    judge("delay", hal_micros() - from, 1000, 1010);
    from = hal_micros();
    hal_sleep_ms(20);
    /* The emulator goes to sleep once more, for a millisecond, whenever it lets time leap. */
    judge("sleep", hal_micros() - from, 20000, 21010);
    from = hal_micros();
    for (int i = 0; i < 10; i++)
        hal_idle();
    judge("idle", hal_micros() - from, 9000, 11000);
    uint32_t ms = hal_millis(), us = hal_micros();
    judge("clocks", us / 1000 - ms, 0, 1);
}

/* What the terminal types comes back, whatever its case. */
static void echo(void) {
    say("type\r\n");
    for (int c = 0; c != '\n';) {
        c = hal_uart_get(BOARD_SERIAL);
        if (c < 0) {
            hal_idle();
            continue;
        }
        uint8_t byte = (uint8_t)(c >= 'a' && c <= 'z' ? c - 32 : c);
        hal_uart_write(BOARD_SERIAL, &byte, 1);
    }
}

int main(void) {
    hal_uart_init(BOARD_SERIAL, 115200);
    say("reset ");
    number(hal_reset_reason());
    say("\r\n");
    uint32_t round = hal_reset_reason() == HAL_RESET_POWER ? 0 : STORE;
    STORE = round + 1;
    if (round == 0) {
        memory();
        time();
        echo();
        hal_sleep_ms(20); /* the last bytes have to be out */
        OPTIONS0 |= 1u << 31;
    }
    if (round == 1)
        say("done\r\n");
    for (;;)
        hal_idle();
}
