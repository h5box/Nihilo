/* TI ADS1256, after SBAS288K. It speaks bit by bit with firmware that moves the wires, and in words through
 * a port.
 *
 * A result is what the inputs are at the end of a conversion, without noise. After a change of the inputs,
 * the gain or the rate without a synchronization the results of table 15 lie between old and new. Left out:
 * the current into the inputs, the reset by a pattern at SCLK, and the clamp of the sensor currents at 3 V. */
#include "nh_model.h"
#include <math.h>
#include <string.h>

#define HERTZ 7.68e6 /* for which the document gives its times */
#define FULL 8388607.0
#define SENSED 4.0 /* V at AVDD; an estimate, 4.75 V are promised */
enum { STATUS, MUX, ADCON, DRATE, IO, OFC, FSC = 8, REGISTERS = 11 };
enum { ORDER = 8, ACAL = 4, BUFEN = 2 };
enum { WAKEUP = 0x00, RDATA = 0x01, RDATAC = 0x03, SDATAC = 0x0f, RREG = 1, WREG = 5 };
enum { SELFCAL = 0xf0, SELFOCAL, SELFGCAL, SYSOCAL, SYSGCAL, SYNC = 0xfc, STANDBY, RESET, WAKEUP2 };
enum { RUNNING, CALIBRATING, SYNCING, ASLEEP, HELD, OFF, STARTING }; /* what the converter does */

typedef struct speed {
    uint8_t code;
    double hertz;
    float settle, offset; /* tables 13 and 19, us */
    float gain[5];        /* table 20, for gains of 1, 2, 4, 8, and more */
    float both[5];        /* table 21 */
    uint32_t alpha, ideal;
    uint8_t mixed; /* table 15 */
} speed;

#define SAME(a, b)                                                                                                     \
    { a, a, a, a, b }
static const speed speeds[16] = {
    {0xf0, 30000, 210, 387, {417, 417, 451, 517, 651}, {596, 596, 692, 696, 892}, 0x400000, 0x44ac08, 5},
    {0xe0, 15000, 250, 453, {484, 484, 484, 551, 551}, {696, 696, 696, 762, 896}, 0x400000, 0x44ac08, 3},
    {0xd0, 7500, 310, 587, SAME(617, 751), SAME(896, 1029), 0x400000, 0x44ac08, 2},
    {0xc0, 3750, 440, 853, SAME(884, 884), SAME(1300, 1300), 0x400000, 0x44ac08, 1},
    {0xb0, 2000, 680, 1300, SAME(1400, 1400), SAME(2000, 2000), 0x3c0000, 0x494008, 1},
    {0xa1, 1000, 1180, 2300, SAME(2400, 2400), SAME(3600, 3600), 0x3c0000, 0x494008, 1},
    {0x92, 500, 2180, 4300, SAME(4500, 4500), SAME(6600, 6600), 0x3c0000, 0x494008, 1},
    {0x82, 100, 10180, 20300, SAME(21000, 21000), SAME(31200, 31200), 0x4b0000, 0x3a99a0, 1},
    {0x72, 60, 16840, 33700, SAME(34100, 34100), SAME(50900, 50900), 0x3e8000, 0x4651f3, 1},
    {0x63, 50, 20180, 40300, SAME(41700, 41700), SAME(61800, 61800), 0x4b0000, 0x3a99a0, 1},
    {0x53, 30, 33510, 67000, SAME(67800, 67800), SAME(101300, 101300), 0x3e8000, 0x4651f3, 1},
    {0x43, 25, 40180, 80300, SAME(83000, 83000), SAME(123200, 123200), 0x4b0000, 0x3a99a0, 1},
    {0x33, 15, 66840, 133700, SAME(135300, 135300), SAME(202100, 202100), 0x3e8000, 0x4651f3, 1},
    {0x23, 10, 100180, 200300, SAME(207000, 207000), SAME(307200, 307200), 0x5dc000, 0x2ee14c, 1},
    {0x13, 5, 200180, 400300, SAME(413700, 413700), SAME(613800, 613800), 0x5dc000, 0x2ee14c, 1},
    {0x03, 2.5, 400180, 800300, SAME(827000, 827000), SAME(1227200, 1227200), 0x5dc000, 0x2ee14c, 1},
};
/* Table 22: the gain of the whole system, us. */
static const float system_gain[16] = {417,   484,   617,   884,   1400,   2400,   4400,   20400,
                                      33700, 40400, 67000, 80400, 133700, 200400, 400400, 800400};

