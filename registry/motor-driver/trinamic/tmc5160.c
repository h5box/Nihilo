/* Trinamic TMC5160A, datasheet revision 1.13 of November 2019: a motion controller, the engine of tmc_smart.h, and
 * gate drivers for eight transistors outside.
 *
 * The clock is the inner one of 12 MHz. Not in here besides what tmc_smart.h names: a clock at CLK, the warmth of the
 * chip and its three thresholds, DcStep, the memory that can be written once, the calibration of the offsets, steps
 * and direction at the DIAG pins for a second driver, "chopper on" at DIAG1, and the second line of the wire, SWN. */
#include "tmc_abn.h"
#include "tmc_ramp.h"
#include "tmc_smart.h"
#include "tmc_spi.h"
#include "tmc_wire.h"

#define HERTZ 12e6
#define FULL_SCALE_VOLTS 0.325
#define IO_FALLING 2.2
#define IO_RISING 2.5
/* What the regulators and the pump need before the chip goes to work: an estimate. */
#define START_UP (100 * NH_US)
#define PUMP_BELOW_GATE 1.5
#define PUMP_LEAST 5.0
/* 1.56 V at 15 and 0.625 V at 6, for both sides. */
#define SHORT_VOLTS 0.104
#define SHORT_DELAY (750 * NH_NS)

enum {
    X_COMPARE = 0x05,
    OTP_PROG = 0x06,
    OTP_READ = 0x07,
    FACTORY_CONF = 0x08,
    SHORT_CONF = 0x09,
    DRV_CONF = 0x0a,
    GLOBAL_SCALER = 0x0b,
    OFFSET_READ = 0x0c,
    VDCMIN = 0x33,
    ENC_DEVIATION = 0x3d,
    DCCTRL = 0x6e,
    LOST_STEPS = 0x73,
};
enum { WAS_RESET = 1, DRIVER_ERROR = 2, PUMP_WEAK = 4 }; /* GSTAT */

typedef struct gate {
    uint8_t is;
    nh_time on_at; /* when the next transistor may close; NH_NEVER: it has, or none shall */
} gate;

typedef struct chip {
    engine e;
    ramp r;
    abn encoder;
    chain chain;
    wire w;
    gate gates[4];
    bool live, awake;
    nh_time awake_at;
    uint32_t node, compare, short_conf, drv_conf, scaler, deviation;
    int32_t counted; /* the position up to which the sine has gone along */
    uint8_t gstat, ifcnt;
    bool nao, enabled, deviates;
    flying flying;
    ignored ignored;
} chip;

static unsigned rests(nh_part *p, const chip *s) {
    return nh_level(p, PIN_DRV_ENN)                 ? DISABLED
           : !bits(s->e.chopconf, 0, 4)             ? NO_TOFF
           : s->e.c[0].shorted || s->e.c[1].shorted ? SHORTED
                                                    : WORKS;
}

typedef struct half {
    int up_high, down_high, up_low, down_low, keep;
} half;

static const half HALVES[4] = {
    {ELEM_HA1_UP_AMPS, ELEM_HA1_DOWN_CLOSED, ELEM_LA1_UP_AMPS, ELEM_LA1_DOWN_CLOSED, ELEM_CA1_KEPT_AMPS},
    {ELEM_HA2_UP_AMPS, ELEM_HA2_DOWN_CLOSED, ELEM_LA2_UP_AMPS, ELEM_LA2_DOWN_CLOSED, ELEM_CA2_KEPT_AMPS},
    {ELEM_HB1_UP_AMPS, ELEM_HB1_DOWN_CLOSED, ELEM_LB1_UP_AMPS, ELEM_LB1_DOWN_CLOSED, ELEM_CB1_KEPT_AMPS},
    {ELEM_HB2_UP_AMPS, ELEM_HB2_DOWN_CLOSED, ELEM_LB2_UP_AMPS, ELEM_LB2_DOWN_CLOSED, ELEM_CB2_KEPT_AMPS},
};

