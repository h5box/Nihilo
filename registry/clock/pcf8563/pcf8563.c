/* NXP PCF8563, after its data sheet rev. 10.
 *
 * What the document calls undefined after power-up is the first of January 2000 at midnight here.
 * Left out: the test mode with a clock at CLKOUT and the way round the reset, both for testers;
 * a part that is told to go there says so. */
#include "nh_model.h"
#include <string.h>

enum { CONTROL1, CONTROL2, SECONDS, MINUTES, HOURS, DAYS, WEEKDAYS, MONTHS, YEARS };
enum { ALARM = 0x09, CLKOUT = 0x0d, TIMER_CONTROL, TIMER, REGISTERS };
enum { TEST1 = 0x80, STOP = 0x20 };
enum { TI_TP = 0x10, AF = 0x08, TF = 0x04, AIE = 0x02, TIE = 0x01 };
enum { VL = 0x80, CENTURY = 0x80, OFF = 0x80, FE = 0x80, TE = 0x80 };
#define AFTER_STOP 0.507874 /* s to the first second, the middle of 0.507813 and 0.507935 */

typedef struct clock {
    uint8_t reg[REGISTERS], at;
    bool commanded, running;
    bool open;                           /* somebody reads or writes, and the time stands still */
    bool pending;                        /* a second that has to wait for that */
    bool matched;                        /* the alarm has been true since the last second */
    nh_time ready, second, count, pulse; /* the ends of the start, the second, the countdown, the pulse at INT */
    nh_time rest;                        /* of the countdown, while STOP holds it */
    int wave;                            /* at CLKOUT; 0 for none */
} clock;

static const uint8_t mask[REGISTERS] = {0xa8, 0x1f, 0xff, 0x7f, 0x3f, 0x3f, 0x07, 0x9f,
                                        0xff, 0xff, 0xbf, 0xbf, 0x87, 0x83, 0x83, 0xff};

static int number(uint8_t bcd) {
    return (bcd >> 4) * 10 + (bcd & 15);
}
static uint8_t bcd(int n) {
    return (uint8_t)(n / 10 << 4 | n % 10);
}

static nh_time seconds(nh_part *p, double s) {
    return (nh_time)(s * (double)NH_S * (1 - 1e-6 * nh_stimulus(p, STIM_DRIFT)));
}

/* One step of the countdown. */
static nh_time step(nh_part *p, const clock *c) {
    static const double length[4] = {1 / 4096.0, 1 / 64.0, 1, 60};
    return seconds(p, length[c->reg[TIMER_CONTROL] & 3]);
}

static bool held(const clock *c) {
    return c->reg[CONTROL1] & STOP;
}

static void countdown(nh_part *p, clock *c) {
    bool on = c->reg[TIMER_CONTROL] & TE && c->reg[TIMER];
    nh_time whole = c->reg[TIMER] * step(p, c);
    c->rest = on && held(c) ? whole : 0;
    c->count = on && !held(c) ? nh_now(p) + whole : NH_NEVER;
}

static uint8_t remaining(nh_part *p, const clock *c) {
    nh_time rest = c->count == NH_NEVER ? c->rest : c->count - nh_now(p);
    return rest ? (uint8_t)((rest + step(p, c) - 1) / step(p, c)) : c->reg[TIMER];
}

static bool alarmed(const clock *c) {
    static const uint8_t bits[4] = {0x7f, 0x3f, 0x3f, 0x07};
    bool any = false;
    for (int i = 0; i < 4; i++) {
        uint8_t wanted = c->reg[ALARM + i];
        if (wanted & OFF)
            continue;
        any = true;
        if ((wanted ^ c->reg[MINUTES + i]) & bits[i])
            return false;
    }
    return any;
}