static const int inputs[9] = {PIN_AIN0, PIN_AIN1, PIN_AIN2, PIN_AIN3,  PIN_AIN4,
                              PIN_AIN5, PIN_AIN6, PIN_AIN7, PIN_AINCOM};
static const int into[9] = {ELEM_INTO_AIN0_AMPS, ELEM_INTO_AIN1_AMPS, ELEM_INTO_AIN2_AMPS,
                            ELEM_INTO_AIN3_AMPS, ELEM_INTO_AIN4_AMPS, ELEM_INTO_AIN5_AMPS,
                            ELEM_INTO_AIN6_AMPS, ELEM_INTO_AIN7_AMPS, ELEM_INTO_AINCOM_AMPS};
static const int out_of[9] = {ELEM_OUT_AIN0_AMPS, ELEM_OUT_AIN1_AMPS, ELEM_OUT_AIN2_AMPS,
                              ELEM_OUT_AIN3_AMPS, ELEM_OUT_AIN4_AMPS, ELEM_OUT_AIN5_AMPS,
                              ELEM_OUT_AIN6_AMPS, ELEM_OUT_AIN7_AMPS, ELEM_OUT_AINCOM_AMPS};
static const int ios[4] = {PIN_D0, PIN_D1, PIN_D2, PIN_D3};

typedef struct chip {
    nh_time due;          /* what the converter does ends then, or NH_NEVER */
    nh_time last;         /* the last edge of SCLK */
    nh_time up;           /* when it rose last */
    double hertz;         /* at XTAL1, or 0 */
    nh_time rose, period; /* of that clock, when it comes edge by edge */
    double value;         /* the last, as a share of the full scale */
    int32_t data;
    uint8_t reg[REGISTERS];
    uint8_t doing, calibrates; /* the command */
    uint8_t out[REGISTERS], at, length;
    uint8_t in, bits;           /* a byte that is coming in */
    uint8_t first;              /* of the two bytes of RREG and WREG, or 0 */
    uint8_t writing, place;     /* registers still to come, and where to */
    uint8_t wrote;              /* which registers this command has changed */
    uint8_t mixed;              /* results still to come that are neither old nor new */
    bool half, in_turn, result; /* SCLK is high; RDATAC; a result goes out */
    bool ready, raised;         /* DRDY is low; it has gone up before the next result */
    bool blurred;               /* the last result is such a one */
    bool asked;                 /* a command is over whose answer nobody has begun to read */
    uint8_t rests;              /* cycles between the last command and the next one, t11 */
    bool told, told_early, told_word, told_mixed, told_rate, told_gap, told_rests, told_fast, told_cs;
} chip;

static nh_time cycles(nh_part *p, const chip *c, double n) {
    double hertz = c->hertz > 0 ? c->hertz : nh_param(p, PARAM_CRYSTAL);
    return (nh_time)(n / hertz * (double)NH_S + 0.5);
}
/* Of the document's clock. */
static nh_time micros(nh_part *p, const chip *c, double us) {
    return cycles(p, c, us * 1e-6 * HERTZ);
}

static int rate(nh_part *p, chip *c) {
    for (int i = 0; i < 16; i++)
        if (speeds[i].code == c->reg[DRATE])
            return i;
    if (!c->told_rate)
        nh_fault(p, "%02x in DRATE is none of the 16 rates: nobody knows what it does", c->reg[DRATE]);
    c->told_rate = true;
    return 0;
}
static int stage(const chip *c) {
    int s = c->reg[ADCON] & 7;
    return s == 7 ? 6 : s;
}
static bool buffered(const chip *c) {
    return c->reg[STATUS] & BUFEN || c->reg[ADCON] >> 3 & 3;
}
static int positive(const chip *c) {
    int i = c->reg[MUX] >> 4;
    return i > 8 ? 8 : i;
}
static int negative(const chip *c) {
    int i = c->reg[MUX] & 15;
    return i > 8 ? 8 : i;
}
static uint32_t get24(const uint8_t *r) {
    return r[0] | (uint32_t)r[1] << 8 | (uint32_t)r[2] << 16;
}
static void put24(uint8_t *r, double v) {
    int32_t n = (int32_t)floor(v + 0.5);
    r[0] = (uint8_t)n, r[1] = (uint8_t)(n >> 8), r[2] = (uint8_t)(n >> 16);
}