/* SD_MODE and SPI_MODE choose between three ways to talk to it. */
static bool steps_outside(nh_part *p) {
    return nh_level(p, PIN_SD_MODE);
}
static bool on_spi(nh_part *p) {
    return nh_level(p, PIN_SPI_MODE);
}
static bool on_wire(nh_part *p) {
    return !on_spi(p) && !steps_outside(p);
}
static bool on_its_own(nh_part *p) {
    return !on_spi(p) && steps_outside(p);
}

/* -------------------------------------------------------------------- gates */

static nh_time dead_time(const chip *s) {
    double fine = 100.0 * 32 / (32 - fmin(bits(s->drv_conf, 0, 5), 24));
    nh_time coarse = clocks(&s->e, bits(s->drv_conf, 8, 4));
    nh_time least = (nh_time)(fine * (double)NH_NS);
    return coarse > least ? coarse : least;
}

static void put(nh_part *p, const chopper *k, int i, uint8_t is) {
    chip *s = k->gates;
    int leg = (k->legs[0].out == PIN_BMA1 ? 0 : 2) + i;
    const half *h = &HALVES[leg];
    gate *g = &s->gates[leg];
    nh_tune(p, h->up_high, 0);
    nh_tune(p, h->up_low, 0);
    nh_tune(p, h->keep, 0);
    nh_tune(p, h->down_high, 1);
    nh_tune(p, h->down_low, 1);
    g->is = is;
    g->on_at = is == OFF ? NH_NEVER : nh_now(p) + dead_time(s);
}

/* The charge pump takes over the gate of an upper transistor that stays on: 100 uA are an estimate. */
static nh_time close_gates(nh_part *p, chip *s) {
    static const double HIGH_AMPS[4] = {0.15, 0.15, 0.3, 0.45}, LOW_AMPS[4] = {0.2, 0.2, 0.4, 0.6};
    uint32_t strength = bits(s->drv_conf, 18, 2);
    nh_time next = NH_NEVER;
    for (int i = 0; i < 4; i++) {
        gate *g = &s->gates[i];
        if (g->on_at > nh_now(p)) {
            next = earlier(next, g->on_at);
            continue;
        }
        bool high = g->is == HIGH;
        nh_tune(p, high ? HALVES[i].down_high : HALVES[i].down_low, 0);
        nh_tune(p, high ? HALVES[i].up_high : HALVES[i].up_low, high ? HIGH_AMPS[strength] : LOW_AMPS[strength]);
        nh_tune(p, HALVES[i].keep, high ? 1e-4 : 0);
        g->on_at = NH_NEVER;
    }
    return next;
}

static void choppers(chip *s, chopper out[2]) {
    static const uint16_t FILTERS[4] = {100, 1000, 2000, 3000};
    uint32_t conf = s->e.chopconf, how = s->short_conf;
    nh_time after = SHORT_DELAY * (how >> 18 & 1 ? 2 : 1) + FILTERS[bits(how, 16, 2)] * NH_NS;
    chopper a = {.legs = {{0, 0, PIN_BMA1}, {0, 0, PIN_BMA2}},
                 .supply = PIN_VS,
                 .sense = PIN_EP,
                 .high_volts = conf >> 30 & 1 ? 1e3 : bits(how, 8, 4) * SHORT_VOLTS,
                 .low_volts = conf >> 31 ? 1e3 : bits(how, 0, 4) * SHORT_VOLTS,
                 .looks_at = after,
                 .put = put,
                 .gates = s};
    chopper b = a;
    b.legs[0].out = PIN_BMB1;
    b.legs[1].out = PIN_BMB2;
    out[0] = a;
    out[1] = b;
}

/* On the resistor between the lower transistors and ground: only while the coil is driven one way or the other. */
static double measure(nh_part *p, const void *state, int which) {
    const chip *s = state;
    double volts =
        which ? nh_volts(p, PIN_SRBH) - nh_volts(p, PIN_SRBL) : nh_volts(p, PIN_SRAH) - nh_volts(p, PIN_SRAL);
    double full = FULL_SCALE_VOLTS * (s->scaler ? s->scaler : 256) / 256;
    return (s->e.c[which].is[0] == HIGH ? 1 : -1) * volts / full;
}

/* ------------------------------------------------------------- what it tells */

