/* The table of registers by itself, in three of its shapes: words behind a pointer, most
 * significant byte first, as in a power monitor of TI; bytes one after another that go
 * round, as in a clock; and pairs of address and byte, as in a pressure sensor of Bosch. */
#include "bench.h"

#include <string.h>

#ifdef REGMAP_BYTES
#define REGMAP_NEXT 1
#define REGMAP_LITTLE 1
#define REGMAP_LAST 0x0b
#endif
#ifdef REGMAP_PAIRED
#define REGMAP_NEXT 1
#define REGMAP_PAIRS 1
#endif
#include "model/regmap/regmap.h"

typedef struct chip {
    regmap map;
    int readings, reads, writes;
    unsigned address;
    uint64_t value;
} chip;

static void regmap_reading(nh_part *p, void *state, unsigned address) {
    chip *c = state;
    c->readings++;
    if (address == 0 && REGMAP[1].bytes == 3)
        regmap_set(p, &c->map, 0, regmap_get(p, &c->map, 0) + 1);
}
static void regmap_read(nh_part *p, void *state, unsigned address, uint64_t value) {
    chip *c = state;
    (void)p;
    c->reads++, c->address = address, c->value = value;
}
static void regmap_written(nh_part *p, void *state, unsigned address, uint64_t value) {
    chip *c = state;
    (void)p;
    c->writes++, c->address = address, c->value = value;
}
static void power(nh_part *p, void *state, bool on) {
    if (on)
        regmap_reset(p, &((chip *)state)->map, 0);
}
static bool start(nh_part *p, void *state, int port, bool read) {
    (void)port;
    return regmap_start(p, state, state, read);
}
static bool write(nh_part *p, void *state, int port, uint8_t byte) {
    (void)port;
    return regmap_write(p, state, state, byte);
}
static uint8_t next(nh_part *p, void *state, int port) {
    (void)port;
    return regmap_next(p, state, state);
}
static void stop(nh_part *p, void *state, int port) {
    (void)port;
    regmap_stop(p, state, state);
}
static const nh_model MODEL = {
    .name = "regmap",
    .state_size = sizeof(chip),
    .power = power,
    .i2c_start = start,
    .i2c_write = write,
    .i2c_read = next,
    .i2c_stop = stop,
};

static bench *B;
static chip *state(void) {
    return bench_state(B);
}
static void send(int n, const uint8_t *bytes) {
    CHECK(bench_i2c_write(B, 0, bytes, n, true) == n);
}
#define SEND(...) send(sizeof((uint8_t[]){__VA_ARGS__}), (uint8_t[]){__VA_ARGS__})
static void read_from(int address, int n, uint8_t *bytes) {
    uint8_t a = (uint8_t)address;
    CHECK(bench_i2c_write(B, 0, &a, 1, false) == 1 && bench_i2c_read(B, 0, bytes, n) == n);
}
#define EXPECT(address, ...)                                                                                           \
    do {                                                                                                               \
        uint8_t want[] = {__VA_ARGS__}, got[sizeof want];                                                              \
        read_from(address, sizeof want, got);                                                                          \
        CHECK(memcmp(want, got, sizeof want) == 0);                                                                    \
    } while (0)

#ifdef REGMAP_WORDS
static void shape(void) {
    EXPECT(1, 0x41, 0x27);
    CHECK(state()->readings == 1 && state()->reads == 1 && state()->address == 1 && state()->value == 0x4127);
    /* The model may set a register at the last moment, and once for all its bytes. */
    EXPECT(0, 0x12, 0x34, 0x57);
    EXPECT(0, 0x12, 0x34, 0x58);
    /* The pointer stays where it was. */
    uint8_t again[3];
    CHECK(bench_i2c_read(B, 0, again, 3) == 3 && again[2] == 0x59);

    SEND(1, 0x9a, 0xbc); /* bit 15 starts something and reads as 0 */
    CHECK(state()->writes == 1 && state()->value == 0x9abc);
    EXPECT(1, 0x1a, 0xbc);
    /* Half a word changes nothing, and is said. */
    CHECK(bench_log(B)[0] == 0);
    SEND(1, 0x55);
    EXPECT(1, 0x1a, 0xbc);
    CHECK(state()->writes == 1 && strstr(bench_log(B), "within register 0x01"));

    EXPECT(9, 1, 2, 3, 4, 5); /* cleared by reading */
    EXPECT(9, 0, 0, 0, 0, 0);
    EXPECT(11, 0x00, 0xf5);
    EXPECT(11, 0x00, 0xf0);
    SEND(11, 0x00, 0x3f); /* cleared by ones */
    EXPECT(11, 0x00, 0xc0);
    EXPECT(0x20, 0xfe, 0xdc, 0xba, 0x98, 0x76, 0x54, 0x32, 0x10);
    SEND(0x20, 1, 2, 3, 4, 5, 6, 7, 8);
    EXPECT(0x20, 1, 2, 3, 4, 5, 6, 7, 8);

    CHECK(!strstr(bench_log(B), "can only be read"));
    SEND(0, 1, 2, 3);
    CHECK(strstr(bench_log(B), "write to RESULT, which can only be read"));
    CHECK(!strstr(bench_log(B), "goes on"));
    EXPECT(1, 0x1a, 0xbc, 0xff);
    CHECK(strstr(bench_log(B), "SETTING has 2 bytes"));
    EXPECT(7, 0xff);
    CHECK(strstr(bench_log(B), "no register 0x07"));
}
#endif

#ifdef REGMAP_BYTES
static void shape(void) {
    EXPECT(0, 0x30, 0x59, 0x23);
    EXPECT(8, 0x3c, 0x0f, 0x00, 0x00, 0x30); /* and after the last the first */
    EXPECT(9, 0x0f);                         /* the upper half alone */
    SEND(1, 0xff, 0xff);
    EXPECT(0, 0x30, 0x7f, 0x3f);
    CHECK(state()->writes == 2);
    SEND(0x0a, 0x01, 0x02); /* a word is one write */
    CHECK(state()->writes == 3 && state()->value == 0x0201);
    SEND(0x0b, 0x77); /* its upper half another, */
    CHECK(state()->writes == 4 && state()->value == 0x7701);
    SEND(0x0a, 0x66); /* and the lower one ends with the transfer */
    CHECK(state()->writes == 5 && state()->value == 0x7766);
    EXPECT(0x0a, 0x66, 0x77);
    CHECK(bench_log(B)[0] == 0);
    EXPECT(2, 0x3f, 0xff);
    CHECK(strstr(bench_log(B), "no register 0x03"));
}
#endif

#ifdef REGMAP_PAIRED
static void shape(void) {
    SEND(0, 0x11, 2, 0x12, 1, 0x13);
    EXPECT(0, 0x11, 0x13, 0x12);
    CHECK(bench_log(B)[0] == 0 && state()->writes == 3);
}
#endif

int main(void) {
    B = bench_new(&MODEL, 1);
    bench_power(B, true);
    shape();
    CHECK(bench_faults(B) == 0);
    bench_free(B);
    return 0;
}
