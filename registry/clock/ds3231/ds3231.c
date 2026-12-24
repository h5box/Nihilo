/* Maxim DS3231, after 19-5170 rev. 7.
 *
 * It has two supplies, so it is a part without one here: it looks at both every millisecond, and
 * forgets everything when both are too low. The oscillator starts at once, for which the document
 * has less than a second. Left out: the aging register, which can be written and changes nothing. */
#include "nh_model.h"
#include <math.h>
#include <string.h>

#define FAIL 2.575 /* V, where VCC gives way to VBAT */
#define LEAST 2.3  /* V, of either */
#define EVERY NH_MS
#define CONVERSION (125 * NH_MS)
#define RESET (250 * NH_MS)
enum { SECONDS, MINUTES, HOURS, DAY, DATE, MONTH, YEAR, ALARM1, ALARM2 = 0x0b, CONTROL = 0x0e, STATUS, AGING, WARM };
enum { EOSC = 0x80, BBSQW = 0x40, CONV = 0x20, INTCN = 0x04 };
enum { OSF = 0x80, EN32K = 0x08, BSY = 0x04 };
enum { REGISTERS = 0x13 };
typedef enum { UP, PRESSED, HELD } button;

typedef struct clock {
    uint8_t reg[REGISTERS], user[YEAR + 1], at;
    bool commanded, alive, mains, started, ticking;
    bool resets;                    /* RST is low by itself, so that nobody has pressed the button */
    nh_time second, half;           /* the next beginning of a second, and the middle of this one */
    nh_time converted, next_minute; /* end of a conversion, or NH_NEVER; the next one by itself */
    nh_time quiet;                  /* RST is low until then */
    nh_time bounced;                /* end of the first wait after the button went down */
    button button;
    int wave, clk; /* what INT and CLK32 do, so that they are told only of changes */
} clock;

static int number(uint8_t bcd) {
    return (bcd >> 4) * 10 + (bcd & 15);
}
static uint8_t bcd(int n) {
    return (uint8_t)(n / 10 << 4 | n % 10);
}

static nh_time second_of(const nh_part *p) {
    return (nh_time)((double)NH_S * (1 - 1e-6 * nh_stimulus((nh_part *)p, STIM_DRIFT)));
}

/* INT and CLK32. */
enum { FREE = -1, LOW = -2 };
static void show(nh_part *p, clock *c) {
    static const double hertz[4] = {1, 1024, 4096, 8192};
    uint8_t control = c->reg[CONTROL], status = c->reg[STATUS];
    int rate = control >> 3 & 3, wave = FREE;
    if (c->alive && (c->mains || control & BBSQW)) {
        if (control & INTCN)
            wave = control & status & 3 ? LOW : FREE;
        else if (c->ticking)
            wave = rate ? rate : nh_now(p) < c->half ? LOW : FREE;
    }
    if (wave != c->wave) {
        if (wave > 0)
            nh_pwm(p, PIN_INT, hertz[wave], 0.5);
        else
            nh_drive(p, PIN_INT, wave == LOW ? NH_LOW : NH_Z);
        c->wave = wave;
    }
    int clk = c->ticking && status & EN32K ? 1 : FREE;
    if (clk != c->clk) {
        if (clk == 1)
            nh_pwm(p, PIN_CLK32, 32768, 0.5);
        else
            nh_drive(p, PIN_CLK32, NH_Z);
        c->clk = clk;
    }
}

static void load(nh_part *p, const clock *c) {
    bool busy = c->converted != NH_NEVER;
    nh_load(p, PIN_VCC, c->alive && c->mains ? (busy ? 575e-6 : 110e-6) : 0);
    nh_load(p, PIN_VBAT, !c->alive ? 0 : c->mains ? 25e-9 : busy ? 575e-6 : c->ticking ? 0.84e-6 : 100e-9);
}

static void convert(nh_part *p, clock *c) {
    c->reg[STATUS] |= BSY;
    c->converted = nh_now(p) + CONVERSION;
    load(p, c);
}

static void start(nh_part *p, clock *c) {
    c->started = c->ticking = true;
    c->second = nh_now(p) + second_of(p);
    c->half = nh_now(p) + second_of(p) / 2;
    c->next_minute = nh_now(p) + 64 * NH_S;
    convert(p, c);
}

/* An hour as it stands in a register, 0 to 23. */
static int hour(uint8_t r) {
    return r & 0x40 ? number(r & 0x1f) % 12 + (r & 0x20 ? 12 : 0) : number(r & 0x3f);
}

