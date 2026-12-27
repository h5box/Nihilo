/* TI ADS131M04, after SBAS890D. It speaks bit by bit with firmware that moves the wires, and in bytes through
 * a port.
 *
 * What goes in during a period of conversion is taken at its end; the filter is computed over whole periods.
 * There is no noise. Left out, and said so when firmware asks for it: global chopping, the filter that blocks
 * direct voltage, the phases of the channels, and the mode that looks for a current without a clock. */
#include "nh_model.h"
#include <math.h>
#include <string.h>

#define VREF 1.2
#define FULL 8388607.0
#define SENSED 2.4 /* V at AVDD */
enum { ID, STATUS, MODE, CLOCK, GAIN, CFG = 6, THRESHOLD_LSB = 8, CHANNEL = 9, REGISTERS = 0x1d, MAP_CRC = 0x3e };
enum { CONFIG, OCAL, GCAL = 3, EACH = 5 }; /* registers of a channel */
enum { LOCKED = 0x8000, RESYNC = 0x4000, MAP = 0x2000, CRC_ERR = 0x1000 };
enum { REG_CRC_EN = 0x2000, RX_CRC_EN = 0x1000, ANSI = 0x0800, TIMEOUT = 0x10, FLOATS = 2, PULSES = 1 };
enum { NONE = 0, RESET = 0x11, STANDBY = 0x22, WAKEUP = 0x33, LOCK = 0x555, UNLOCK = 0x655 };
enum { WREG = 3, RREG = 5 };
enum { WORDS = 6 }; /* of an ordinary frame */

/* What a register keeps of what is written. */
static const uint16_t kept[REGISTERS] = {0,      0,      0x3f1f, 0x0f3f, 0x7777, 0,      0x1fff, 0xffff, 0xff0f, 0xffc7,
                                         0xffff, 0xff00, 0xffff, 0xff00, 0xffc7, 0xffff, 0xff00, 0xffff, 0xff00, 0xffc7,
                                         0xffff, 0xff00, 0xffff, 0xff00, 0xffc7, 0xffff, 0xff00, 0xffff, 0xff00};
static const int positive[4] = {PIN_AIN0P, PIN_AIN1P, PIN_AIN2P, PIN_AIN3P};
static const int negative[4] = {PIN_AIN0N, PIN_AIN1N, PIN_AIN2N, PIN_AIN3N};
static const int loads[4] = {ELEM_IN0_OHMS, ELEM_IN1_OHMS, ELEM_IN2_OHMS, ELEM_IN3_OHMS};

typedef struct chip {
    double hertz;         /* at CLKIN, or 0 */
    nh_time rose, period; /* of that clock, when it comes edge by edge */
    nh_time due;          /* the next conversion ends, or the chip has started */
    nh_time release;      /* DRDY goes up, or NH_NEVER */
    nh_time fell;         /* SYNC */
    nh_time began;        /* a frame */
    double past[4][2];    /* the periods before, as shares of the full scale */
    int32_t data[4][2];   /* results that nobody has read, the older one first */
    uint16_t reg[REGISTERS], map, flags;
    uint16_t answer; /* the command of the last frame */
    uint8_t waiting; /* results */
    uint8_t fast;    /* results still to come from the fast filter */
    bool starting, asleep, missed;
    bool told_input, told_clock, told_left, told_fast;
    /* a frame */
    bool open, half, crc_bad;
    uint8_t in, out_bits, bits; /* a byte on its way */
    uint8_t width;              /* bytes of a word */
    uint8_t out[4 * 131];
    uint16_t length, at; /* bytes to go out, and that have come in */
    uint16_t command, crc, word;
    uint8_t place, written; /* of WREG */
    uint8_t change;         /* 1: other settings, 2: the filter begins anew */
    bool answers_reset;
} chip;

