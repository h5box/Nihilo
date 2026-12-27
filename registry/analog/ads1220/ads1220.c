/* TI ADS1220, after SBAS501B. It speaks bit by bit with firmware that moves the wires, and in words
 * through a port.
 *
 * The result is what the inputs are at the end of a conversion, without noise: the filter is left out.
 * So is the start of the references and currents, which takes up to 200 us. */
#include "nh_model.h"
#include <math.h>
#include <string.h>

#define CLOCK 4.096e6
#define RESETTING (50 * NH_US)
#define TIMEOUT 13955     /* cycles of 256 kHz */
#define LOWEST_ANALOG 2.0 /* volts; an estimate, 2.3 V are promised */
#define FULL 8388608.0    /* steps */
enum { MUX_REFERENCE = 12, MUX_SUPPLY, MUX_SHORT, RATE_RESERVED = 7 };
enum { NORMAL, DUTY, TURBO };
enum { BYPASS = 1, CONTINUOUS = 4, TEMPERATURE = 2, BURN_OUT = 1, SWITCH = 8, READY_ON_DOUT = 2 };

/* Cycles of the clock, table 11. In turns DUTY takes four times as long and rests for three. */
static const int32_t single[2][7] = {{204850, 91218, 46226, 23762, 12562, 6994, 4242},
                                     {102434, 45618, 23122, 11890, 6290, 3506, 2130}};
static const int32_t in_turn[3][7] = {{204768, 91120, 46128, 23664, 12464, 6896, 4144},
                                      {823120, 364560, 184592, 94736, 49936, 27664, 16656},
                                      {102384, 45560, 23064, 11832, 6232, 3448, 2072}};
static const double idac[8] = {0, 10e-6, 50e-6, 100e-6, 250e-6, 500e-6, 1e-3, 1.5e-3};

static const int inputs[4] = {PIN_AIN0, PIN_AIN1, PIN_AIN2, PIN_AIN3};
static const int into[6] = {ELEM_INTO_AIN0_AMPS, ELEM_INTO_AIN1_AMPS,  ELEM_INTO_AIN2_AMPS,
                            ELEM_INTO_AIN3_AMPS, ELEM_INTO_REFP0_AMPS, ELEM_INTO_REFN0_AMPS};
static const int out_of[4] = {ELEM_OUT_AIN0_AMPS, ELEM_OUT_AIN1_AMPS, ELEM_OUT_AIN2_AMPS, ELEM_OUT_AIN3_AMPS};
/* AINP and AINN of the first twelve choices; -1 is ground. */
static const int8_t pairs[12][2] = {{0, 1}, {0, 2}, {0, 3},  {1, 2},  {1, 3},  {2, 3},
                                    {1, 0}, {3, 2}, {0, -1}, {1, -1}, {2, -1}, {3, -1}};

typedef struct chip {
    nh_time due;          /* the conversion that runs ends then, or NH_NEVER */
    nh_time began;        /* the first clock of a command */
    double hertz;         /* at CLK, or 0 */
    nh_time rose, period; /* of that clock, when it comes edge by edge */
    int32_t data;
    uint8_t reg[4];
    uint8_t out[4], at, length; /* bytes on their way out */
    uint8_t in, bits;           /* a byte that is coming in */
    uint8_t writing, place;     /* registers still to come, and where to */
    bool half;                  /* SCLK is high */
    bool reading;               /* RDATA or RREG: nothing is decoded */
    bool fresh;                 /* a result that has not begun to go out */
    bool ready;                 /* DRDY is low */
    bool running, in_turn;      /* one conversion, or one after the other */
    bool down, sleepy;          /* powered down, or when this conversion is over */
    bool closed;                /* the switch at AIN3 */
    bool raised;                /* DRDY has gone up before the next result */
    bool words, told, told_clock, told_word;
} chip;

