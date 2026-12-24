/* The block of settings: what the calls promise, a reset, and a supply that fails at any moment. Whoever
 * runs this switches it off and on again after "w" lines; the "f" lines say what was there then. */
#include "board.h"
#include "hal.h"
#include "hal_store.h"
#include "hal_timer.h"

#define OPTIONS0 (*(volatile uint32_t *)0x60008000) /* RTC_CNTL_OPTIONS0_REG */

static void say(const char *text) {
    hal_uart_puts(BOARD_SERIAL, text);
}

static void judge(const char *what, bool right) {
    say(what);
    say(right ? " right\r\n" : " wrong\r\n");
}

static void number(char letter, uint32_t value) {
    char text[] = {
        letter, (char)('0' + value / 100 % 10), (char)('0' + value / 10 % 10), (char)('0' + value % 10), '\r', '\n', 0};
    say(text);
}

static uint8_t block[HAL_STORE_BYTES + 1], back[HAL_STORE_BYTES];
static uint32_t ticks;

static void fill(uint32_t seed, size_t n) {
    for (size_t i = 0; i < n; i++)
        block[i] = (uint8_t)(seed + i * 7 + i / 256);
}

static bool same(size_t n) {
    for (size_t i = 0; i < n; i++)
        if (block[i] != back[i])
            return false;
    return true;
}

static void calls(void) {
    judge("empty", hal_store_read(back, 4) == HAL_EDATA);
    judge("too long", hal_store_write(block, sizeof block) == HAL_ERANGE);
    fill(3, 5);
    judge("five", hal_store_write(block, 5) == 0 && hal_store_read(back, 5) == 0 && same(5));
    back[0] = 99;
    judge("other length", hal_store_read(back, 4) == HAL_EDATA && back[0] == 99);
    judge("nothing", hal_store_write(block, 0) == 0 && hal_store_read(back, 0) == 0);
    /* Lengths round the end of a buffer of the controller, and the longest */
    static const uint16_t lengths[] = {55, 56, 57, 64, HAL_STORE_BYTES};
    bool all = true;
    for (uint32_t i = 0; i < 5; i++) {
        fill(i, lengths[i]);
        all &= hal_store_write(block, lengths[i]) == 0 && hal_store_read(back, lengths[i]) == 0 && same(lengths[i]);
    }
    judge("lengths", all);
}

/* A block of one value: a mixture of two would show. */
#define BLOCK 300u

/* In flash, as it does not say HAL_IN_RAM: must not come while that is busy. */
static volatile uint32_t beats;
static void beat(void *context) {
    (void)context;
    beats++;
}

int main(void) {
    hal_uart_init(BOARD_SERIAL, 115200);
    hal_every(1000, beat, 0);
    if (hal_reset_reason() == HAL_RESET_SOFTWARE) {
        judge("after a reset", hal_store_read(back, HAL_STORE_BYTES) == 0 && back[9] == (uint8_t)(4 + 9 * 7));
        ticks = hal_millis();
        for (uint32_t i = 0; i < BLOCK; i++)
            block[i] = 0;
        judge("first", hal_store_write(block, BLOCK) == 0);
        judge("time", hal_millis() - ticks < HAL_STORE_MS);
    } else if (hal_store_read(block, BLOCK) != 0) {
        calls();
        hal_delay_us(2000);   /* until the line is sent */
        OPTIONS0 |= 1u << 31; /* SW_SYS_RST */
        for (;;) {
        }
    }
    uint32_t found = block[0];
    for (uint32_t i = 0; i < BLOCK; i++)
        if (block[i] != found)
            say("mixture\r\n");
    number('f', found);
    for (;;) {
        found = (found + 1) % 256;
        number('w', found);
        hal_delay_us(1000); /* until the line is sent */
        for (uint32_t i = 0; i < BLOCK; i++)
            block[i] = (uint8_t)found;
        if (hal_store_write(block, BLOCK) != 0)
            say("not taken\r\n");
        hal_delay_us(5000); /* a time in which the new block has to be found */
    }
}