static nh_time cycles(const chip *c, double n) {
    return (nh_time)(n / c->hertz * (double)NH_S + 0.5);
}
static int osr(const chip *c) {
    return c->reg[CLOCK] & 0x20 ? 64 : 128 << (c->reg[CLOCK] >> 2 & 7);
}
static int gain(const chip *c, int i) {
    return 1 << (c->reg[GAIN] >> (4 * i) & 7);
}
static bool enabled(const chip *c, int i) {
    return c->reg[CLOCK] >> (8 + i) & 1;
}

static void show(nh_part *p, const chip *c, bool ready) {
    nh_drive(p, PIN_DRDY, ready ? NH_LOW : c->reg[MODE] & FLOATS ? NH_Z : NH_HIGH);
}
static void ask(nh_part *p, const chip *c) {
    nh_wake_at(p, c->release < c->due ? c->release : c->due);
}

/* Typical currents of page 8, with all channels. */
static void feed(nh_part *p, const chip *c) {
    static const double analog[4] = {1e-3, 2e-3, 3.5e-3, 3.5e-3}, digital[4] = {0.1e-3, 0.2e-3, 0.4e-3, 0.4e-3};
    int mode = c->reg[CLOCK] & 3;
    nh_load(p, PIN_AVDD, c->asleep ? 0.3e-6 : analog[mode]);
    nh_load(p, PIN_DVDD, c->asleep ? 1e-6 : digital[mode]);
    /* Equation 4; from a gain of 8 on 1 uA per volt. */
    for (int i = 0; i < 4; i++)
        nh_tune(p, loads[i],
                c->asleep || c->hertz <= 0 || !enabled(c, i) ? 1e9
                : gain(c, i) > 4                             ? 1e6
                                                             : 330e3 * 4.096e6 / (c->hertz / 2));
}

static void check(nh_part *p, chip *c) {
    static const double most[4] = {2.08e6, 4.15e6, 8.4e6, 8.4e6};
    double top = most[c->reg[CLOCK] & 3];
    if (!c->asleep && c->hertz > 0 && !c->told_clock && (c->hertz < 0.3e6 || c->hertz > top)) {
        c->told_clock = true;
        nh_fault(p, "CLKIN has %.3f MHz, this power mode takes 0.3 MHz to %.2f MHz", c->hertz / 1e6, top / 1e6);
    }
    bool more = c->reg[CFG] & 0x101 || c->reg[THRESHOLD_LSB] & 15;
    for (int i = 0; i < 4; i++)
        more = more || c->reg[CHANNEL + EACH * i] >> 6;
    if (more && !c->told_left) {
        c->told_left = true;
        nh_note(p, "chopping, phases, the block for direct voltage and the search for a current are not computed here");
    }
}

/* The filters are empty; `wait` periods of the modulator pass before they begin to fill. */
static void restart(nh_part *p, chip *c, int wait) {
    memset(c->past, 0, sizeof c->past);
    c->waiting = 0;
    c->missed = false;
    c->release = NH_NEVER;
    c->due = c->asleep || c->hertz <= 0 ? NH_NEVER : nh_now(p) + cycles(c, 2.0 * (wait + osr(c)));
    show(p, c, false);
    ask(p, c);
}

static void reset(nh_part *p, chip *c) {
    memset(c->reg, 0, sizeof c->reg);
    /* The lower half is not told. */
    c->reg[ID] = 0x2400;
    c->reg[MODE] = 0x0510;
    c->reg[CLOCK] = 0x0f0e;
    c->reg[CFG] = 0x0600;
    for (int i = 0; i < 4; i++)
        c->reg[CHANNEL + EACH * i + GCAL] = 0x8000;
    c->flags = c->map = 0;
    c->asleep = false;
    c->fast = 2;
    feed(p, c);
    check(p, c);
    restart(p, c, 300);
}