static bool stalls(nh_part *p, const chip *s) {
    uint32_t t = tstep(p, &s->e);
    return s->e.on && s->e.spreads && t <= s->e.tcoolthrs && t != 0xfffff &&
           !stall_guard(&s->e, nh_stimulus(p, STIM_LOAD));
}

static uint32_t status(nh_part *p, const chip *s) {
    uint32_t value = 0;
    engine_read(p, &s->e, DRV_STATUS, &value);
    if (s->e.spreads)
        value |= stall_guard(&s->e, nh_stimulus(p, STIM_LOAD));
    return value | (uint32_t)stalls(p, s) << 24;
}

static uint32_t ramp_flags(nh_part *p, const chip *s) {
    return ramp_stat(&s->r) | (uint32_t)stalls(p, s) << 13;
}

static void show(nh_part *p, const chip *s) {
    uint32_t how = s->e.gconf;
    bool zero, one;
    if (steps_outside(p)) {
        bool stall = stalls(p, s), fails = s->gstat & (DRIVER_ERROR | PUMP_WEAK);
        zero = (fails && how >> 5 & 1) || (stall && how >> 7 & 1);
        one = (stall && how >> 8 & 1) || (!place(p, &s->e) && how >> 9 & 1);
    } else {
        zero = ramp_flags(p, s) & 0xf0 || s->encoder.n_event || s->deviates;
        one = ramp_position(&s->r) == (int32_t)s->compare;
    }
    nh_drive(p, PIN_DIAG0_SWN, how >> 12 & 1 ? (zero ? NH_HIGH : NH_LOW) : zero ? NH_LOW : NH_Z);
    if (on_wire(p))
        nh_drive(p, PIN_SDO_CFG0, s->nao ? NH_HIGH : NH_LOW);
    else
        nh_drive(p, PIN_DIAG1_SWP, how >> 13 & 1 ? (one ? NH_HIGH : NH_LOW) : one ? NH_LOW : NH_Z);
}

/* ----------------------------------------------------------------- the ramp */

/* The sine goes as far as the position went, in steps of the chosen size. */
static void follow(nh_part *p, chip *s) {
    int32_t at = ramp_position(&s->r), moved = (int32_t)((uint32_t)at - (uint32_t)s->counted);
    double speed = fabs(s->r.v);
    int size = step_size(&s->e), first = size / 2, way = s->e.gconf & SHAFT ? -size : size;
    if (!moved)
        return;
    s->counted = at;
    int from = (s->e.to - first + 1024) / size * size;
    s->e.to = (from + (moved % 1024) * way + first + 1024 * 1024) & 1023;
    s->e.from = s->e.to - (moved > 0 ? way : -way);
    s->e.size = size;
    /* Half a microstep before a number the position is rounded to it. */
    double since = speed > 0 ? (0.5 - (moved > 0 ? at - s->r.x : s->r.x - at)) / speed : 0;
    s->e.stepped = nh_now(p) - (nh_time)(fmin(fmax(since, 0), 1) * (double)NH_S);
    s->e.period =
        speed > 0 && 1 / speed < (double)stands_after(&s->e) / (double)NH_S ? (nh_time)((double)NH_S / speed) : 0;
}

static void check_deviation(chip *s) {
    double off = (double)(int32_t)abn_shown(&s->encoder) - ramp_position(&s->r);
    s->deviates |= s->deviation && fabs(off) > s->deviation;
}

/* Brings the ramp and what hangs on it to now. */
static void move(nh_part *p, chip *s) {
    if (steps_outside(p)) {
        s->r.at = nh_now(p);
        return;
    }
    ramp_advance(&s->r, nh_now(p));
    follow(p, s);
    if (s->r.sw_mode & SG_STOP && s->r.v != 0 && stalls(p, s)) {
        s->r.stat |= EVENT_SG;
        ramp_advance(&s->r, nh_now(p));
        s->r.v = 0;
        s->r.waits = nh_now(p) + ramp_reg(&s->r, TZEROWAIT) * s->r.zero_unit;
    }
    check_deviation(s);
}

