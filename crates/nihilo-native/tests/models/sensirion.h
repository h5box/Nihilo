/* sensirion.h - what the tests of Sensirion's sensors share. */
#include "bench.h"

#include <string.h>

/* The checksum as a division of polynomials, not as the models and drivers do it. */
static inline uint8_t crc_of(unsigned word) {
    unsigned long message = (unsigned long)(word ^ 0xff00) << 8;
    for (int bit = 23; bit >= 8; bit--)
        if (message >> bit & 1)
            message ^= 0x131ul << (bit - 8);
    return (uint8_t)message;
}
static inline void compose(uint8_t *to, const unsigned *word, int words) {
    for (int i = 0; i < words; i++) {
        to[3 * i] = (uint8_t)(word[i] >> 8);
        to[3 * i + 1] = (uint8_t)word[i];
        to[3 * i + 2] = crc_of(word[i]);
    }
}
static inline void wait_ms(bench *b, double ms) {
    bench_run(b, bench_now(b) + (nh_time)(ms * NH_MS));
}

/* A command, whether it was acknowledged as a whole. */
static inline bool tell(bench *b, unsigned command) {
    uint8_t v[] = {(uint8_t)(command >> 8), (uint8_t)command};
    return bench_i2c_write(b, PORT_I2C, v, 2, true) == 2;
}
static inline bool tell_words(bench *b, unsigned command, const unsigned *word, int words) {
    uint8_t v[8] = {(uint8_t)(command >> 8), (uint8_t)command};
    compose(v + 2, word, words);
    return bench_i2c_write(b, PORT_I2C, v, 2 + 3 * words, true) == 2 + 3 * words;
}
/* Words with right checksums; false if the sensor does not acknowledge to be read. */
static inline bool hear(bench *b, unsigned *word, int words) {
    uint8_t v[9];
    if (bench_i2c_read(b, PORT_I2C, v, 3 * words) != 3 * words)
        return false;
    bench_i2c_write(b, PORT_I2C, v, 0, true); /* the stop condition */
    for (int i = 0; i < words; i++) {
        word[i] = (unsigned)v[3 * i] << 8 | v[3 * i + 1];
        CHECK(v[3 * i + 2] == crc_of(word[i]));
    }
    return true;
}
/* Milliseconds until an answer comes, asking again and again. */
static inline double answers_after(bench *b, unsigned *word, int words, double at_most) {
    double start = (double)bench_now(b);
    while (!hear(b, word, words)) {
        wait_ms(b, 0.02);
        CHECK(((double)bench_now(b) - start) / NH_MS < at_most);
    }
    return ((double)bench_now(b) - start) / NH_MS;
}