static void put_hour(uint8_t *r, int h) {
    *r = *r & 0x40 ? (uint8_t)(0x40 | (h >= 12 ? 0x20 : 0) | bcd((h + 11) % 12 + 1)) : bcd(h);
}

static bool matches(const clock *c, int first, bool seconds) {
    const uint8_t *a = &c->reg[first];
    if (seconds) {
        if (!(*a & 0x80) && *a != c->reg[SECONDS])
            return false;
        a++;
    } else if (c->reg[SECONDS]) {
        return false;
    }
    if (!(a[0] & 0x80) && a[0] != c->reg[MINUTES])
        return false;
    if (!(a[1] & 0x80) && hour(a[1] & 0x7f) != hour(c->reg[HOURS]))
        return false;
    if (a[2] & 0x80)
        return true;
    return a[2] & 0x40 ? (a[2] & 0x0f) == c->reg[DAY] : (a[2] & 0x3f) == c->reg[DATE];
}

static void tick(clock *c) {
    static const uint8_t days[13] = {31, 31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31};
    uint8_t *r = c->reg;
    int month = number(r[MONTH] & 0x1f), year = number(r[YEAR]);
    r[SECONDS] = bcd((number(r[SECONDS]) + 1) % 60);
    if (!r[SECONDS]) {
        r[MINUTES] = bcd((number(r[MINUTES]) + 1) % 60);
        if (!r[MINUTES]) {
            int h = (hour(r[HOURS]) + 1) % 24;
            put_hour(&r[HOURS], h);
            if (!h) {
                r[DAY] = (uint8_t)(r[DAY] % 7 + 1);
                int date = number(r[DATE]) + 1;
                if (date > days[month > 12 ? 0 : month] + (month == 2 && year % 4 == 0)) {
                    date = 1;
                    month = month % 12 + 1;
                    if (month == 1) {
                        year = (year + 1) % 100;
                        r[YEAR] = bcd(year);
                        r[MONTH] ^= year ? 0 : 0x80;
                    }
                    r[MONTH] = (uint8_t)((r[MONTH] & 0x80) | bcd(month));
                }
                r[DATE] = bcd(date);
            }
        }
    }
    r[STATUS] |= (uint8_t)(matches(c, ALARM1, true) | matches(c, ALARM2, false) << 1);
}

static void supplies(nh_part *p, clock *c) {
    double vcc = nh_volts(p, PIN_VCC), vbat = nh_volts(p, PIN_VBAT);
    bool mains = vcc >= FAIL || (vcc >= LEAST && vcc >= vbat), alive = mains || vbat >= LEAST;
    if (!alive && c->alive) {
        memset(c, 0, sizeof *c);
        c->wave = c->clk = FREE;
        c->converted = NH_NEVER;
        nh_drive(p, PIN_INT, NH_Z);
        nh_drive(p, PIN_CLK32, NH_Z);
    }
    if (alive && !c->alive) {
        static const uint8_t first[REGISTERS] = {
            [DAY] = 1, [DATE] = 1, [MONTH] = 1, [CONTROL] = 0x1c, [STATUS] = OSF | EN32K};
        memcpy(c->reg, first, sizeof first);
        c->alive = true;
        c->converted = NH_NEVER;
        load(p, c);
    }
    if (vcc >= FAIL && !c->mains && c->ticking)
        c->quiet = nh_now(p) + RESET;
    if (mains != c->mains) {
        c->mains = mains;
        load(p, c);
    }
    if (vcc >= FAIL && !c->ticking)
        start(p, c);
    if (c->alive && !mains && c->ticking && c->reg[CONTROL] & EOSC) {
        c->ticking = false;
        c->reg[STATUS] |= OSF;
        load(p, c);
    }
    bool low = c->alive && (vcc < FAIL || nh_now(p) < c->quiet || c->button == PRESSED);
    c->resets = low;
    nh_drive(p, PIN_RST, low ? NH_LOW : NH_Z);
}