/* The position at which DIAG1 shows itself is not to be missed, nor the warning about the encoder. */
static nh_time ramp_looks(const chip *s) {
    double speed = fmax(fabs(s->r.v), ramp_speed(&s->r, VMAX)), way = fabs((double)(int32_t)s->compare - s->r.x) - 0.5;
    nh_time next = ramp_wakes(&s->r);
    if (s->r.v == 0)
        return next;
    if (s->deviation)
        next = earlier(next, s->r.at + 100 * NH_US);
    double seconds = fmax(way > 0 ? way : way + 1, 0.01) / fmax(speed, 1);
    return earlier(next, s->r.at + (nh_time)(seconds * (double)NH_S) + 1);
}

static void switches(nh_part *p, chip *s) {
    if (ramp_switches(&s->r, nh_level(p, PIN_REFL_STEP), nh_level(p, PIN_REFR_DIR)) && s->r.sw_mode >> 9 & 1)
        s->encoder.latch = abn_shown(&s->encoder);
}

/* ----------------------------------------------------------------- registers */

static uint32_t read_register(nh_part *p, const chip *s, uint8_t reg) {
    uint32_t value = 0;
    if (reg == DRV_STATUS)
        return status(p, s);
    if (reg >= RAMPMODE && reg <= XTARGET) {
        if (reg == VACTUAL)
            return (uint32_t)ramp_shown_speed(&s->r) & 0xffffff;
        if (reg == XACTUAL)
            return (uint32_t)ramp_position(&s->r);
        if (reg == RAMPMODE || reg == XTARGET)
            return ramp_reg(&s->r, reg);
    } else if (abn_read(&s->encoder, reg, &value)) {
        if (reg != ENC_CONST)
            return value | (uint32_t)(reg == ENC_STATUS && s->deviates) << 1;
    } else if (engine_read(p, &s->e, reg, &value)) {
        /* Only these of the engine's can be read; the others are for writing. */
        if (reg == GCONF || reg == TSTEP || reg == MSCNT || reg == MSCURACT || reg == CHOPCONF || reg == PWM_AUTO)
            return value;
    }
    switch (reg) {
    case GSTAT:
        return s->gstat;
    case IFCNT:
        return s->ifcnt;
    case IOIN:
        return 0x30u << 24 | (uint32_t)nh_level(p, PIN_SD_MODE) << 6 | (uint32_t)nh_level(p, PIN_ENCN_DCO_CFG6) << 5 |
               (uint32_t)nh_level(p, PIN_DRV_ENN) << 4 | (uint32_t)nh_level(p, PIN_ENCA_DCIN_CFG5) << 3 |
               (uint32_t)nh_level(p, PIN_ENCB_DCEN_CFG4) << 2 | (uint32_t)nh_level(p, PIN_REFR_DIR) << 1 |
               nh_level(p, PIN_REFL_STEP);
    case FACTORY_CONF:
    case OTP_READ:
    case OFFSET_READ:
    case LOST_STEPS:
        return 0;
    case SW_MODE:
        return s->r.sw_mode;
    case RAMP_STAT:
        return ramp_flags(p, s);
    case XLATCH:
        return s->r.latch;
    case PWM_SCALE:
        return ((uint32_t)lround(s->e.automatic) & 0x1ff) << 16 |
               (uint32_t)lround(fmin(fmax(feed(p, &s->e) + s->e.automatic, 0), 255));
    default:
        nh_note(p, "register 0x%02x cannot be read", reg);
        return 0;
    }
}

