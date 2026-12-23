#include "calls.h"

#include <math.h>
#include <stdio.h>
#include <string.h>

const char *firmware[4], *package;

void calls_begin(int argc, char **argv) {
    int n = 0;
    for (int i = 1; i < argc; i++) {
        if (strstr(argv[i], ".nhl"))
            package = argv[i];
        else if (n < 4)
            firmware[n++] = argv[i];
    }
    CHECK(n > 0);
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
    run_for(NH_US); /* what comes now is later than all it did */
    CHECK(stack_used() <= 224);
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

/* Each with the number that hal_mcu.h has for it */
static const struct {
    const char *name;
    int pin;
    uint32_t code;
} pins[] = {
    {"PA1", PIN_PA1, 0x01}, {"PA2", PIN_PA2, 0x02}, {"PC0", PIN_PC0, 0x20}, {"PC1", PIN_PC1, 0x21},
    {"PC2", PIN_PC2, 0x22}, {"PC3", PIN_PC3, 0x23}, {"PC4", PIN_PC4, 0x24}, {"PC5", PIN_PC5, 0x25},
    {"PC6", PIN_PC6, 0x26}, {"PC7", PIN_PC7, 0x27}, {"PD0", PIN_PD0, 0x30}, {"PD1", PIN_PD1, 0x31},
    {"PD2", PIN_PD2, 0x32}, {"PD3", PIN_PD3, 0x33}, {"PD4", PIN_PD4, 0x34}, {"PD5", PIN_PD5, 0x35},
    {"PD6", PIN_PD6, 0x36}, {"PD7", PIN_PD7, 0x37},
};

uint32_t pin_code(int pin) {
    int i = 0;
    while (pins[i].pin != pin)
        CHECK(++i < 18);
    return pins[i].code;
}

int pin_named(const char *name) {
    int i = 0;
    while (strcmp(pins[i].name, name))
        CHECK(++i < 18);
    return pins[i].pin;
}

/* ----------------------------------------------------------- the timers */

int all_outputs(const output **list) {
    static output all[64];
    static int n;
    char line[256], pin[8];
    FILE *f = n ? NULL : fopen(package, "r");
    while (f && fgets(line, sizeof line, f)) {
        output o = {0};
        if (sscanf(line, " map %7s TIM%d channel %d { remap TIM%*d %d; attr complementary %d", pin, &o.timer,
                   &o.channel, &o.remap, &o.complementary) < 4)
            continue;
        o.pin = pin_named(pin);
        CHECK(n < 64);
        all[n++] = o;
    }
    if (f)
        fclose(f);
    *list = all;
    return n;
}

uint32_t output_code(output o) {
    return (uint32_t)((o.timer - 1) << 8 | o.channel << 4 | o.complementary);
}

/* --------------------------------------------------------- a serial line */

static struct {
    int pin, n, i; /* the next bit is number i */
    double bit, start;
    bool sends;
    uint8_t bytes[1024];
} line;

static void next_bit(void *arg) {
    (void)arg;
    int byte = line.i / 10, k = line.i % 10;
    bool high = byte >= line.n || k == 9 || (k && line.bytes[byte] >> (k - 1) & 1);
    bench_wire(b, line.pin, high ? NH_HIGH : NH_LOW);
    line.sends = byte < line.n;
    if (line.sends)
        at((nh_time)(line.start + ++line.i * line.bit), next_bit, NULL);
}

void line_sends(int pin, double bit, const void *bytes, int n) {
    CHECK(n <= (int)sizeof line.bytes && line_is_idle());
    line.pin = pin, line.bit = bit, line.n = n, line.i = 0;
    line.start = (double)bench_now(b);
    memcpy(line.bytes, bytes, (size_t)n);
    next_bit(NULL);
}

bool line_is_idle(void) {
    return !line.sends;
}

int line_heard(int pin, nh_time from, double bit, double error, int *bytes, int room) {
    const bench_edge *edges;
    int all = bench_edges(b, &edges), n = 0;
    for (int i = 0; i < all;) {
        if (edges[i].pin != pin || edges[i].at < from || edges[i].high) {
            i++;
            continue;
        }
        double start = (double)edges[i].at, now = 0;
        int word = 0, level = 0, k = 0; /* k bits are known */
        for (i++; k < 10; i++) {
            while (i < all && edges[i].pin != pin)
                i++;
            now = i < all ? ((double)edges[i].at - start) / bit : 1e9;
            if (now > 9.5)
                break; /* the next frame */
            CHECK(fabs(now - round(now)) <= error);
            for (; k < (int)round(now); k++)
                word |= level << k;
            level = edges[i].high;
        }
        for (; k < 10; k++)
            word |= level << k;
        CHECK(n < room);
        bytes[n++] = word >> 9 ? word >> 1 & 0xff : 256;
        CHECK(now >= 10 - error); /* a whole stop bit */
    }
    return n;
}
