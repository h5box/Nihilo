/* Somebody who looks at five lights and says what they show, a line on the console for each new thing. */
#include "nh_model.h"

#include <stdio.h>

#define TICK (10 * NH_MS)
#define LIGHTS 5
#define ALL ((1u << LIGHTS) - 1)
#define STILL 70 /* ticks without a change: they shine, or are dark */
#define ODD 2
#define FLASH_LEAST 15 /* ticks that a flash of an alarm lasts: 170 ms, 150 to 250 are taken for one */
#define FLASH_MOST 25
#define BLINK_LEAST 45 /* and of the light that blinks: 500 ms */
#define BLINK_MOST 55
#define FLASHES 3

typedef struct eye_state {
    uint8_t now; /* what shines */
    uint16_t for_ticks;
    uint8_t flashes;
    bool blinks; /* it has blinked once */
    int said;
} eye_state;

enum { SAID_BLINKS = 20, SAID_WEAK = 40, SAID_ALARM = 100, SAID_NONSENSE };

static void say(nh_part *p, eye_state *s, int what, const char *text) {
    if (s->said == what)
        return;
    s->said = what;
    while (*text)
        nh_console(p, (uint8_t)*text++);
    nh_console(p, '\n');
}

/* How many shine from the lowest on; -1 with a gap. */
static int row(uint8_t lit) {
    int n = 0;
    while (n < LIGHTS && lit >> n & 1)
        n++;
    return lit >> n ? -1 : n;
}

/* The same if the lowest one is dark and shone before; 0 if nothing shines above it. */
static int row_above(uint8_t lit) {
    return lit & 1 || lit == 0 ? 0 : row(lit | 1);
}

static uint8_t look(nh_part *p) {
    uint8_t lit = 0;
    for (int i = 0; i < LIGHTS; i++)
        lit |= (uint8_t)(nh_level(p, PIN_L1 + i) << i);
    return lit;
}

static bool in(uint16_t ticks, uint16_t least, uint16_t most) {
    return ticks >= least && ticks <= most;
}

static void changed(nh_part *p, eye_state *s, uint8_t lit) {
    char text[16];
    /* What has just ended: `now`, for `for_ticks`. An alarm is dark, all, dark, all, dark, all; it may have been dark
     * before. */
    if (s->now == 0 && lit == ALL && s->for_ticks >= FLASH_LEAST)
        s->flashes = s->for_ticks > FLASH_MOST ? 1 : (uint8_t)(s->flashes + 1);
    else if (s->now != ALL || lit != 0 || !in(s->for_ticks, FLASH_LEAST, FLASH_MOST))
        s->flashes = 0;
    if (s->flashes == FLASHES) {
        say(p, s, SAID_ALARM, "alarm");
        s->flashes = 0;
    }
    int more = row(s->now), less = row(lit);
    bool weak = more > 1 && row_above(lit) == more, one = more > 0 && less == more - 1;
    if ((weak || one) && in(s->for_ticks, BLINK_LEAST, BLINK_MOST)) {
        if (s->blinks) {
            snprintf(text, sizeof text, weak ? "weak at %d" : "%d blinks", more);
            say(p, s, (weak ? SAID_WEAK : SAID_BLINKS) + more, text);
        }
        s->blinks = true;
    } else if (less <= more) {
        s->blinks = false;
    }
    s->now = lit;
    s->for_ticks = 0;
}

static void wake(nh_part *p, void *state) {
    eye_state *s = state;
    char text[16];
    uint8_t lit = look(p);
    if (lit != s->now)
        changed(p, s, lit);
    else if (s->for_ticks < STILL)
        s->for_ticks++;
    int n = row(s->now);
    if (n < 0 && s->for_ticks == (row_above(s->now) > 0 ? BLINK_MOST : ODD))
        say(p, s, SAID_NONSENSE, "nonsense");
    if (n >= 0 && s->for_ticks == STILL) {
        snprintf(text, sizeof text, n ? "%d shine" : "dark", n);
        say(p, s, n, text);
        s->blinks = false;
    }
    nh_wake_at(p, nh_now(p) + TICK);
}

static void power(nh_part *p, void *state, bool on) {
    if (!on)
        return;
    *(eye_state *)state = (eye_state){.said = -1};
    nh_wake_at(p, nh_now(p) + TICK);
}

const nh_model eye = {
    .name = "eye",
    .state_size = sizeof(eye_state),
    .power = power,
    .wake = wake,
};