static void go_on(nh_part *p, clock *c) {
    nh_time now = nh_now(p);
    if (c->ticking && now >= c->second) {
        tick(c);
        c->half = c->second + second_of(p) / 2;
        c->second += second_of(p);
    }
    if (c->converted <= now) {
        int quarters = (int)floor(4 * nh_stimulus(p, STIM_TEMPERATURE) + 0.5);
        c->reg[WARM] = (uint8_t)(quarters >> 2);
        c->reg[WARM + 1] = (uint8_t)((quarters & 3) << 6);
        c->reg[STATUS] &= (uint8_t)~BSY;
        c->reg[CONTROL] &= (uint8_t)~CONV;
        c->converted = NH_NEVER;
        load(p, c);
    }
    if (c->ticking && now >= c->next_minute) {
        c->next_minute += 64 * NH_S;
        if (c->converted == NH_NEVER)
            convert(p, c);
    }
    if (c->button == PRESSED && now >= c->bounced)
        c->button = HELD;
    supplies(p, c);
    show(p, c);
    nh_time next = now + EVERY;
    if (c->ticking) {
        next = c->second < next ? c->second : next;
        next = c->half > now && c->half < next ? c->half : next;
    }
    nh_wake_at(p, next);
}

static void power(nh_part *p, void *state, bool on) {
    clock *c = state;
    if (!on)
        return;
    c->wave = c->clk = FREE;
    c->converted = NH_NEVER;
    go_on(p, c);
}

static void wake(nh_part *p, void *state) {
    go_on(p, state);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    clock *c = state;
    if (pin != PIN_RST || c->resets || nh_volts(p, PIN_VCC) < FAIL)
        return;
    if (!high && c->button == UP) {
        c->button = PRESSED;
        c->bounced = nh_now(p) + RESET;
        c->resets = true;
        nh_drive(p, PIN_RST, NH_LOW);
    } else if (high && c->button == HELD) {
        c->button = UP;
        c->quiet = nh_now(p) + RESET;
        c->resets = true;
        nh_drive(p, PIN_RST, NH_LOW);
    }
}

static bool i2c_start(nh_part *p, void *state, int port, bool read) {
    clock *c = state;
    (void)port, (void)read;
    if (!c->alive)
        return false;
    if (!c->started)
        start(p, c);
    c->commanded = false;
    memcpy(c->user, c->reg, sizeof c->user);
    return true;
}

static void onward(clock *c) {
    c->at = (uint8_t)((c->at + 1) % REGISTERS);
    if (!c->at)
        memcpy(c->user, c->reg, sizeof c->user);
}

static bool valid(uint8_t at, uint8_t v) {
    int n = number(v);
    if ((v & 15) > 9)
        return false;
    switch (at) {
    case SECONDS:
    case MINUTES:
        return n < 60;
    case HOURS:
        return v & 0x40 ? number(v & 0x1f) >= 1 && number(v & 0x1f) <= 12 : n < 24;
    case DAY:
        return n >= 1 && n <= 7;
    case DATE:
        return n >= 1 && n <= 31;
    case MONTH:
        return number(v & 0x7f) >= 1 && number(v & 0x7f) <= 12;
    default:
        return n < 100;
    }
}

static bool i2c_write(nh_part *p, void *state, int port, uint8_t byte) {
    clock *c = state;
    (void)port;
    if (!c->commanded) {
        c->at = (uint8_t)(byte % REGISTERS);
        c->commanded = true;
        return true;
    }
    uint8_t at = c->at;
    if (at <= YEAR) {
        if (!valid(at, byte))
            nh_note(p, "0x%02x is no value for the time register 0x%02x", byte, at);
        c->reg[at] = byte;
        if (at == SECONDS) {
            c->half = nh_now(p) + second_of(p) / 2;
            c->second = nh_now(p) + second_of(p);
        }
    } else if (at == CONTROL) {
        bool converts = byte & CONV && c->converted == NH_NEVER;
        c->reg[at] = (uint8_t)(byte | (c->reg[at] & CONV));
        if (converts)
            convert(p, c);
    } else if (at == STATUS) {
        c->reg[at] = (uint8_t)((c->reg[at] & byte & (OSF | 3)) | (c->reg[at] & BSY) | (byte & EN32K));
    } else if (at < WARM) {
        c->reg[at] = byte;
    }
    onward(c);
    show(p, c);
    return true;
}

static uint8_t i2c_read(nh_part *p, void *state, int port) {
    clock *c = state;
    (void)p, (void)port;
    uint8_t value = c->at <= YEAR ? c->user[c->at] : c->reg[c->at];
    onward(c);
    return value;
}

const nh_model ds3231 = {
    .name = "ds3231",
    .state_size = sizeof(clock),
    .power = power,
    .wake = wake,
    .edge = edge,
    .i2c_start = i2c_start,
    .i2c_write = i2c_write,
    .i2c_read = i2c_read,
};