/* Currents, typical ones of page 4 at gains of 1 and 64; between them a line over the stages, an estimate. */
static void feed(nh_part *p, const chip *c) {
    static const double sense[4] = {0, 0.5e-6, 2e-6, 10e-6};
    double test = c->doing == ASLEEP || c->doing == OFF ? 0 : sense[c->reg[ADCON] >> 3 & 3];
    for (int i = 0; i < 9; i++) {
        nh_tune(p, into[i], i == positive(c) ? test : 0);
        nh_tune(p, out_of[i], i == negative(c) ? test : 0);
    }
    double a, d;
    if (c->doing == OFF) {
        a = d = 2e-6;
    } else if (c->doing == ASLEEP) {
        a = 20e-6, d = 95e-6;
    } else {
        a = buffered(c) ? 13e-3 + 23e-3 * stage(c) / 6 : 7e-3 + 9e-3 * stage(c) / 6;
        d = 0.9e-3;
    }
    nh_load(p, PIN_AVDD, a);
    nh_load(p, PIN_DVDD, d);
}

/* D0 to D3 and the clock at D0. */
static void ports(nh_part *p, const chip *c) {
    int slower = c->reg[ADCON] >> 5 & 3;
    for (int i = 0; i < 4; i++) {
        bool output = !(c->reg[IO] >> (4 + i) & 1);
        if (i == 0 && output && slower && c->doing != OFF) {
            double hertz = c->hertz > 0 ? c->hertz : nh_param(p, PARAM_CRYSTAL);
            nh_pwm(p, PIN_D0, hertz / (1 << (slower - 1)), 0.5);
            continue;
        }
        nh_drive(p, ios[i], !output ? NH_Z : c->reg[IO] >> i & 1 ? NH_HIGH : NH_LOW);
    }
}

static void show_ready(nh_part *p, chip *c, bool ready) {
    c->ready = ready;
    nh_drive(p, PIN_DRDY, ready ? NH_LOW : NH_HIGH);
}

static void ask(nh_part *p, const chip *c) {
    nh_time early = cycles(p, c, 16);
    bool up = c->doing == RUNNING && c->ready && !c->raised && c->due != NH_NEVER && c->due > early;
    nh_wake_at(p, up ? c->due - early : c->due);
}

/* From here on until `after` there is nothing to read. */
static void begin(nh_part *p, chip *c, int doing, nh_time after) {
    c->doing = (uint8_t)doing;
    c->due = after == NH_NEVER ? NH_NEVER : nh_now(p) + after;
    c->raised = false;
    show_ready(p, c, false);
    feed(p, c);
    ask(p, c);
}

static void convert(nh_part *p, chip *c) {
    c->mixed = 0;
    begin(p, c, RUNNING, micros(p, c, speeds[rate(p, c)].settle));
}

static void calibrate(nh_part *p, chip *c, uint8_t what) {
    const speed *s = &speeds[rate(p, c)];
    int g = stage(c) < 4 ? stage(c) : 4;
    double us = what == SELFCAL    ? s->both[g]
                : what == SELFGCAL ? s->gain[g]
                : what == SYSGCAL  ? system_gain[s - speeds]
                                   : s->offset;
    c->calibrates = what;
    begin(p, c, CALIBRATING, micros(p, c, us));
}