static void write_register(nh_part *p, chip *s, uint8_t reg, uint32_t value) {
    if (reg == XTARGET && s->e.gconf & DIRECT_MODE) {
        engine_write(p, &s->e, DIRECT, value);
        return;
    }
    if (reg >= RAMPMODE && reg <= XTARGET) {
        ramp_write(p, &s->r, reg, value);
        if (reg == XACTUAL)
            s->counted = (int32_t)value;
        return;
    }
    if (engine_write(p, &s->e, reg, value) || abn_write(&s->encoder, reg, value)) {
        if (reg == ENC_STATUS && value & 2)
            s->deviates = false;
        return;
    }
    switch (reg) {
    case GSTAT:
        s->gstat &= ~(uint8_t)value;
        break;
    case NODECONF:
        s->node = value & 0xfff;
        s->w.wait = 8 * (int)(bits(value, 8, 4) | 1);
        break;
    case IOIN:
        s->nao = value & 1;
        break;
    case X_COMPARE:
        s->compare = value;
        break;
    case FACTORY_CONF:
        nh_note(p, "FACTORY_CONF changes the clock: this model keeps its 12 MHz");
        break;
    case SHORT_CONF:
        s->short_conf = value & 0x70f0f;
        if (bits(value, 0, 4) < 4 || bits(value, 8, 4) < 2)
            nh_fault(p, "SHORT_CONF 0x%x: S2VS_LEVEL begins at 4 and S2G_LEVEL at 2", value);
        break;
    case DRV_CONF:
        s->drv_conf = value & 0x3f0f1f;
        break;
    case GLOBAL_SCALER:
        s->scaler = value & 0xff;
        if (s->scaler && s->scaler < 32)
            nh_fault(p, "GLOBALSCALER is %u: 1 to 31 are not allowed", s->scaler);
        break;
    case VDCMIN:
    case DCCTRL:
        if (value)
            nh_fault(p, "register 0x%02x is for DcStep, which this model does not have", reg);
        break;
    case SW_MODE:
        s->r.sw_mode = value & 0xfff;
        switches(p, s);
        break;
    case RAMP_STAT:
        s->r.stat &= ~value;
        break;
    case ENC_DEVIATION:
        s->deviation = value & 0xfffff;
        break;
    default:
        nh_fault(p, "register 0x%02x cannot be written, or this model does not know it", reg);
        break;
    }
}

static uint32_t wire_read(nh_part *p, void *state, uint8_t reg) {
    return read_register(p, state, reg);
}
static void wire_write(nh_part *p, void *state, uint8_t reg, uint32_t value) {
    chip *s = state;
    s->ifcnt++;
    write_register(p, s, reg, value);
}

static uint32_t chain_read(nh_part *p, void *state, uint8_t reg) {
    return read_register(p, state, reg);
}
static void chain_write(nh_part *p, void *state, uint8_t reg, uint32_t value) {
    write_register(p, state, reg, value);
}
static uint8_t chain_flags(nh_part *p, void *state) {
    const chip *s = state;
    uint32_t now = status(p, s), moves = steps_outside(p) ? 0 : ramp_flags(p, s);
    return (uint8_t)((moves & 3) << 6 | (moves >> 8 & 3) << 4 | (now >> 31) << 3 | (now >> 24 & 1) << 2 |
                     (s->gstat & 3));
}
static uint32_t spi(nh_part *p, void *state, int port, uint32_t in, int count) {
    chip *s = state;
    (void)port;
    return s->awake && on_spi(p) ? chain_bits(&s->chain, in, count) : 1;
}

/* With both modes set for it, the pins stand for some of the registers; chapter 24. */
static void read_straps(nh_part *p, chip *s) {
    bool stealth = nh_level(p, PIN_ENCA_DCIN_CFG5);
    uint32_t current = (uint32_t)nh_level(p, PIN_ENCB_DCEN_CFG4) << 2 | (uint32_t)nh_level(p, PIN_CSN_CFG3) << 1 |
                       nh_level(p, PIN_SCK_CFG2);
    uint32_t run = current == 7 ? 31 : 16 + 2 * current;
    uint32_t mres = 5 - ((uint32_t)nh_level(p, PIN_SDI_CFG1) << 1 | nh_level(p, PIN_SDO_CFG0));
    s->e.gconf = 8 | (stealth ? EN_PWM_MODE : 0);
    s->e.currents = 1 << 16 | run << 8 | (nh_level(p, PIN_ENCN_DCO_CFG6) ? run / 2 : run);
    s->e.chopconf = 0x10410153 | mres << 24;
}

/* ----------------------------------------------------------------- operation */

