/* Weighs with both converters: what lies there at first, then after how many results a load is all there. */
#include "board.h"
#include "bridge_adc_drv.h"
#include "cs1237_drv.h"
#include "hal.h"

/* 3000 g give 1 mV/V, of a range of 1/2 V/V divided by 128. */
#define STEPS 2147484
#define STILL 2 /* grams that two results may lie apart */
#define LATER_MS 60000

typedef struct {
    const char *name;
    int32_t rest, last;
    int seen, moving; /* results, and those since the load came */
    bool done, late;
} scale;

static void say(const char *text) {
    hal_uart_puts(BOARD_SERIAL, text);
}

static void number(int32_t value) {
    char text[12];
    int at = sizeof text - 1;
    uint32_t left = value < 0 ? -(uint32_t)value : (uint32_t)value;
    text[at] = 0;
    do
        text[--at] = (char)('0' + left % 10);
    while (left /= 10);
    if (value < 0)
        text[--at] = '-';
    say(text + at);
}

static int32_t apart(int32_t a, int32_t b) {
    return a > b ? a - b : b - a;
}

static void tell(const scale *s, const char *what, int32_t grams) {
    say(s->name);
    say(what);
    number(grams);
    say(" g");
}

static void take(scale *s, int error, int32_t steps) {
    if (error) {
        say("ERR\n");
        return;
    }
    int32_t grams = (int32_t)(((int64_t)steps * 3000 + (steps < 0 ? -STEPS / 2 : STEPS / 2)) / STEPS);
    if (++s->seen == 4) {
        s->rest = grams;
        tell(s, " at rest ", grams);
        say("\n");
    } else if (s->seen > 4 && !s->done && apart(grams, s->rest) > STILL) {
        if (s->moving++ && apart(grams, s->last) <= STILL) {
            /* The one before was right already. */
            tell(s, " ", s->last);
            say(" after ");
            number(s->moving - 1);
            say(" results\n");
            s->done = true;
        }
    } else if (s->done && !s->late && hal_millis() > LATER_MS) {
        tell(s, " then ", grams);
        say("\n");
        s->late = true;
    }
    s->last = grams;
}

int main(void) {
    static scale one = {.name = "CS1237"}, two = {.name = "HX711"};
    static cs1237 cell;
    static bridge_adc other;
    hal_init();
    hal_uart_init(BOARD_SERIAL, 115200);
    bridge_adc_init(&other, BOARD_HX_SCK, BOARD_HX_DOUT);
    cs1237_init(&cell, BOARD_CS_SCLK, BOARD_CS_DOUT);
    if (cs1237_set(&cell, CS1237_40_SPS, CS1237_X128))
        say("ERR\n");
    for (;;) {
        int32_t steps = 0;
        if (cs1237_ready(&cell)) {
            int e = cs1237_read(&cell, &steps);
            take(&one, e, steps);
        }
        if (bridge_adc_ready(&other)) {
            int e = bridge_adc_read(&other, BRIDGE_A_128, &steps);
            take(&two, e, steps);
        }
    }
}