/* The registers as after power-up. Only the pin sets the clock at D0 back. */
static void reset(nh_part *p, chip *c, bool all) {
    /* The four bits of its name the maker does not tell; 3 is an estimate. */
    static const uint8_t start[REGISTERS] = {0x30, 0x01, 0x20, 0xf0, 0xe0};
    uint8_t clock = c->reg[ADCON] & 0x60;
    memcpy(c->reg, start, sizeof start);
    put24(c->reg + FSC, speeds[0].ideal);
    if (!all)
        c->reg[ADCON] = clock;
    c->bits = c->first = c->writing = c->at = c->length = 0;
    c->half = c->in_turn = c->result = false;
    ports(p, c);
    calibrate(p, c, SELFCAL);
}

/* The inputs as a share of the full scale, before calibration. */
static double sample(nh_part *p, chip *c) {
    double plus = nh_volts(p, inputs[positive(c)]), minus = nh_volts(p, inputs[negative(c)]);
    double full = nh_volts(p, PIN_VREFP) - nh_volts(p, PIN_VREFN), supply = nh_volts(p, PIN_AVDD);
    double top = buffered(c) ? supply - 2 : supply + 0.1, bottom = buffered(c) ? 0 : -0.1;
    if (!c->told && (full < 0.5 || full > 2.6)) {
        c->told = true;
        nh_fault(p, "the reference has %.2f V, 0.5 V to 2.6 V are allowed", full);
    }
    if (!c->told && (fmax(plus, minus) > top + 1e-3 || fmin(plus, minus) < bottom - 1e-3)) {
        c->told = true;
        nh_fault(p, "the inputs are at %.3f V and %.3f V, %s the buffer they may be %.1f V to %.2f V", plus, minus,
                 buffered(c) ? "with" : "without", bottom, top);
    }
    return full < 0.05 ? 0 : (plus - minus) * (1 << stage(c)) / (2 * full);
}

static double corrected(nh_part *p, chip *c, double x) {
    const speed *s = &speeds[rate(p, c)];
    double offset = (int32_t)(get24(c->reg + OFC) << 8) / 256;
    return (x - offset / s->alpha) * get24(c->reg + FSC) / s->ideal;
}

static void finish(nh_part *p, chip *c) {
    const speed *s = &speeds[rate(p, c)];
    uint8_t what = c->calibrates;
    if (what == SELFCAL || what == SELFOCAL)
        put24(c->reg + OFC, 0);
    if (what == SELFCAL || what == SELFGCAL)
        put24(c->reg + FSC, s->ideal);
    if (what == SYSOCAL)
        put24(c->reg + OFC, fmax(-FULL - 1, fmin(FULL, sample(p, c) * s->alpha)));
    if (what == SYSGCAL) {
        double offset = (int32_t)(get24(c->reg + OFC) << 8) / 256, x = sample(p, c) - offset / s->alpha;
        if (x < 0.8 || x > 1)
            nh_fault(p, "for its gain the system has to give 80 %% to 100 %% of the full scale, not %.1f %%", x * 100);
        put24(c->reg + FSC, x > 0 ? fmin(2 * FULL + 1, s->ideal / x) : 2 * FULL + 1);
    }
    c->mixed = 0;
}

static uint8_t turned(const chip *c, uint8_t v) {
    if (!(c->reg[STATUS] & ORDER))
        return v;
    uint8_t t = 0;
    for (int i = 0; i < 8; i++)
        t |= (uint8_t)((v >> i & 1) << (7 - i));
    return t;
}

static void put_result(chip *c) {
    for (int i = 0; i < 3; i++)
        c->out[i] = turned(c, (uint8_t)(c->data >> (16 - 8 * i)));
    c->at = 0;
    c->length = 3;
    c->result = true;
}

