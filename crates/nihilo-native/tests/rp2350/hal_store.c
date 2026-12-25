/* hal_store.c - settings that outlast the supply, also one that fails while they are written. */
#include "hal_store.h"
#include "program.h"

#include <string.h>

typedef struct settings {
    uint32_t n;
    uint8_t rest[40];
} settings;

static settings of(uint32_t n) {
    settings s = {.n = n};
    for (uint32_t i = 0; i < sizeof s.rest; i++)
        s.rest[i] = (uint8_t)(n * 31 + i * 7);
    return s;
}

/* The number of the block that is there; -1 for none, and a mixture ends the test. */
static int found(void) {
    settings s = {.n = 77777};
    int answer = hal_store_read(&s, sizeof s);
    if (answer) {
        CHECK(answer == HAL_EDATA && s.n == 77777);
        return -1;
    }
    settings right = of(s.n);
    CHECK(!memcmp(&s, &right, sizeof s));
    return (int)s.n;
}

static uint32_t next;
static int answer;
static void write_next(void) {
    settings s = of(next);
    answer = hal_store_write(&s, sizeof s);
}

static bool lose_supply(void) {
    bool ended = program_cut(write_next, 10 * NH_US);
    program_again();
    return ended;
}

TEST(there_and_back) {
    program_start();
    CHECK(found() == -1);
    for (next = 1; next < 6; next++) {
        write_next();
        CHECK(!answer && found() == (int)next);
    }
    CHECK(!lose_supply());
    CHECK(found() == 5);
}

TEST(all_lengths) {
    static uint8_t in[HAL_STORE_BYTES + 1], out[HAL_STORE_BYTES + 1];
    program_start();
    for (size_t i = 0; i < sizeof in; i++)
        in[i] = (uint8_t)(i * 13 + 1);
    static const size_t lengths[] = {1, 3, 4, 5, 8, 11, HAL_STORE_BYTES, 0};
    for (size_t k = 0; k < sizeof lengths / sizeof *lengths; k++) {
        size_t n = lengths[k];
        CHECK(!hal_store_write(in, n));
        memset(out, 0xaa, sizeof out);
        CHECK(hal_store_read(out, n + 1) == HAL_EDATA && out[0] == 0xaa);
        CHECK(!hal_store_read(out, n));
        CHECK(!memcmp(in, out, n) && out[n] == 0xaa);
    }
    CHECK(hal_store_write(in, HAL_STORE_BYTES + 1) == HAL_ERANGE);
    CHECK(!hal_store_read(out, 0)); /* the last block is still there */
}

/* hal_store.h: the next read finds the old block or the new one. */
TEST(the_supply_fails) {
    program_start();
    next = 1;
    write_next();
    nh_time begun = bench_now(b);
    next = 2;
    write_next();
    nh_time lasts = bench_now(b) - begun;
    int old = 2, both[2] = {0, 0};
    uint32_t seed = 1;
    for (next = 3; next < 200; next++) {
        /* Half of the times near the end, where it is decided */
        uint32_t span = (uint32_t)(lasts / NH_NS), from = next % 2 ? 0 : span - 300000;
        nh_time after = (from + random_below(&seed, span + 300000 - from)) * NH_NS;
        bool ended = program_cut(write_next, after);
        program_again();
        int is = found();
        CHECK(is == (int)next || (is == old && !ended));
        both[is == old]++;
        old = is;
    }
    CHECK(both[0] > 20 && both[1] > 20);
}

/* The core stands still for 45 ms while a sector is erased; the clock of the program knows. */
TEST(clock_goes_on) {
    program_start();
    static uint8_t block[HAL_STORE_BYTES];
    for (uint32_t i = 0; i < 20; i++) {
        program_runs(37 * NH_US * i);
        nh_time from = bench_now(b);
        uint32_t before = hal_micros();
        CHECK(!hal_store_write(block, sizeof block));
        uint32_t passed = hal_micros() - before;
        nh_time took = bench_now(b) - from;
        CHECK_NEAR(passed, (double)took / NH_S * 1e6, 3);
        CHECK(took < HAL_STORE_MS * NH_MS);
    }
}

int main(void) {
    RUN(there_and_back);
    RUN(all_lengths);
    RUN(the_supply_fails);
    RUN(clock_goes_on);
    return verdict();
}
