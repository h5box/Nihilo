/* hal_i2s.h against two parts that answer each frame with its complement, one frame later. */
#include "board.h"
#include "hal.h"
#include "hal_i2s.h"
#include "hal_timer.h"

enum { FRAMES = 3000 };

static void tell(const char *what, bool right) {
    hal_uart_puts(BOARD_SERIAL, what);
    hal_uart_puts(BOARD_SERIAL, right ? " right\r\n" : " wrong\r\n");
}

static int32_t sample(uint32_t i) {
    return (int32_t)(i * 0x01234567u + 0x40000001u);
}

int main(void) {
    static int32_t some[2 * 256], heard[2 * 8192];
    hal_uart_init(BOARD_SERIAL, 115200);
    tell("range", hal_i2s_init(BOARD_SOUND, 0) == HAL_ERANGE && hal_i2s_init(BOARD_SOUND, 2451) == HAL_ERANGE &&
                      hal_i2s_init(BOARD_SOUND, 12347) == HAL_ERANGE &&
                      hal_i2s_init(BOARD_SOUND, 192000) == HAL_ERANGE);
#ifdef CARELESS
    hal_i2s_init(BOARD_SOUND, 44100);
    *(volatile uint32_t *)0x6002d02c ^= 1u << 9; /* the sender's settings, without the word that they are to be used */
    *(volatile uint32_t *)0x6002d024 &= ~4u;
    hal_sleep_ms(1);
    *(volatile uint32_t *)0x6002d024 |= 4u;
    hal_sleep_ms(1);
#else
    /* A second of it, with what waits */
    bool good = !hal_i2s_init(BOARD_SOUND, 48000);
    uint32_t from = hal_cycles(), count = 0;
    while (count < 4800)
        count += hal_i2s_record(BOARD_SOUND, some, 256);
    uint32_t took = hal_cycles() - from;
    tell("rate", good && took >= 8000000 && took < 8000000 + 128 * 1667 + 5000);
    tell("silence", some[0] == -1 && some[1] == -1 && !hal_i2s_lost(BOARD_SOUND));

    /* It takes what waits at least, and no more than its buffer. */
    good = !hal_i2s_init(BOARD_SOUND, 44100);
    size_t sent = 0, got = 0, first = 0;
    while (got < sizeof heard / 8) {
        for (size_t i = 0; i < 256; i++) {
            some[2 * i] = sample(2 * (sent + i));
            some[2 * i + 1] = sample(2 * (sent + i) + 1);
        }
        size_t left = FRAMES - sent, took = hal_i2s_play(BOARD_SOUND, some, left < 256 ? left : 256);
        first += !got ? took : 0;
        sent += took;
        got += hal_i2s_record(BOARD_SOUND, heard + 2 * got, sizeof heard / 8 - got);
    }
    tell("room", good && first >= HAL_I2S_WAIT && first < HAL_I2S_WAIT + 2 * HAL_I2S_LATE && sent == FRAMES);
    size_t start = 0, end = 0;
    while (start < got && ~heard[2 * start] != sample(0))
        start++;
    while (end < FRAMES && start + end < got && ~heard[2 * (start + end)] == sample(2 * end) &&
           ~heard[2 * (start + end) + 1] == sample(2 * end + 1))
        end++;
    tell("both ways", end == FRAMES);
    tell("late", start >= 1 && start <= HAL_I2S_LATE + 1);
    bool still = true;
    for (size_t i = start + end; i < got; i++)
        still = still && heard[2 * i] == -1 && heard[2 * i + 1] == -1;
    tell("quiet again", start + end < got && still);

    /* Nobody asks for 100 ms, which are 4410 frames. */
    hal_sleep_ms(100);
    count = (uint32_t)hal_i2s_record(BOARD_SOUND, heard, sizeof heard / 8);
    uint32_t lost = hal_i2s_lost(BOARD_SOUND);
    tell("lost", count >= HAL_I2S_WAIT && count + lost > 4410 - 256 && count + lost < 4410 + 512);
#endif
    hal_uart_puts(BOARD_SERIAL, "done\r\n");
    for (;;)
        hal_idle();
}