static void lie_down(nh_part *p, chip *s) {
    chopper k[2];
    choppers(s, k);
    for (int i = 0; i < 4; i++)
        put(p, &k[i / 2], i % 2, OFF);
    release(p, &s->e, k);
    s->live = s->awake = false;
    nh_tune(p, ELEM_ON_VOLTS, 0);
    nh_tune(p, ELEM_PUMP_VOLTS, 0);
    flying_end(p, &s->flying, ELEM_LIFT_VOLTS);
    nh_load(p, PIN_VS, 0);
    nh_load(p, PIN_VSA, 0);
    nh_load(p, PIN_VCC, 0);
    nh_drive(p, PIN_SDO_CFG0, NH_Z);
    nh_drive(p, PIN_DIAG0_SWN, NH_LOW);
    nh_drive(p, PIN_DIAG1_SWP, NH_Z);
}

/* Everything but the regulators begins once VCC_IO is there. */
static void reset(nh_part *p, chip *s) {
    *s = (chip){.live = true, .awake_at = nh_now(p) + START_UP, .gstat = WAS_RESET};
    engine_reset(p, &s->e, HERTZ);
    ramp_reset(&s->r, nh_now(p), HERTZ);
    lie_down(p, s);
    s->live = true;
    s->e.cosine = 1;
    s->e.cool_spreads = true;
    s->e.low = 0;
    s->e.chopconf = 0x10410150;
    s->e.pwmconf = 0xc40c001e;
    s->e.offset = 0x1e;
    s->short_conf = 1 << 16 | 6 << 8 | 6;
    s->drv_conf = 2 << 18 | 4 << 8;
    s->nao = true;
    s->w.wait = 8;
    s->encoder.factor = 0x10000;
    s->encoder.ab = (uint8_t)(nh_level(p, PIN_ENCB_DCEN_CFG4) << 1 | nh_level(p, PIN_ENCA_DCIN_CFG5));
    s->chain.rests = clocks(&s->e, 2) + 10 * NH_NS;
    s->chain.period = 250 * NH_NS;
    nh_tune(p, ELEM_ON_VOLTS, 1);
    flying_begin(p, &s->flying, ELEM_LIFT_VOLTS);
    /* 18 mA in all with the drivers off, 15 of them from VSA, and of those 10 by way of 5VOUT and VCC. */
    nh_load(p, PIN_VS, 3e-3);
    nh_load(p, PIN_VSA, 5e-3);
    nh_load(p, PIN_VCC, 10e-3);
    nh_load(p, PIN_VCC_IO, 15e-6);
}

static void go_on(nh_part *p, chip *s) {
    nh_time now = nh_now(p), next = now + 100 * NH_US;
    bool supplied = nh_volts(p, PIN_VCC_IO) > (s->live ? IO_FALLING : IO_RISING);
    if (s->live && !supplied)
        lie_down(p, s);
    else if (!s->live && supplied)
        reset(p, s);
    if (!s->live) {
        nh_wake_at(p, next);
        return;
    }
    next = earlier(next, flying_look(p, &s->flying, ELEM_LIFT_VOLTS, PIN_CPO, "CPI and CPO"));
    nh_tune(p, ELEM_PUMP_VOLTS, s->flying.good ? fmax(nh_volts(p, PIN_12VOUT) - PUMP_BELOW_GATE, 0) : 0);
    bool ready = nh_volts(p, PIN_5VOUT) > 3.5 && nh_volts(p, PIN_VCC) > 3.5;
    if (!s->awake && (now < s->awake_at || !ready)) {
        nh_wake_at(p, now < s->awake_at ? earlier(next, s->awake_at) : next);
        return;
    }
    s->awake = true;
    move(p, s);
    if (on_its_own(p))
        read_straps(p, s);
    /* While the pump is still filling its capacitor for the first time nobody is told. */
    bool weak = nh_volts(p, PIN_VCP) - nh_volts(p, PIN_VS) < PUMP_LEAST;
    if (weak && (s->enabled || (s->flying.at == FLYING_DONE && !s->flying.good)))
        s->gstat |= PUMP_WEAK;
    s->enabled = !weak && !nh_level(p, PIN_DRV_ENN);
    chopper k[2];
    choppers(s, k);
    if (on_wire(p))
        next = earlier(next, wire_step(p, &s->w, PIN_DIAG1_SWP, PORT_WIRE, s));
    next = earlier(next, chop(p, &s->e, k, s, s->enabled));
    next = earlier(next, close_gates(p, s));
    if (!steps_outside(p))
        next = earlier(next, ramp_looks(s));
    if (s->e.c[0].shorted || s->e.c[1].shorted)
        s->gstat |= DRIVER_ERROR;
    show(p, s);
    next = earlier(next, steps_outside(p) ? ignored_steps(p, &s->ignored, WHY)
                                          : ignored_ask(p, &s->ignored, s->r.v != 0, rests(p, s), WHY));
    nh_wake_at(p, next > now ? next : now + 1);
}