/* Of one channel now, as a share of its full scale. */
static double sample(nh_part *p, chip *c, int i) {
    int mux = c->reg[CHANNEL + EACH * i] & 3;
    if (mux)
        return mux == 1 ? 0 : mux == 2 ? 2 / 15.0 : -2 / 15.0;
    double plus = nh_volts(p, positive[i]), minus = nh_volts(p, negative[i]);
    double top = nh_volts(p, PIN_AVDD) - (gain(c, i) > 4 ? 1.8 : 0);
    if (!c->told_input && (fmax(plus, minus) > top + 1e-3 || fmin(plus, minus) < -1.301)) {
        c->told_input = true;
        nh_fault(p, "channel %d has %.3f V and %.3f V at its inputs; with a gain of %d -1.3 V to %.2f V are allowed", i,
                 plus, minus, gain(c, i), top);
    }
    return (plus - minus) * gain(c, i) / VREF;
}

static int32_t limit(double v) {
    return (int32_t)fmax(-FULL - 1, fmin(FULL, floor(v + 0.5)));
}

static void convert(nh_part *p, chip *c) {
    int n = osr(c) / 1024;
    if (c->waiting == 2) {
        for (int i = 0; i < 4; i++)
            c->data[i][0] = c->data[i][1];
        c->waiting = 1;
    }
    for (int i = 0; i < 4; i++) {
        double now = enabled(c, i) ? sample(p, c, i) : 0, *past = c->past[i], v;
        if (c->fast)
            v = now;
        else if (n > 1) /* the first two of n results of the sinc3 filter hold something of the period before */
            v = (now * (n - 1) + past[0]) / n;
        else
            v = (now + 4 * past[0] + past[1]) / 6;
        past[1] = past[0];
        past[0] = now;
        const uint16_t *r = &c->reg[CHANNEL + EACH * i];
        double offset = (int32_t)((uint32_t)r[OCAL] << 16 | r[OCAL + 1]) / 256;
        double factor = ((uint32_t)r[GCAL] << 8 | r[GCAL + 1] >> 8) / 8388608.0;
        c->data[i][c->waiting] = enabled(c, i) ? limit((limit(v * (FULL + 1)) - offset) * factor) : 0;
        if (enabled(c, i))
            c->data[i][c->waiting] =
                nh_converted_from(p, positive[i], c->data[i][c->waiting], -(int32_t)FULL - 1, (int32_t)FULL);
    }
    if (c->fast)
        c->fast--;
    if (c->reg[CLOCK] & 0x0f00)
        c->waiting++;
}

static void wake(nh_part *p, void *state) {
    chip *c = state;
    if (c->starting) {
        c->starting = false;
        reset(p, c);
        return;
    }
    if (nh_now(p) >= c->release) {
        c->release = NH_NEVER;
        show(p, c, false);
    }
    if (nh_now(p) >= c->due) {
        c->due = nh_now(p) + cycles(c, 2.0 * osr(c));
        if (nh_volts(p, PIN_AVDD) >= SENSED) {
            bool pulses = c->reg[MODE] & PULSES;
            convert(p, c);
            /* A pulse that nobody has answered costs the next one. */
            bool shown = c->waiting && !(pulses && c->missed);
            c->missed = pulses && shown;
            if (shown) {
                show(p, c, true);
                c->release = pulses ? nh_now(p) + cycles(c, 4) : c->due - cycles(c, 4);
            }
        }
    }
    ask(p, c);
}

/* ------------------------------------------------------------------ frames */

static uint16_t crc(const chip *c, uint16_t sum, uint8_t byte) {
    uint16_t with = c->reg[MODE] & ANSI ? 0x8005 : 0x1021;
    sum ^= (uint16_t)(byte << 8);
    for (int i = 0; i < 8; i++)
        sum = (uint16_t)(sum << 1 ^ (sum & 0x8000 ? with : 0));
    return sum;
}

static void put(chip *c, uint16_t v) {
    uint8_t *o = c->out + c->length;
    memset(o, 0, c->width);
    o[0] = (uint8_t)(v >> 8);
    o[1] = (uint8_t)v;
    c->length += c->width;
}

