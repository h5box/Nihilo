#include "calls.h"

const char *firmware[4];

void calls_begin(int argc, char **argv) {
    CHECK(argc > 1 && argc <= 5);
    for (int i = 1; i < argc; i++)
        firmware[i - 1] = argv[i];
}

static bool runs(void) {
    return word_of("rounds", 0) > 0 && cpu()->asleep;
}

void board_on(const char *elf) {
    rig_start(elf);
    CHECK(run_until(runs, 10 * NH_MS));
}

void put_word_of(const char *name, uint32_t value) {
    set(symbol(name), value);
}

void order(int function, uint32_t a, uint32_t b, uint32_t c, uint32_t d) {
    uint32_t arguments[] = {a, b, c, d};
    for (uint32_t i = 0; i < 4; i++)
        set(symbol("argument") + 4 * i, arguments[i]);
    put_word_of("order", (uint32_t)function);
}

bool is_done(void) {
    return word_of("order", 0) == CALL_NOTHING;
}

uint32_t call(int function, uint32_t a, uint32_t b, uint32_t c, uint32_t d) {
    order(function, a, b, c, d);
    CHECK(run_until(is_done, 10 * NH_S));
    return word_of("result", 0);
}

static uint32_t goal;
static bool is_there(void) {
    return !cpu()->asleep && cpu()->pc == goal;
}

nh_time reaches(const char *name) {
    goal = symbol(name);
    CHECK(run_until(is_there, NH_S));
    return bench_now(b);
}

void put_data(const void *bytes, int n) {
    CHECK(n <= DATA);
    for (int i = 0; i < n; i++)
        set8(symbol("data") + (uint32_t)i, ((const uint8_t *)bytes)[i]);
}

void get_data(void *bytes, int n) {
    for (uint32_t i = 0; i < (uint32_t)n; i++)
        ((uint8_t *)bytes)[i] = (uint8_t)(word_at(symbol("data") + (i & ~3u)) >> 8 * (i & 3));
}

uint32_t pin_code(int pin) {
    static const uint8_t codes[][2] = {
        {PIN_PA1, 0x01}, {PIN_PA2, 0x02}, {PIN_PC0, 0x20}, {PIN_PC1, 0x21}, {PIN_PC2, 0x22}, {PIN_PC3, 0x23},
        {PIN_PC4, 0x24}, {PIN_PC5, 0x25}, {PIN_PC6, 0x26}, {PIN_PC7, 0x27}, {PIN_PD0, 0x30}, {PIN_PD1, 0x31},
        {PIN_PD2, 0x32}, {PIN_PD3, 0x33}, {PIN_PD4, 0x34}, {PIN_PD5, 0x35}, {PIN_PD6, 0x36}, {PIN_PD7, 0x37},
    };
    for (unsigned i = 0; i < sizeof codes / sizeof *codes; i++)
        if (codes[i][0] == pin)
            return codes[i][1];
    CHECK(!"a pin of a port");
    return 0;
}