/* ----------------------------------------------------------------- callbacks */

static void power(nh_part *p, void *state, bool on) {
    static const int DOWN[] = {PIN_SPI_MODE, PIN_ENCB_DCEN_CFG4, PIN_ENCA_DCIN_CFG5};
    chip *s = state;
    if (!on) {
        s->live = s->awake = false;
        return;
    }
    for (unsigned i = 0; i < sizeof DOWN / sizeof *DOWN; i++)
        nh_pull(p, DOWN[i], NH_LOW);
    *s = (chip){0};
    engine_reset(p, &s->e, HERTZ);
    ramp_reset(&s->r, nh_now(p), HERTZ);
    nh_listen(p, PORT_SPI, &(nh_msg){.bits = 1, .flags = NH_CPHA | NH_CPOL});
    lie_down(p, s);
    go_on(p, s);
}

static void wake(nh_part *p, void *state) {
    go_on(p, state);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    chip *s = state;
    if (!s->awake)
        return;
    bool outside = steps_outside(p);
    move(p, s);
    if (on_spi(p) && pin == PIN_CSN_CFG3)
        chain_select(p, &s->chain, PIN_SDO_CFG0, s, high);
    else if (on_spi(p) && pin == PIN_SCK_CFG2)
        chain_clock(p, &s->chain, PIN_SDI_CFG1, PIN_SDO_CFG0, high);
    if (pin == PIN_SCK_CFG2 || pin == PIN_SDI_CFG1 || (pin == PIN_CSN_CFG3 && !high))
        return;
    if (on_wire(p) && pin == PIN_DIAG1_SWP) {
        /* The address goes up by one if NAI is high. */
        s->w.address = (int)((s->node & 0xff) + nh_level(p, PIN_SDI_CFG1));
        wire_edge(p, &s->w, high);
    }
    if (!outside && (pin == PIN_REFL_STEP || pin == PIN_REFR_DIR))
        switches(p, s);
    if (!outside && (pin == PIN_ENCA_DCIN_CFG5 || pin == PIN_ENCB_DCEN_CFG4 || pin == PIN_ENCN_DCO_CFG6) &&
        abn_edge(&s->encoder, nh_level(p, PIN_ENCA_DCIN_CFG5), nh_level(p, PIN_ENCB_DCEN_CFG4),
                 nh_level(p, PIN_ENCN_DCO_CFG6)) &&
        s->encoder.mode >> 9 & 1)
        s->r.latch = (uint32_t)ramp_position(&s->r);
    bool halted = s->e.gconf >> 15 & 1 && nh_level(p, PIN_ENCA_DCIN_CFG5);
    if (outside && on_spi(p) && pin == PIN_ENCB_DCEN_CFG4 && high)
        nh_fault(p, "DCEN is high, which asks for DcStep: this model does not have it");
    if (outside && pin == PIN_REFL_STEP && (high || s->e.chopconf >> 29 & 1) && !halted) {
        ignored_step(p, &s->ignored, rests(p, s));
        step(p, &s->e, nh_level(p, PIN_REFR_DIR) == !!(s->e.gconf & SHAFT));
    }
    go_on(p, s);
}

static void stimulus(nh_part *p, void *state, int index, double value) {
    (void)index, (void)value;
    go_on(p, state);
}

const nh_model tmc5160 = {
    .name = "tmc5160",
    .state_size = sizeof(chip),
    .power = power,
    .wake = wake,
    .edge = edge,
    .stimulus = stimulus,
    .spi = spi,
};