static uint16_t status(const chip *c) {
    uint16_t v = c->flags | (c->reg[MODE] & 0x0f00);
    for (int i = 0; i < 4; i++)
        v |= (uint16_t)((c->waiting && enabled(c, i)) << i);
    return v;
}
static uint16_t value(chip *c, int i) {
    if (i == STATUS) {
        uint16_t v = status(c);
        c->flags &= LOCKED;
        return v;
    }
    return i < REGISTERS ? c->reg[i] : i == MAP_CRC ? c->map : 0;
}

/* The frame that goes out next: the answer to the last command, the results and a sum. */
static void open(nh_part *p, chip *c) {
    static const uint8_t widths[4] = {2, 3, 4, 4};
    int mode = c->reg[MODE] >> 8 & 3, kind = c->answer >> 13, first = c->answer >> 7 & 63, n = c->answer & 127;
    c->open = true;
    c->began = nh_now(p);
    c->width = widths[mode];
    c->length = c->at = c->command = c->word = 0;
    c->crc = 0xffff;
    c->crc_bad = false;
    if (kind == RREG && n) {
        put(c, (uint16_t)(c->answer | 0xe000));
        for (int i = 0; i <= n; i++)
            put(c, value(c, first + i));
    } else {
        put(c, c->answers_reset    ? 0xff24
               : kind == RREG      ? value(c, first)
               : c->answer == NONE ? value(c, STATUS)
                                   : c->answer);
        for (int i = 0; i < 4; i++) {
            uint32_t v = (uint32_t)c->data[i][0];
            uint8_t *o = c->out + c->length;
            int sign = mode == 3;
            for (int k = 0; k < c->width; k++)
                o[k] = k < sign ? (uint8_t)(v >> 24) : k - sign < 3 ? (uint8_t)(v >> (16 - 8 * (k - sign))) : 0;
            c->length += c->width;
        }
    }
    uint16_t sum = 0xffff;
    for (int i = 0; i < c->length; i++)
        sum = crc(c, sum, c->out[i]);
    put(c, sum);
    c->answers_reset = false;
}

/* The oldest result has been read. */
static void fetched(nh_part *p, chip *c) {
    if (!c->waiting)
        return;
    c->missed = false;
    if (--c->waiting) {
        /* DRDY goes up for so short a time that the document tells not to wait for it. */
        for (int i = 0; i < 4; i++)
            c->data[i][0] = c->data[i][1];
        return;
    }
    if (!(c->reg[MODE] & PULSES)) {
        c->release = NH_NEVER;
        show(p, c, false);
        ask(p, c);
    }
}

static void write_register(chip *c, uint16_t v) {
    int i = c->place++;
    if (i >= REGISTERS || !kept[i])
        return;
    c->written++;
    uint16_t old = c->reg[i];
    c->reg[i] = v & kept[i];
    c->change |= 1;
    /* Another rate or channel begins anew; that another rate does is an estimate. */
    if (i == CLOCK && ((old ^ v) & 0x3c || v & ~old & 0x0f00))
        c->change |= 2;
}

/* How many words come before the sum over them. */
static int counted(const chip *c) {
    return c->command >> 13 == WREG ? 2 + (c->command & 127) : 1;
}

static void word(chip *c, int i) {
    if (i == 0)
        c->command = c->word;
    int n = counted(c);
    if (i > 0 && i < n && !(c->flags & LOCKED)) {
        if (i == 1) {
            c->place = c->command >> 7 & 63;
            c->written = 0;
        }
        write_register(c, c->word);
    }
    if (i == n && c->reg[MODE] & RX_CRC_EN)
        c->crc_bad = c->word != c->crc;
}

