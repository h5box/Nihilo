/* Vishay TSOP38238, after its datasheet 82491, revision 2.1, and a remote control in front of it that sends the
 * NEC code as Vishay's document 80071, revision 2.3, describes it.
 *
 * What the document leaves open is taken as remote controls do it: the least significant bit goes first, and
 * the pause after the leader is 2.25 ms when a key is still held. Left out: other codes, the gain that
 * adapts itself to lamps, a reach that grows smaller in the sun, and pulses that light without a code makes. */
#include "nh_model.h"

#define PERIOD (NH_S / 38000)
#define LEADER (9 * NH_MS)
#define PAUSE (4500 * NH_US)
#define PAUSE_AGAIN (2250 * NH_US)
#define MARK (22 * PERIOD)
#define ZERO (1125 * NH_US)
#define ONE (2250 * NH_US)
#define SLOT (108 * NH_MS)
#define AMPS 0.45e-3
#define ENOUGH 0.25   /* mW/m2 */
#define TOO_MUCH 30e3 /* the sheet promises nothing above */

typedef struct remote {
    bool sends, dark;  /* a frame is under way; the light is on, as OUT shows it */
    bool again;        /* the frame only says that the key is still held */
    int mark;          /* 0: the leader, then the bits, then the one that ends the last */
    nh_time slot, now; /* begin of the frame and of this mark, at the remote control */
    uint32_t word;
} remote;

static nh_time answer(nh_part *p, bool end) {
    double s = nh_stimulus(p, STIM_STRETCH);
    s = s > -1 ? (s < 1 ? s : 1) : -1;
    /* 7 to 13 periods after the light, and 5 more or less at the end of a burst. */
    return (nh_time)((10 - 3 * s + (end ? 5 * s : 0)) * (double)PERIOD);
}

static bool seen(nh_part *p) {
    double light = nh_stimulus(p, STIM_LIGHT);
    return light >= ENOUGH && light <= TOO_MUCH;
}

static unsigned code(nh_part *p, int index) {
    double v = nh_stimulus(p, index);
    return v > 0 ? (v < 255 ? (unsigned)(v + 0.5) : 255) : 0;
}

static void begin(nh_part *p, remote *r, nh_time at, bool again) {
    unsigned address = code(p, STIM_ADDRESS), key = code(p, STIM_KEY);
    r->word = address | (address ^ 255) << 8 | key << 16 | (uint32_t)(key ^ 255) << 24;
    r->sends = true;
    r->again = again;
    r->mark = 0;
    r->slot = r->now = at;
    nh_wake_at(p, at + answer(p, false));
}

static void power(nh_part *p, void *state, bool on) {
    remote *r = state;
    if (!on)
        return;
    nh_load(p, PIN_VS, AMPS);
    nh_pull(p, PIN_OUT, NH_HIGH);
    nh_drive(p, PIN_OUT, NH_Z);
    if (nh_stimulus(p, STIM_PRESSED) >= 0.5)
        begin(p, r, nh_now(p), false);
}

static void wake(nh_part *p, void *state) {
    remote *r = state;
    if (!r->sends)
        return;
    if (!r->dark) {
        nh_drive(p, PIN_OUT, seen(p) ? NH_LOW : NH_Z);
        r->dark = true;
        nh_wake_at(p, r->now + (r->mark ? MARK : LEADER) + answer(p, true));
        return;
    }
    nh_drive(p, PIN_OUT, NH_Z);
    r->dark = false;
    if (r->mark == (r->again ? 1 : 33)) {
        r->sends = false;
        if (nh_stimulus(p, STIM_PRESSED) >= 0.5)
            begin(p, r, r->slot + SLOT, true);
        return;
    }
    if (r->mark == 0)
        r->now += LEADER + (r->again ? PAUSE_AGAIN : PAUSE);
    else
        r->now += r->word >> (r->mark - 1) & 1 ? ONE : ZERO;
    r->mark++;
    nh_wake_at(p, r->now + answer(p, false));
}

static void stimulus(nh_part *p, void *state, int index, double value) {
    remote *r = state;
    if (index != STIM_PRESSED)
        return;
    if (value >= 0.5 && !r->sends)
        begin(p, r, nh_now(p), false);
    else if (value < 0.5 && r->sends && nh_now(p) < r->slot)
        r->sends = false; /* let go in the pause between two frames */
}

const nh_model tsop38238 = {
    .name = "tsop38238",
    .state_size = sizeof(remote),
    .power = power,
    .wake = wake,
    .stimulus = stimulus,
};