static double hertz(const chip *c) {
    return c->hertz > 0 ? c->hertz : CLOCK;
}
static nh_time cycles(const chip *c, double n) {
    return (nh_time)(n / hertz(c) * (double)NH_S + 0.5);
}
static int mode(const chip *c) {
    int m = c->reg[1] >> 3 & 3;
    return m == 3 ? NORMAL : m;
}
static int rate(const chip *c) {
    int r = c->reg[1] >> 5;
    return r == RATE_RESERVED ? 0 : r;
}
static int mux(const chip *c) {
    return c->reg[0] >> 4;
}
static int gain(const chip *c) {
    return 1 << (c->reg[0] >> 1 & 7);
}
static bool monitors(const chip *c) {
    return mux(c) == MUX_REFERENCE || mux(c) == MUX_SUPPLY;
}
static bool amplifies(const chip *c) {
    return !monitors(c) && !(c->reg[0] & BYPASS && gain(c) <= 4);
}

/* Page 7, typical, with the reference inside. */
static void draw(nh_part *p, const chip *c) {
    static const double analog[3][4] = {
        {240e-6, 340e-6, 425e-6, 510e-6}, {65e-6, 95e-6, 115e-6, 135e-6}, {360e-6, 540e-6, 715e-6, 890e-6}};
    static const double digital[3] = {75e-6, 55e-6, 95e-6};
    double a = 0.1e-6, d = 0.3e-6;
    if (c->running) {
        int m = mode(c) == DUTY && !c->in_turn ? NORMAL : mode(c), g = gain(c);
        a = analog[m][!amplifies(c) ? 0 : g <= 16 ? 1 : g == 32 ? 2 : 3];
        d = digital[m];
        int reference = c->reg[2] >> 6;
        a += (reference == 1 || reference == 2) && !(c->reg[1] & TEMPERATURE) && m != DUTY ? 70e-6 : 0;
    }
    a += c->reg[2] & 7 && !c->down ? 190e-6 : 0;
    nh_load(p, PIN_AVDD, a);
    nh_load(p, PIN_DVDD, d);
}

/* Current sources and the switch. */
static void feed(nh_part *p, const chip *c) {
    double add[6] = {0}, take[4] = {0};
    if (!c->down) {
        for (int shift = 2; shift <= 5; shift += 3) {
            int to = c->reg[3] >> shift & 7;
            if (to >= 1 && to <= 6)
                add[to - 1] += idac[c->reg[2] & 7];
        }
        if (c->reg[1] & BURN_OUT && mux(c) < 12) {
            const int8_t *pair = pairs[mux(c)];
            add[pair[0]] += 10e-6;
            if (pair[1] >= 0)
                take[pair[1]] += 10e-6;
        }
    }
    for (int i = 0; i < 6; i++)
        nh_tune(p, into[i], add[i]);
    for (int i = 0; i < 4; i++)
        nh_tune(p, out_of[i], take[i]);
    nh_tune(p, ELEM_PSW_CLOSED, c->closed);
    draw(p, c);
}

static void ask(nh_part *p, const chip *c) {
    /* DRDY goes up for two cycles of the modulator before the next result. */
    nh_time early = cycles(c, mode(c) == TURBO ? 16 : 32);
    bool up = c->due != NH_NEVER && c->ready && !c->raised && c->in_turn && c->due > early;
    nh_wake_at(p, up ? c->due - early : c->due);
}

static void show_ready(nh_part *p, chip *c, bool ready) {
    c->ready = ready;
    nh_drive(p, PIN_DRDY, ready ? NH_LOW : NH_HIGH);
}

/* DOUT between two bytes. */
static void show_idle(nh_part *p, const chip *c) {
    bool low = c->reg[3] & READY_ON_DOUT && c->ready;
    nh_drive(p, PIN_DOUT, nh_level(p, PIN_CS) ? NH_Z : low ? NH_LOW : NH_HIGH);
}

