#include "ads1115_drv.h"

enum { CONVERSION, CONFIG };
/* Start, or idle when read; one conversion only; comparator off. */
enum { IDLE = 0x80, SINGLE = 0x01, NO_COMPARATOR = 0x03 };

/* The time of a conversion and a tenth, for its oscillator is not better, in ms, rounded up. */
static const uint8_t TIMES[8] = {138, 69, 35, 18, 9, 5, 3, 2};

static int read_word(hal_i2c bus, uint8_t address, uint8_t what, uint8_t *word) {
    return hal_i2c_write_read(bus, address, &what, 1, word, 2);
}

/* A step is 187.5 uV, 125 uV, 62.5 uV, 31.25 uV, 15.625 uV, 7.8125 uV: 24000, 16000 .. 1000 parts
 * of 128. */
static int32_t in_microvolts(int16_t steps, ads1115_range range) {
    int32_t part = range == ADS1115_6V144 ? 24000 : 16000 >> (range - 1);
    int32_t v = steps * part; /* 128ths of a microvolt; at most 786 million */
    return (v + (v < 0 ? -64 : 64)) / 128;
}

int ads1115_read(hal_i2c bus, uint8_t address, ads1115_input input, ads1115_range range, ads1115_rate rate,
                 int32_t *microvolts) {
    uint8_t word[2],
        out[3] = {CONFIG, (uint8_t)(IDLE | input << 4 | range << 1 | SINGLE), (uint8_t)(rate << 5 | NO_COMPARATOR)};
    int e = hal_i2c_write(bus, address, out, sizeof out);
    if (e)
        return e;
    hal_sleep_ms(TIMES[rate]);
    for (int i = 0;; i++) {
        e = read_word(bus, address, CONFIG, word);
        if (e)
            return e;
        if (word[0] & IDLE)
            break;
        if (i == 5)
            return HAL_ETIMEOUT;
        hal_sleep_ms(1);
    }
    e = read_word(bus, address, CONVERSION, word);
    if (!e)
        *microvolts = in_microvolts((int16_t)(word[0] << 8 | word[1]), range);
    return e;
}