static void wake(nh_part *p, void *state) {
    chip *c = state;
    if (nh_now(p) < c->due) {
        c->raised = true;
        show_ready(p, c, false);
        ask(p, c);
        return;
    }
    if (c->doing == STARTING) {
        convert(p, c);
        return;
    }
    if (c->doing == HELD) {
        c->doing = OFF;
        c->due = NH_NEVER;
        feed(p, c);
        ports(p, c);
        return;
    }
    if (nh_volts(p, PIN_AVDD) < SENSED) {
        c->due = nh_now(p) + NH_MS;
        ask(p, c);
        return;
    }
    if (c->doing == CALIBRATING) {
        finish(p, c);
        c->doing = RUNNING;
        feed(p, c);
    }
    double now = corrected(p, c, sample(p, c));
    c->value = c->mixed ? (c->value + now) / 2 : now;
    c->blurred = c->mixed;
    if (c->mixed)
        c->mixed--;
    c->data = (int32_t)fmax(-FULL - 1, fmin(FULL, floor(c->value * FULL + 0.5)));
    c->data = nh_converted_from(p, inputs[positive(c)], c->data, -(int32_t)FULL - 1, (int32_t)FULL);
    c->raised = false;
    if (c->in_turn && !c->bits)
        put_result(c);
    show_ready(p, c, true);
    c->due = nh_now(p) + cycles(p, c, HERTZ / speeds[rate(p, c)].hertz);
    ask(p, c);
}

static uint8_t read_register(nh_part *p, const chip *c, int i) {
    if (i == STATUS)
        return (uint8_t)(c->reg[STATUS] | !c->ready);
    if (i != IO)
        return c->reg[i];
    uint8_t v = c->reg[IO] & 0xf0;
    for (int k = 0; k < 4; k++)
        v |= (uint8_t)((c->reg[IO] >> (4 + k) & 1 ? nh_level(p, ios[k]) : c->reg[IO] >> k & 1) << k);
    return v;
}

static void write_register(chip *c, uint8_t v) {
    int i = c->place;
    c->place = (uint8_t)((i + 1) % REGISTERS);
    uint8_t old = c->reg[i];
    c->reg[i] = i == STATUS ? (uint8_t)(0x30 | (v & 0x0e)) : i == ADCON ? v & 0x7f : v;
    uint8_t differs = old ^ c->reg[i];
    if ((i == STATUS && differs & BUFEN) || (i == ADCON && differs & 7) || (i == DRATE && differs))
        c->wrote |= 2;
    if ((i == MUX && differs) || i >= OFC)
        c->wrote |= 1;
}

static void written(nh_part *p, chip *c) {
    c->told = c->told_rate = false;
    ports(p, c);
    feed(p, c);
    if (c->wrote & 2 && c->reg[STATUS] & ACAL)
        calibrate(p, c, SELFCAL);
    else if (c->wrote && c->doing == RUNNING)
        c->mixed = speeds[rate(p, c)].mixed;
    c->wrote = 0;
}

static void command(nh_part *p, chip *c, uint8_t v) {
    if (c->in_turn) {
        if (v == SDATAC)
            c->in_turn = false;
        else if (v == RESET)
            reset(p, c, false);
        return;
    }
    if (c->doing == CALIBRATING && v != WAKEUP && v != WAKEUP2 && !c->told_early) {
        c->told_early = true;
        nh_fault(p, "command %02x comes before the calibration is over: wait until DRDY goes low", v);
    }
    c->rests = v == SYNC ? 24 : v >> 4 == RREG || v >> 4 == WREG || v == RDATA ? 4 : 0;
    if (v >> 4 == RREG || v >> 4 == WREG) {
        c->first = v;
    } else if (v == WAKEUP || v == WAKEUP2) {
        if (c->doing == SYNCING) {
            convert(p, c);
        } else if (c->doing == ASLEEP) {
            c->mixed = 0;
            begin(p, c, RUNNING, micros(p, c, speeds[rate(p, c)].settle) + cycles(p, c, 256));
        }
    } else if (v == RDATA || v == RDATAC) {
        if (c->blurred && !c->told_mixed) {
            c->told_mixed = true;
            nh_note(p, "this result is a mix of before and after a change: SYNC and WAKEUP begin a clean one");
        }
        c->in_turn = v == RDATAC;
        put_result(c);
        c->asked = true;
    } else if (v >= SELFCAL && v <= SYSGCAL) {
        calibrate(p, c, v);
    } else if (v == SYNC || v == STANDBY) {
        begin(p, c, v == SYNC ? SYNCING : ASLEEP, NH_NEVER);
    } else if (v == RESET) {
        reset(p, c, false);
    } else if (v != SDATAC && !c->told_word) {
        c->told_word = true;
        nh_fault(p, "0x%02x is no command", v);
    }
}

