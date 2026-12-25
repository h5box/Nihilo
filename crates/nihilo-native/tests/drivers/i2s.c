/* Sound to two parts that answer, one for each channel. What they hear goes on whatever the program does. */
#include "hal_i2s.h"
#include "say.h"

enum { HERTZ = 16000, FRAMES = 600, PIECE = 64 };

static int32_t sample(uint32_t i) {
    return (int32_t)(i * 0x01234567u + 0x40000001u);
}

int main(void) {
    static int32_t some[2 * FRAMES], heard[2 * PIECE];
    for (uint32_t i = 0; i < 2 * FRAMES; i++) {
        some[i] = sample(i);
    }
    say_begin();
    say_within("none", hal_i2s_init(BOARD_SOUND, 0) == HAL_ERANGE, 1, 1);
    say_within("init", hal_i2s_init(BOARD_SOUND, HERTZ) == 0, 1, 1);
    uint32_t from = hal_micros(), count = 0;
    while (count < HERTZ / 10) {
        count += hal_i2s_record(BOARD_SOUND, heard, PIECE);
    }
    say_within("rate", hal_micros() - from, 100000 - 1000, 100000 + 1000 + HAL_I2S_LATE * 1000000 / HERTZ);

    say_within("played", hal_i2s_play(BOARD_SOUND, some, FRAMES), FRAMES, FRAMES);
    uint32_t right = 0, wrong = 0;
    for (count = 0; count < 4 * FRAMES;) {
        size_t n = hal_i2s_record(BOARD_SOUND, heard, PIECE);
        for (size_t i = 0; i < n; i++, count++) {
            bool next =
                right < FRAMES && ~heard[2 * i] == sample(2 * right) && ~heard[2 * i + 1] == sample(2 * right + 1);
            wrong += !next && right && right < FRAMES;
            right += next;
        }
    }
    say_within("both ways", right, FRAMES, FRAMES);
    say_within("gaps", wrong, 0, 0);

    /* Nobody asks for a tenth of a second. */
    say_within("in time", hal_i2s_lost(BOARD_SOUND), 0, 0);
    hal_sleep_ms(100);
    size_t n;
    for (count = 0; (n = hal_i2s_record(BOARD_SOUND, heard, PIECE)); count += n) {
    }
    say_within("waiting", count, HAL_I2S_WAIT, HERTZ / 10 - 1);
    say_within("lost", count + hal_i2s_lost(BOARD_SOUND), HERTZ / 10 - HAL_I2S_LATE, HERTZ / 10 + 2 * HAL_I2S_LATE);
    say("done\n");
    rest();
}