static void convert(nh_part *p, chip *c) {
    bool turbo = mode(c) == TURBO;
    double n = c->in_turn ? in_turn[mode(c) == DUTY ? NORMAL : mode(c)][rate(c)] + (turbo ? 114 : 210)
                          : single[turbo][rate(c)];
    c->due = nh_now(p) + cycles(c, n);
    if (!c->in_turn && c->hertz <= 0)
        c->due += turbo ? 25 * NH_US : 50 * NH_US; /* the oscillator starts */
    c->running = true;
    c->down = c->sleepy = c->raised = false;
    feed(p, c);
    ask(p, c);
}

static double reference(nh_part *p, int which) {
    return which == 0   ? 2.048
           : which == 1 ? nh_volts(p, PIN_REFP0) - nh_volts(p, PIN_REFN0)
           : which == 2 ? nh_volts(p, PIN_AIN0) - nh_volts(p, PIN_AIN3)
                        : nh_volts(p, PIN_AVDD);
}

static double limit(double x, double low, double high) {
    return x < low ? low : x > high ? high : x;
}

/* What comes out of the amplifier. Its two halves reach to 0.2 V from ground and the supply. */
static double amplify(nh_part *p, chip *c, double plus, double minus) {
    double supply = nh_volts(p, PIN_AVDD), middle = (plus + minus) / 2, half = gain(c) * (plus - minus) / 2;
    if (!amplifies(c))
        return 2 * half;
    double high = limit(middle + half, 0.2, supply - 0.2), low = limit(middle - half, 0.2, supply - 0.2);
    if (!c->told && (middle < supply / 4 - 1e-3 || high != middle + half || low != middle - half)) {
        c->told = true;
        nh_fault(p,
                 "with a gain of %d and %.4f V between them the inputs have to lie at %.2f V to %.2f V, not at %.2f V: "
                 "the amplifier is at its end",
                 gain(c), plus - minus, fmax(supply / 4, 0.2 + fabs(half)), supply - 0.2 - fabs(half), middle);
    }
    return high - low;
}

static int32_t measure(nh_part *p, chip *c) {
    double supply = nh_volts(p, PIN_AVDD);
    if (supply < LOWEST_ANALOG)
        return 0;
    if (c->reg[1] & TEMPERATURE)
        return (int32_t)floor(limit(nh_ambient(p) / 0.03125, -8192, 8191) + 0.5) * 1024;
    double full = reference(p, monitors(c) ? 0 : c->reg[2] >> 6), volts;
    int pin = PIN_AVDD;
    if (full < 0.75) {
        if (!c->told)
            nh_fault(p, "the reference has %.2f V and needs at least 0.75 V: the result means nothing", full);
        c->told = true;
        return (int32_t)FULL - 1;
    }
    if (mux(c) == MUX_SUPPLY) {
        volts = supply / 4;
    } else if (mux(c) == MUX_REFERENCE) {
        volts = reference(p, c->reg[2] >> 6 == 2 ? 2 : 1) / 4;
    } else {
        double plus = supply / 2, minus = supply / 2;
        if (mux(c) < 12) {
            const int8_t *pair = pairs[mux(c)];
            pin = inputs[pair[0]];
            plus = nh_volts(p, pin);
            minus = pair[1] < 0 ? 0 : nh_volts(p, inputs[pair[1]]);
        }
        volts = amplify(p, c, plus, minus);
        volts = (volts + nh_stimulus(p, STIM_OFFSET) * gain(c)) * (1 + nh_stimulus(p, STIM_GAIN));
    }
    int32_t code = (int32_t)limit(floor(volts / full * FULL + 0.5), -FULL, FULL - 1);
    return nh_converted_from(p, pin, code, -(int32_t)FULL, (int32_t)FULL - 1);
}