static void onward(clock *c) {
    static const uint8_t days[13] = {31, 31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31};
    uint8_t *r = c->reg;
    int s = (number(r[SECONDS] & 0x7f) + 1) % 60;
    r[SECONDS] = (uint8_t)((r[SECONDS] & VL) | bcd(s));
    if (s)
        return;
    r[MINUTES] = bcd((number(r[MINUTES]) + 1) % 60);
    if (!r[MINUTES]) {
        r[HOURS] = bcd((number(r[HOURS]) + 1) % 24);
        if (!r[HOURS]) {
            int month = number(r[MONTHS] & 0x1f), year = number(r[YEARS]), day = number(r[DAYS]) + 1;
            r[WEEKDAYS] = (uint8_t)((r[WEEKDAYS] + 1) % 7);
            if (day > days[month > 12 ? 0 : month] + (month == 2 && year % 4 == 0)) {
                day = 1;
                month = month % 12 + 1;
                if (month == 1) {
                    r[YEARS] = bcd((year + 1) % 100);
                    r[MONTHS] ^= r[YEARS] ? 0 : CENTURY;
                }
                r[MONTHS] = (uint8_t)((r[MONTHS] & CENTURY) | bcd(month));
            }
            r[DAYS] = bcd(day);
        }
    }
    bool now = alarmed(c);
    if (now && !c->matched)
        r[CONTROL2] |= AF;
    c->matched = now;
}

static void show(nh_part *p, clock *c) {
    static const int hertz[4] = {32768, 1024, 32, 1};
    uint8_t flags = c->reg[CONTROL2];
    bool timer = flags & TI_TP ? c->pulse != NH_NEVER : flags & TF;
    bool low = (flags & AF && flags & AIE) || (timer && flags & TIE);
    nh_drive(p, PIN_INT, low ? NH_LOW : NH_Z);
    int wave = c->reg[CLKOUT] & FE ? hertz[c->reg[CLKOUT] & 3] : 0;
    if (!c->running || (held(c) && wave != hertz[0]))
        wave = 0;
    if (wave != c->wave) {
        if (wave)
            nh_pwm(p, PIN_CLKOUT, wave / (1 - 1e-6 * nh_stimulus(p, STIM_DRIFT)), 0.5);
        else
            nh_drive(p, PIN_CLKOUT, NH_Z);
        /* Typical currents at 3 V. */
        nh_load(p, PIN_VDD, wave == hertz[0] ? 550e-9 : 250e-9);
    }
    c->wave = wave;
    nh_time next = c->running ? c->second : c->ready;
    next = c->count < next ? c->count : next;
    nh_wake_at(p, c->pulse < next ? c->pulse : next);
}

static void power(nh_part *p, void *state, bool on) {
    clock *c = state;
    if (!on)
        return;
    c->reg[CONTROL1] = 0x08;
    c->reg[SECONDS] = VL;
    c->reg[DAYS] = c->reg[MONTHS] = 1;
    memset(&c->reg[ALARM], OFF, 4);
    c->reg[CLKOUT] = FE;
    c->reg[TIMER_CONTROL] = 3;
    c->second = c->count = c->pulse = NH_NEVER;
    c->ready = nh_now(p) + (nh_time)(nh_param(p, PARAM_STARTUP) * (double)NH_S);
    c->wave = -1;
    show(p, c);
}

static void wake(nh_part *p, void *state) {
    clock *c = state;
    nh_time now = nh_now(p);
    if (!c->running && now >= c->ready) {
        c->running = true;
        c->second = now + seconds(p, 1);
    }
    if (c->pulse <= now)
        c->pulse = NH_NEVER;
    if (c->count <= now) {
        static const double width[4] = {1 / 4096.0, 1 / 64.0, 1 / 64.0, 1 / 64.0};
        int source = c->reg[TIMER_CONTROL] & 3;
        c->reg[CONTROL2] |= TF;
        c->pulse = now + seconds(p, width[source] / (source < 2 && c->reg[TIMER] == 1 ? 2 : 1));
        c->count += c->reg[TIMER] * step(p, c);
    }
    if (c->second <= now) {
        c->second += seconds(p, 1);
        if (!c->open) {
            onward(c);
        } else if (!c->pending) {
            c->pending = true;
        } else {
            /* Its watchdog lets go of the bus; one of the two seconds is lost. */
            nh_fault(p, "a transfer took longer than a second, and the clock has lost one");
            c->open = c->pending = false;
            onward(c);
        }
    }
    show(p, c);
}