/* A byte has come in, and meanwhile one has gone out. */
static void take(nh_part *p, chip *c, uint8_t v) {
    if (c->writing) {
        write_register(c, v);
        if (!--c->writing)
            written(p, c);
    } else if (c->first) {
        int place = c->first & 15, count = (v & 15) + 1;
        if (c->first >> 4 == WREG) {
            c->place = (uint8_t)(place % REGISTERS);
            c->writing = (uint8_t)count;
        } else {
            c->length = (uint8_t)(count > REGISTERS ? REGISTERS : count);
            for (int i = 0; i < c->length; i++)
                c->out[i] = turned(c, read_register(p, c, (place + i) % REGISTERS));
            c->at = 0;
            c->asked = true;
        }
        c->first = 0;
    } else if (!c->length || c->in_turn) {
        command(p, c, v);
    }
    if (c->length && c->at == c->length) {
        c->length = c->at = 0;
        if (c->result && c->ready) {
            show_ready(p, c, false);
            c->raised = true;
            ask(p, c);
        }
        c->result = false;
    }
}

static void quiet(nh_part *p, chip *c) {
    if (c->wrote)
        written(p, c);
    c->bits = c->first = c->writing = c->at = c->length = 0;
    c->half = c->result = c->asked = false;
}

/* The first edge of a byte comes so long after the last one of SCLK. True if it asks for an answer before t6 is over.
 * What comes then no document says; here it is the opposite of what is right, so that nobody takes it for a result. */
static bool begins(nh_part *p, chip *c, nh_time since) {
    bool early = c->asked && since < cycles(p, c, 49.5);
    if (early && !c->told_gap) {
        c->told_gap = true;
        nh_fault(
            p,
            "SCLK goes on %.2f us after the command, the answer is there after 50 cycles, %.2f us: what is read is "
            "wrong",
            (double)since / (double)NH_US, (double)cycles(p, c, 50) / (double)NH_US);
    }
    if (!c->length && !c->first && !c->writing && c->rests && since < cycles(p, c, c->rests - 0.5) && !c->told_rests) {
        c->told_rests = true;
        nh_fault(p, "a command comes %.2f us after the one before, which needs %d cycles, %.2f us",
                 (double)since / (double)NH_US, c->rests, (double)cycles(p, c, c->rests) / (double)NH_US);
    }
    c->asked = false;
    return early;
}

/* t1 and t2: a period of 4 cycles, and 200 ns for each half of it. */
static void hurries(nh_part *p, chip *c, nh_time period, nh_time half) {
    if (c->told_fast || (period >= cycles(p, c, 3.95) && half >= 195 * NH_NS))
        return;
    c->told_fast = true;
    double most = fmin(2.5e6, (double)NH_S / (double)cycles(p, c, 4));
    nh_fault(p, "SCLK has %.2f MHz, or a half of its period is too short: %.2f MHz are allowed with this clock",
             (double)NH_S / (double)period / 1e6, most / 1e6);
}

static void clock(nh_part *p, chip *c, bool high) {
    nh_time now = nh_now(p), since = now - c->last;
    c->last = now;
    if (high) {
        if (since > cycles(p, c, 32 * HERTZ / speeds[rate(p, c)].hertz))
            quiet(p, c);
        if (!c->bits) {
            bool early = begins(p, c, since);
            c->in = c->at < c->length ? c->out[c->at++] : 0;
            if (early)
                c->in = (uint8_t)~c->in;
        } else {
            hurries(p, c, now - c->up, since);
        }
        c->up = now;
        c->half = true;
        nh_drive(p, PIN_DOUT, !c->length ? NH_Z : c->in & 0x80 ? NH_HIGH : NH_LOW);
        return;
    }
    if (!c->half)
        return;
    c->half = false;
    hurries(p, c, NH_S, since);
    c->in = (uint8_t)(c->in << 1 | nh_level(p, PIN_DIN));
    if (++c->bits < 8)
        return;
    c->bits = 0;
    take(p, c, c->in);
    if (!c->length)
        nh_drive(p, PIN_DOUT, NH_Z);
}