static void put_out(chip *c, const uint8_t *bytes, int n) {
    memcpy(c->out, bytes, (size_t)n);
    c->length = (uint8_t)n;
    c->at = 0;
}
static void put_data(chip *c) {
    const uint8_t bytes[3] = {(uint8_t)(c->data >> 16), (uint8_t)(c->data >> 8), (uint8_t)c->data};
    put_out(c, bytes, 3);
    c->fresh = false;
}

/* The byte that goes out with the next eight clocks. */
static uint8_t next(chip *c) {
    if (c->at == c->length && c->fresh && !c->reading)
        put_data(c);
    return c->at < c->length ? c->out[c->at++] : 0xff;
}

static void reset(nh_part *p, chip *c) {
    double kept = c->hertz;
    bool words = c->words;
    memset(c, 0, sizeof *c);
    c->hertz = kept;
    c->words = words;
    show_ready(p, c, false);
    show_idle(p, c);
    convert(p, c);
    c->due += RESETTING;
    ask(p, c);
}

static void settled(nh_part *p, chip *c) {
    c->told = false;
    if ((c->reg[0] >> 4 == 15 || c->reg[1] >> 5 == RATE_RESERVED || (c->reg[1] >> 3 & 3) == 3) && !c->told_word) {
        c->told_word = true;
        nh_fault(p, "the registers are %02x %02x %02x %02x: one of these settings is reserved", c->reg[0], c->reg[1],
                 c->reg[2], c->reg[3]);
    }
    if (mux(c) >= 8 && mux(c) < 12 && amplifies(c) && !c->told) {
        c->told = true;
        nh_fault(p, "an input against ground needs PGA_BYPASS and a gain of 1, 2 or 4");
    }
    if (!(c->reg[2] & SWITCH))
        c->closed = false;
    c->in_turn = c->running && c->in_turn && c->reg[1] & CONTINUOUS;
    convert(p, c);
}

static void command(nh_part *p, chip *c, uint8_t byte) {
    int count = (byte & 3) + 1;
    if (byte >> 1 == 3) {
        reset(p, c);
    } else if (byte >> 1 == 4) {
        c->in_turn = c->reg[1] & CONTINUOUS;
        c->closed = c->reg[2] & SWITCH;
        show_ready(p, c, false);
        convert(p, c);
    } else if (byte >> 1 == 1) {
        c->sleepy = true;
        if (!c->running) {
            c->down = true;
            c->closed = false;
            feed(p, c);
        }
    } else if (byte >> 4 == 1) {
        put_data(c);
        c->reading = true;
    } else if (byte >> 4 == 2) {
        uint8_t bytes[4];
        for (int i = 0; i < count; i++)
            bytes[i] = c->reg[((byte >> 2) + i) & 3];
        put_out(c, bytes, count);
        c->reading = true;
    } else if (byte >> 4 == 4) {
        c->place = byte >> 2 & 3;
        c->writing = (uint8_t)count;
    } else if (byte && byte != 0xff && !c->told_word) {
        c->told_word = true;
        nh_note(p, "0x%02x is no command", byte);
    }
}

static void take(nh_part *p, chip *c, uint8_t byte) {
    if (c->writing) {
        c->reg[c->place++ & 3] = byte;
        if (!--c->writing)
            settled(p, c);
    } else if (!c->reading) {
        command(p, c, byte);
    } else if (c->at == c->length) {
        c->reading = false;
    }
}

static void quiet(chip *c) {
    c->bits = c->writing = 0;
    c->half = false;
    c->reading = false;
}

/* CS goes low: the last result can be read, again if need be; the document does not say so. */
static void select(nh_part *p, chip *c) {
    quiet(c);
    put_data(c);
    show_idle(p, c);
}

static void power(nh_part *p, void *state, bool on) {
    chip *c = state;
    memset(c, 0, sizeof *c);
    if (!on)
        return;
    reset(p, c);
    if (!nh_level(p, PIN_CS))
        select(p, c);
    c->length = 0;
}

