/* What the functions of the ROM do that the loader and the drivers of ESP-IDF call: the registers that they set, hashes
 * fed in pieces, the order in which qsort() compares, and what reading the flash gives. The numbers are the functions'
 * addresses, registry/mcu/esp32c3/soc/rom_names.h has their names. */
#include "hal.h"

#define ROM(at, type, ...) ((type(*)(__VA_ARGS__))(at))
#define print ROM(0x40000040, int, const char *, ...)
#define REG(at) (*(volatile uint32_t *)(at))
#define COUNT(a) (sizeof(a) / sizeof(a)[0])

/* Interrupts, pins and their matrix */
static const struct {
    uint32_t at, words;
} areas[] = {{0x600c2000, 0x198 / 4}, {0x60004020, 1},  {0x60004074, 26},
             {0x60004154, 128},       {0x60004554, 26}, {0x60009004, 22}};
static uint32_t before[600];

static void calls(uint32_t at, uint32_t a, uint32_t b, uint32_t c, uint32_t d) {
    uint32_t *was = before;
    for (uint32_t n = 0; n < COUNT(areas); n++)
        for (uint32_t i = 0; i < areas[n].words; i++)
            *was++ = REG(areas[n].at + 4 * i);
    ROM(at, void, uint32_t, uint32_t, uint32_t, uint32_t)(a, b, c, d);
    print("%x(%x, %x, %x, %x)", at, a, b, c, d);
    was = before;
    for (uint32_t n = 0; n < COUNT(areas); n++)
        for (uint32_t i = 0; i < areas[n].words; i++, was++) {
            uint32_t is = REG(areas[n].at + 4 * i);
            if (is != *was)
                print(" %x: %x -> %x", areas[n].at + 4 * i, *was, is);
        }
    print("\n");
}

static void sets(void) {
    static const uint32_t of[][5] = {
        {0x400005a0, 4, 63},       {0x400005a0, 5, 64, 1}, {0x400005a0, 30, 65},   {0x400005a4, 4, 63},
        {0x400005a4, 5, 64, 1, 1}, {0x400005a4, 4, 128},   {0x400005cc, 14, 0},    {0x400005cc, 14, 3},
        {0x400005e0, 7, 3},        {0x400005e0, 31, 15},   {0x400005e4, 2},        {0x400005e4, 1},
        {0x400005f0, 9, 1},        {0x400005f0, 9, 0},     {0x400005f4, 0, 21, 9}, {0x400005f4, 1, 22, 9},
        {0x400005e8, 0x200},       {0x400005ec, 0x200},
    };
    for (uint32_t i = 0; i < COUNT(of); i++)
        calls(of[i][0], of[i][1], of[i][2], of[i][3], of[i][4]);
}

static uint32_t state[64], digest[8];
static uint8_t text[200];

static void shows(const char *name, uint32_t words) {
    print("%s", name);
    for (uint32_t i = 0; i < words; i++)
        print(" %08x", digest[i]);
    print("\n");
}

static void hashes(void) {
    static const uint32_t cuts[] = {0, 3, 55, 64, 70, 128, 200};
    for (uint32_t i = 0; i < sizeof text; i++)
        text[i] = (uint8_t)(i * 7 + 1);
    ROM(0x40000644, void, void)(); /* ets_sha_enable */
    for (uint32_t i = 0; i < COUNT(cuts); i++) {
        ROM(0x40000614, void, void *)(state); /* MD5Init, MD5Update, MD5Final */
        ROM(0x40000618, void, void *, const void *, uint32_t)(state, text, cuts[i]);
        ROM(0x40000618, void, void *, const void *, uint32_t)(state, text + cuts[i], sizeof text - cuts[i]);
        ROM(0x4000061c, void, void *, void *)(digest, state);
        shows("md5", 4);
        ROM(0x40000650, int, void *, int)(state, 2); /* ets_sha_init for SHA-256, ets_sha_update, ets_sha_finish */
        ROM(0x4000065c, int, void *, const void *, uint32_t, bool)(state, text, cuts[i], false);
        ROM(0x4000065c, int, void *, const void *, uint32_t, bool)(state, text + cuts[i], sizeof text - cuts[i], true);
        ROM(0x40000660, int, void *, void *)(state, digest);
        shows("sha", 8);
    }
    ROM(0x40000648, void, void)(); /* ets_sha_disable */
}

static uint32_t compared, order;
static int by_tens(const void *a, const void *b) {
    int x = *(const int *)a, y = *(const int *)b;
    compared++;
    order = (order << 5 | order >> 27) ^ (uint32_t)(x * 1000 + y);
    return x / 10 - y / 10;
}

/* Many are equal in what is compared and differ in the rest. From 7 on it takes the middle of three, from 41 on of
 * nine. */
static void sorts(void) {
    static int a[200];
    static const int counts[] = {0, 1, 2, 3, 6, 7, 8, 20, 40, 41, 100, 200};
    for (uint32_t k = 0; k < COUNT(counts); k++)
        for (int spread = 3; spread < 200; spread += 97) {
            int n = counts[k];
            for (int i = 0; i < n; i++)
                a[i] = (i * 37 + 11) % spread * 10 + i % 10;
            compared = order = 0;
            ROM(0x40000434, void, void *, size_t, size_t, int (*)(const void *, const void *))
            (a, (size_t)n, sizeof a[0], by_tens);
            uint32_t sum = 0;
            for (int i = 0; i < n; i++)
                sum = (sum << 5 | sum >> 27) ^ (uint32_t)a[i];
            print("sort %d of %d: %d %08x %08x\n", n, spread, compared, order, sum);
        }
}

static void reads(void) {
    for (uint32_t n = 4; n <= 64; n += 20) {
        for (uint32_t i = 0; i < 16; i++)
            state[i] = 0;
        int got = ROM(0x40000130, int, uint32_t, void *, uint32_t)(0x100, state, n); /* esp_rom_spiflash_read */
        uint32_t same = 0;
        for (uint32_t i = 0; i < 16; i++)
            same += state[i] == REG(0x3c000100 + 4 * i);
        print("read %d: %d, %d\n", n, got, same >= n / 4);
    }
}

int main(void) {
    sets();
    hashes();
    sorts();
    reads();
    print("done\n");
    for (;;)
        hal_idle();
}