/* CS has gone up, or all words have come. */
static void close(nh_part *p, chip *c) {
    int words = c->at / c->width, kind = c->command >> 13;
    uint16_t command = words ? c->command : NONE;
    bool locked = c->flags & LOCKED;
    c->open = c->half = false;
    c->bits = 0;
    if (c->change) {
        uint16_t sum = 0xffff;
        for (int i = MODE; i < REGISTERS; i++)
            sum = crc(c, crc(c, sum, (uint8_t)(c->reg[i] >> 8)), (uint8_t)c->reg[i]);
        if (c->reg[MODE] & REG_CRC_EN && sum != c->map) {
            c->map = sum;
            c->flags |= MAP;
        }
        c->told_input = c->told_clock = false;
        check(p, c);
        feed(p, c);
        if (c->change & 2)
            restart(p, c, 300);
        c->change = 0;
    }
    c->answer = NONE;
    if (words && c->reg[MODE] & RX_CRC_EN && (c->crc_bad || words <= counted(c))) {
        c->flags |= CRC_ERR;
    } else if (command == UNLOCK) {
        c->flags &= (uint16_t)~LOCKED;
        c->answer = UNLOCK;
    } else if (kind == RREG && words) {
        c->answer = command;
    } else if (locked) {
        return;
    } else if (kind == WREG && words) {
        c->answer = (uint16_t)((command & 0x1f80) | 0x4000 | ((c->written - 1) & 127));
        if (words < counted(c))
            nh_fault(p, "WREG ends after %d of %d registers", words - 1, counted(c) - 1);
    } else if (command == RESET) {
        c->answer = RESET;
        if (words >= WORDS) {
            reset(p, c);
            c->answers_reset = true;
        }
    } else if (command == LOCK) {
        c->flags |= LOCKED;
        c->answer = LOCK;
    } else if (command == STANDBY || command == WAKEUP) {
        c->answer = command;
        if (c->asleep != (command == STANDBY)) {
            c->asleep = command == STANDBY;
            feed(p, c);
            restart(p, c, 8);
        }
    }
}

static void take(nh_part *p, chip *c, uint8_t v) {
    int k = c->at % c->width, i = c->at / c->width;
    c->at++;
    if (k < 2)
        c->word = (uint16_t)(c->word << 8 | v);
    if (k == c->width - 1)
        word(c, i);
    if (i < counted(c) || (i == 0 && k < c->width - 1))
        c->crc = crc(c, c->crc, v);
    int ends = c->length;
    if (c->at == ends && (c->answer >> 13 != RREG || !(c->answer & 127)))
        fetched(p, c);
    int longer = (counted(c) + !!(c->reg[MODE] & RX_CRC_EN)) * c->width;
    if (c->at >= ends && c->at >= longer)
        close(p, c);
}

static uint8_t next(const chip *c) {
    return c->open && c->at < c->length ? c->out[c->at] : 0;
}

/* A frame that lasts too long is over. */
static bool ran_out(const chip *c, nh_time now) {
    return c->open && c->reg[MODE] & TIMEOUT && c->hertz > 0 && now - c->began > cycles(c, 32768);
}

static void clock(nh_part *p, chip *c, bool high) {
    if (high) {
        if (ran_out(c, nh_now(p))) {
            c->open = false;
            c->bits = 0;
        }
        if (!c->open)
            open(p, c);
        if (!c->bits)
            c->out_bits = next(c);
        c->half = true;
        nh_drive(p, PIN_DOUT, c->out_bits >> (7 - c->bits) & 1 ? NH_HIGH : NH_LOW);
    } else if (c->half) {
        c->half = false;
        c->in = (uint8_t)(c->in << 1 | nh_level(p, PIN_DIN));
        if (++c->bits == 8) {
            c->bits = 0;
            take(p, c, c->in);
        }
    }
}

static void clock_runs(nh_part *p, chip *c, double hertz) {
    c->hertz = hertz;
    if (c->starting)
        return;
    feed(p, c);
    check(p, c);
    restart(p, c, 300);
}