static void wake(nh_part *p, void *state) {
    chip *c = state;
    nh_time now = nh_now(p);
    if (now < c->due) {
        c->raised = true;
        show_ready(p, c, false);
        if (!c->bits)
            show_idle(p, c);
        ask(p, c);
        return;
    }
    if (nh_volts(p, PIN_AVDD) < LOWEST_ANALOG) {
        /* No analog supply, no result. */
        c->due = now + NH_MS;
        ask(p, c);
        return;
    }
    c->data = measure(p, c);
    c->fresh = true;
    c->raised = false;
    if (c->words && !nh_level(p, PIN_CS) && c->at < 2 && !c->told_clock) {
        c->told_clock = true;
        nh_note(p, "a result came while CS was low: through a port the next word is still the one from before");
    }
    show_ready(p, c, true);
    if (!c->bits && c->at == c->length)
        show_idle(p, c);
    c->running = c->in_turn && !c->sleepy;
    if (c->running) {
        c->due = now + cycles(c, in_turn[mode(c)][rate(c)]);
    } else {
        c->due = NH_NEVER;
        c->in_turn = false;
        if (c->sleepy) {
            c->down = true;
            c->closed = false;
        }
        feed(p, c);
    }
    ask(p, c);
}

static void clock(nh_part *p, chip *c, bool high) {
    nh_time now = nh_now(p);
    if (high) {
        if ((c->bits || c->writing || c->reading) && now - c->began > cycles(c, 16.0 * TIMEOUT))
            quiet(c);
        if (!c->bits) {
            if (!c->writing && !c->reading)
                c->began = now;
            if (c->ready && !c->reading) {
                show_ready(p, c, false);
                ask(p, c);
            }
            c->in = next(c); /* one register for both ways */
        }
        c->half = true;
        nh_drive(p, PIN_DOUT, c->in & 0x80 ? NH_HIGH : NH_LOW);
        return;
    }
    if (!c->half)
        return;
    c->half = false;
    c->in = (uint8_t)(c->in << 1 | nh_level(p, PIN_DIN));
    if (++c->bits < 8)
        return;
    c->bits = 0;
    take(p, c, c->in);
}

static void clock_runs(nh_part *p, chip *c, double hertz_there) {
    c->hertz = hertz_there;
    if (hertz_there > 0 && (hertz_there < 0.5e6 || hertz_there > 4.5e6))
        nh_fault(p, "CLK has %.3f MHz: 0.5 MHz to 4.5 MHz are allowed", hertz_there / 1e6);
}

static bool pwm(nh_part *p, void *state, int pin, const nh_pulses *pulses) {
    if (pin != PIN_CLK)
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
    if (pin == PIN_CLK) {
        if (high)
            tick(p, c);
        return;
    }
    if (pin == PIN_CS) {
        if (!high)
            select(p, c);
        else {
            quiet(c);
            nh_drive(p, PIN_DOUT, NH_Z);
        }
    } else if (pin == PIN_SCLK && !nh_level(p, PIN_CS)) {
        clock(p, c, high);
    }
}

static uint32_t spi(nh_part *p, void *state, int port, uint32_t in, int bits) {
    chip *c = state;
    c->words = true;
    if (bits) {
        nh_when w = nh_when_of(p, port);
        /* What this byte has read was there before: only the next ones find the interface as after CS. */
        if ((c->writing || c->reading) && w.from - c->began > cycles(c, 16.0 * TIMEOUT))
            quiet(c);
        if (!c->writing && !c->reading)
            c->began = w.from;
        if (c->ready && !c->reading) {
            show_ready(p, c, false);
            ask(p, c);
        }
        take(p, c, (uint8_t)in);
    } else {
        nh_listen(p, port, &(nh_msg){.flags = NH_CPHA});
        select(p, c);
    }
    return next(c);
}

const nh_model ads1220 = {
    .name = "ads1220",
    .state_size = sizeof(chip),
    .power = power,
    .wake = wake,
    .edge = edge,
    .pwm = pwm,
    .spi = spi,
};
