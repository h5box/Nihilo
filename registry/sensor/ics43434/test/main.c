/* Every 200 ms: how high and how strong what each microphone hears is, in thousandths of full scale. */
#include "board.h"
#include "hal.h"
#include "hal_i2s.h"

enum { RATE = 48000, FRAMES = 9600, SILENCE = 2000 /* of 2^23 */ };

static void number(uint32_t n) {
    char text[11];
    int at = 10;
    text[at] = 0;
    do {
        text[--at] = (char)('0' + n % 10);
        n /= 10;
    } while (n);
    hal_uart_puts(BOARD_SERIAL, text + at);
}

typedef struct {
    int32_t most;
    uint32_t rises;
    bool high;
} ear;

static void hear(ear *e, int32_t sample) {
    sample >>= 8;
    e->most = sample > e->most ? sample : e->most;
    if (e->high ? sample < -SILENCE : sample > SILENCE) {
        e->high = !e->high;
        e->rises += e->high;
    }
}

static void tell(const char *who, ear *e) {
    hal_uart_puts(BOARD_SERIAL, who);
    if (e->rises) {
        number(((e->rises * 5 + 9) / 20) * 20); /* one rise more or less is 5 Hz */
        hal_uart_puts(BOARD_SERIAL, " Hz ");
        number((uint32_t)(((int64_t)e->most * 1000 + (1 << 22)) >> 23));
        hal_uart_puts(BOARD_SERIAL, "\r\n");
    } else {
        hal_uart_puts(BOARD_SERIAL, "silence\r\n");
    }
}

int main(void) {
    static int32_t frames[2 * 128];
    hal_uart_init(BOARD_SERIAL, 115200);
    hal_i2s_init(BOARD_SOUND, RATE);
    for (;;) {
        ear left = {0}, right = {0};
        for (size_t n = 0, got; n < FRAMES; n += got) {
            got = hal_i2s_record(BOARD_SOUND, frames, 128);
            for (size_t i = 0; i < got; i++) {
                hear(&left, frames[2 * i]);
                hear(&right, frames[2 * i + 1]);
            }
            if (!got)
                hal_idle();
        }
        tell("left ", &left);
        tell("right ", &right);
    }
}