static bool pwm(nh_part *p, void *state, int pin, const nh_pulses *pulses) {
    if (pin != PIN_CLKIN)
        return false;
    clock_runs(p, state, pulses->hertz);
    return true;
}

/* A clock that comes edge by edge counts once two periods in a row are the same. */
static void tick(nh_part *p, chip *c) {
    nh_time now = nh_now(p), before = c->period;
    c->period = c->rose ? now - c->rose : 0;
    c->rose = now;
    double hertz = c->period ? (double)NH_S / (double)c->period : 0;
    if (before && fabs((double)before * hertz / (double)NH_S - 1) < 0.01 && fabs(hertz - c->hertz) > 0.01 * hertz)
        clock_runs(p, c, hertz);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    chip *c = state;
    if (pin == PIN_CLKIN) {
        if (high)
            tick(p, c);
        return;
    }
    if (c->starting)
        return;
    if (pin == PIN_SYNC && !high) {
        c->fell = nh_now(p);
    } else if (pin == PIN_SYNC && c->hertz > 0) {
        nh_time low = nh_now(p) - c->fell;
        if (low >= cycles(c, 2048)) {
            c->open = c->half = false;
            c->answer = c->bits = 0;
            reset(p, c);
        } else if (c->asleep) {
            if (!c->told_left)
                nh_note(p, "a pulse at SYNC in standby begins the search for a current, which is not computed here");
            c->told_left = true;
        } else if (low >= cycles(c, 1)) {
            /* Nothing happens if it falls together with a result. */
            nh_time period = cycles(c, 2.0 * osr(c)), before = c->due > c->fell ? (c->due - c->fell) % period : 0;
            if (before > cycles(c, 2) && period - before > cycles(c, 2)) {
                c->flags |= RESYNC;
                restart(p, c, 300);
            }
        }
    } else if (pin == PIN_CS) {
        if (high && c->open && c->at)
            close(p, c);
        c->open = c->half = false;
        c->bits = 0;
        nh_drive(p, PIN_DOUT, high ? NH_Z : NH_LOW);
    } else if (pin == PIN_SCLK && !nh_level(p, PIN_CS)) {
        clock(p, c, high);
    }
}

static uint32_t spi(nh_part *p, void *state, int port, uint32_t in, int bits) {
    chip *c = state;
    if (!bits)
        nh_listen(p, port, &(nh_msg){.flags = NH_CPHA});
    if (c->starting)
        return 0;
    nh_when w = nh_when_of(p, port);
    if (w.bit_ps && w.bit_ps < 61 * NH_NS && nh_volts(p, PIN_DVDD) < 2.65 && !c->told_fast) {
        c->told_fast = true;
        nh_fault(p, "SCLK has %.1f MHz: below 2.7 V at DVDD 15.6 MHz are allowed", 1e6 / w.bit_ps);
    }
    if (bits && c->open && !c->at)
        c->began = w.from;
    if (bits && ran_out(c, w.from)) {
        c->open = false;
        open(p, c);
    }
    if (bits && c->open)
        take(p, c, (uint8_t)in);
    if (!c->open)
        open(p, c);
    return next(c);
}

static void power(nh_part *p, void *state, bool on) {
    chip *c = state;
    memset(c, 0, sizeof *c);
    if (!on)
        return;
    c->starting = true;
    c->release = NH_NEVER;
    c->due = nh_now(p) + 250 * NH_US;
    c->reg[CLOCK] = 0x0f0e;
    feed(p, c);
    nh_drive(p, PIN_DRDY, NH_LOW);
    nh_drive(p, PIN_DOUT, NH_Z);
    ask(p, c);
}

const nh_model ads131m04 = {
    .name = "ads131m04",
    .state_size = sizeof(chip),
    .power = power,
    .wake = wake,
    .edge = edge,
    .pwm = pwm,
    .spi = spi,
};