static void clock_runs(nh_part *p, chip *c, double hertz) {
    c->hertz = hertz;
    if (hertz > 0 && (hertz < 0.1e6 || hertz > 10e6))
        nh_fault(p, "XTAL1 has %.3f MHz: 0.1 MHz to 10 MHz are allowed", hertz / 1e6);
    ports(p, c);
}

static bool pwm(nh_part *p, void *state, int pin, const nh_pulses *pulses) {
    if (pin != PIN_XTAL1)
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
    if (pin == PIN_XTAL1) {
        if (high)
            tick(p, c);
        return;
    }
    if (pin == PIN_RESET) {
        if (high)
            reset(p, c, true);
        else
            begin(p, c, SYNCING, NH_NEVER);
    } else if (!nh_level(p, PIN_RESET)) {
        return;
    } else if (pin == PIN_SYNC && !high) {
        begin(p, c, HELD, cycles(p, c, 20 * HERTZ / speeds[rate(p, c)].hertz));
    } else if (pin == PIN_SYNC) {
        if (c->doing == OFF) {
            begin(p, c, STARTING, c->hertz > 0 ? cycles(p, c, 8192) : 30 * NH_MS);
            ports(p, c);
        } else if (c->doing == HELD) {
            convert(p, c);
        }
    } else if (pin == PIN_CS) {
        nh_time since = nh_now(p) - c->last;
        if (high && c->last && since < cycles(p, c, 7.5) && !c->told_cs) {
            c->told_cs = true;
            nh_fault(p, "CS goes high %.2f us after the last edge of SCLK, 8 cycles are needed, %.2f us",
                     (double)since / (double)NH_US, (double)cycles(p, c, 8) / (double)NH_US);
        }
        quiet(p, c);
        if (high)
            nh_drive(p, PIN_DOUT, NH_Z);
    } else if (pin == PIN_SCLK && !nh_level(p, PIN_CS) && nh_level(p, PIN_SYNC)) {
        clock(p, c, high);
    }
}

/* As everywhere in the runtime the first edge of SCLK comes half a bit after the start and the last one with the end.
 */
static uint32_t spi(nh_part *p, void *state, int port, uint32_t in, int bits) {
    chip *c = state;
    if (!bits)
        nh_listen(p, port, &(nh_msg){.flags = NH_CPHA});
    if (!nh_level(p, PIN_RESET) || !nh_level(p, PIN_SYNC))
        return 0;
    if (bits) {
        nh_when w = nh_when_of(p, port);
        nh_time half = w.bit_ps / 2, since = w.from + half - c->last;
        if (since > cycles(p, c, 32 * HERTZ / speeds[rate(p, c)].hertz))
            quiet(p, c);
        begins(p, c, since);
        if (w.bit_ps)
            hurries(p, c, w.bit_ps, w.bit_ps / 2);
        c->last = w.until;
        take(p, c, (uint8_t)in);
    }
    if (c->in_turn && !c->told_word) {
        c->told_word = true;
        nh_fault(p, "RDATAC works here with wires that firmware moves, not through a port");
    }
    uint8_t out = c->at < c->length ? c->out[c->at++] : 0;
    if (c->asked)
        nh_answer_from(p, port, c->last + cycles(p, c, 49.5) - nh_when_of(p, port).bit_ps / 2, (uint8_t)~out);
    return out;
}

static void power(nh_part *p, void *state, bool on) {
    chip *c = state;
    memset(c, 0, sizeof *c);
    if (!on)
        return;
    c->due = NH_NEVER;
    reset(p, c, true);
    nh_drive(p, PIN_DOUT, NH_Z);
    nh_drive(p, PIN_XTAL2, NH_LOW);
    if (!nh_level(p, PIN_RESET))
        begin(p, c, SYNCING, NH_NEVER);
}

const nh_model ads1256 = {
    .name = "ads1256",
    .state_size = sizeof(chip),
    .power = power,
    .wake = wake,
    .edge = edge,
    .pwm = pwm,
    .spi = spi,
};