static bool i2c_start(nh_part *p, void *state, int port, bool read) {
    clock *c = state;
    (void)port, (void)read;
    if (!c->running)
        return false;
    if (nh_volts(p, PIN_VDD) < 1.75)
        nh_fault(p, "talked to at %.2f V, and its bus needs 1.8 V", nh_volts(p, PIN_VDD));
    c->open = true;
    c->commanded = false;
    return true;
}

static void i2c_stop(nh_part *p, void *state, int port) {
    clock *c = state;
    (void)port;
    if (c->open && c->pending)
        onward(c);
    c->open = c->pending = false;
    show(p, c);
}

static bool valid(uint8_t at, uint8_t v) {
    static const uint8_t low[7] = {0, 0, 0, 1, 0, 1, 0}, high[7] = {59, 59, 23, 31, 6, 12, 99};
    int n = number(v);
    return (v & 15) <= 9 && n >= low[at - SECONDS] && n <= high[at - SECONDS];
}

static bool i2c_write(nh_part *p, void *state, int port, uint8_t byte) {
    clock *c = state;
    (void)port;
    if (!c->open)
        return false;
    if (!c->commanded) {
        c->commanded = true;
        c->at = byte & 15;
        return true;
    }
    uint8_t at = c->at, v = byte & mask[at], was = c->reg[at];
    c->at = (uint8_t)((at + 1) % REGISTERS);
    c->reg[at] = v;
    switch (at) {
    case CONTROL1:
        if (v & TEST1)
            nh_fault(p, "its test mode, with a clock at CLKOUT, is not simulated");
        if (v & STOP && !(was & STOP)) {
            c->second = NH_NEVER;
            c->rest = c->count == NH_NEVER ? 0 : c->count - nh_now(p);
            c->count = NH_NEVER;
        } else if (was & STOP && !(v & STOP)) {
            c->second = nh_now(p) + seconds(p, AFTER_STOP);
            c->count = c->rest ? nh_now(p) + c->rest : NH_NEVER;
            c->rest = 0;
        }
        break;
    case CONTROL2:
        /* A flag is cleared by 0 and kept by 1. */
        c->reg[at] = (uint8_t)((v & ~(AF | TF)) | (v & was & (AF | TF)));
        if (!(v & TF))
            c->pulse = NH_NEVER;
        break;
    case TIMER:
        countdown(p, c);
        break;
    case TIMER_CONTROL:
        if (v != was)
            countdown(p, c);
        break;
    default:
        if (at >= SECONDS && at <= YEARS) {
            uint8_t shown = at == SECONDS ? v & 0x7f : at == MONTHS ? v & 0x1f : v;
            if (!valid(at, shown))
                nh_note(p, "0x%02x is no value for the time register 0x%02x", byte, at);
        }
        /* The flag comes only when the time goes on to a match, not when one is written. */
        c->matched = alarmed(c);
    }
    show(p, c);
    return true;
}

static uint8_t i2c_read(nh_part *p, void *state, int port) {
    clock *c = state;
    (void)port;
    if (!c->open)
        return 0xff;
    uint8_t value = c->at == TIMER ? remaining(p, c) : c->reg[c->at];
    c->at = (uint8_t)((c->at + 1) % REGISTERS);
    return value;
}

const nh_model pcf8563 = {
    .name = "pcf8563",
    .state_size = sizeof(clock),
    .power = power,
    .wake = wake,
    .i2c_start = i2c_start,
    .i2c_write = i2c_write,
    .i2c_read = i2c_read,
    .i2c_stop = i2c_stop,
};
