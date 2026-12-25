/* Analog Devices (Trinamic) TMC2240, datasheet revision 0 of February 2022, which is marked preliminary.
 *
 * The clock is the inner one of 12.5 MHz. Not in here besides what tmc_smart.h names: a clock at CLK, the warmth of
 * the chip's own losses, so that ADC_TEMP shows the ambient temperature and nothing ever overheats, the rate of the
 * edges, "chopper on" at DIAG1, SG4_IND, a charge pump that fails while the chip runs. */
#include "tmc_abn.h"
#include "tmc_smart.h"
#include "tmc_spi.h"
#include "tmc_wire.h"

#define HERTZ 12.5e6
#define PUMP_VOLTS 2.7
#define IO_FALLING 1.5
#define IO_RISING 1.6
#define WAKE_UP (2500 * NH_US)
#define PULSE_FILTER (30 * NH_US)
#define BLANKING (1500 * NH_NS)
/* 36 V at VS are 1.125 V at the converter, which has 1.25 V for 4096: so 0xf25 is 37.9 V, "38 V" in the text. */
#define AIN_VOLTS (1.25 / 4096)
#define VS_SHARE (1.125 / 36)

enum {
    DRV_CONF = 0x0a,
    GLOBAL_SCALER = 0x0b,
    ADC_VSUPPLY_AIN = 0x50,
    ADC_TEMP = 0x51,
    OTW_OV_VTH = 0x52,
    SG4_THRS = 0x74,
    SG4_RESULT = 0x75,
    SG4_IND = 0x76,
};
enum { WAS_RESET = 1, DRIVER_ERROR = 2, PUMP_WEAK = 4, REGISTERS_RESET = 8 }; /* GSTAT */

/* Of a lower transistor by the range of the current: typical, and the most. */
static const double TYPICAL_OHMS[4] = {0.28, 0.15, 0.11, 0.11};
static const double MOST_OHMS[4] = {0.54, 0.28, 0.2, 0.2};
static const double AMPS_KOHMS[4] = {11.75, 24, 36, 36};
static const double MOST_AMPS[4] = {1.67, 3.33, 5, 5};

typedef struct chip {
    engine e;
    wire w;
    bool live, wide_awake;
    nh_time awake_at;  /* when the start is over */
    nh_time low_since; /* of SLEEPN, or NH_NEVER */
    uint32_t node, drv_conf, scaler, thresholds, sg4;
    uint8_t gstat, ifcnt;
    bool nao;

    abn encoder;
    chain chain;
    flying flying;
    ignored ignored;
} chip;

static unsigned rests(nh_part *p, const chip *s) {
    return !nh_level(p, PIN_SLEEPN)                 ? SLEEPS
           : nh_level(p, PIN_DRV_ENN)               ? DISABLED
           : s->live && !bits(s->e.chopconf, 0, 4)  ? NO_TOFF
           : s->e.c[0].shorted || s->e.c[1].shorted ? SHORTED
                                                    : WORKS;
}

static double reference_kohms(nh_part *p) {
    return nh_volts(p, PIN_IREF) / fmax(-nh_amps(p, ELEMENT_IREF), 1e-9) / 1000;
}

/* A piece that is so far from typical in one range is as far from it in the others. */
static double low_ohms(nh_part *p, int range) {
    double far = (nh_param(p, PARAM_LOW_OHMS) - TYPICAL_OHMS[0]) / (MOST_OHMS[0] - TYPICAL_OHMS[0]);
    return fmax(TYPICAL_OHMS[range] + far * (MOST_OHMS[range] - TYPICAL_OHMS[range]), 0.01);
}

static double full_amps(nh_part *p, const chip *s) {
    return AMPS_KOHMS[s->drv_conf & 3] / fmax(reference_kohms(p), 0.1) * (s->scaler ? s->scaler : 256) / 256;
}

static void choppers(nh_part *p, const chip *s, chopper out[2]) {
    int range = (int)(s->drv_conf & 3);
    uint32_t conf = s->e.chopconf;
    chopper a = {.legs = {{ELEM_HA1_CLOSED, ELEM_LA1_CLOSED, PIN_OUT1A}, {ELEM_HA2_CLOSED, ELEM_LA2_CLOSED, PIN_OUT2A}},
                 .supply = PIN_VS,
                 .sense = PIN_EP,
                 .high_volts = conf >> 30 & 1 ? 1e3 : MOST_AMPS[range] * nh_param(p, PARAM_HIGH_OHMS),
                 .low_volts = conf >> 31 ? 1e3 : MOST_AMPS[range] * low_ohms(p, range),
                 .looks_at = BLANKING};
    chopper b = a;
    b.legs[0] = (leg){ELEM_HB1_CLOSED, ELEM_LB1_CLOSED, PIN_OUT1B};
    b.legs[1] = (leg){ELEM_HB2_CLOSED, ELEM_LB2_CLOSED, PIN_OUT2B};
    out[0] = a;
    out[1] = b;
}

static double measure(nh_part *p, const void *state, int which) {
    const chip *s = state;
    chopper k[2];
    choppers(p, s, k);
    const coil *c = &s->e.c[which];
    return (c->is[0] == HIGH ? 1 : -1) * coil_amps(p, &k[which], c, low_ohms(p, s->drv_conf & 3)) / full_amps(p, s);
}

/* ------------------------------------------------------------- what it tells */

/* The line of StallGuard4 is the one of the TMC2209. */
static uint32_t load_seen(nh_part *p, const chip *s) {
    double load = nh_stimulus(p, STIM_LOAD);
    return s->e.spreads ? stall_guard(&s->e, load) : (uint32_t)(400 - 300 * load) & ~1u;
}

static bool stalls(nh_part *p, const chip *s) {
    uint32_t t = tstep(p, &s->e);
    if (!s->e.on || t > s->e.tcoolthrs || t == 0xfffff)
        return false;
    return s->e.spreads ? load_seen(p, s) == 0 : load_seen(p, s) <= 2 * (s->sg4 & 0xff);
}

static uint32_t supply_seen(nh_part *p) {
    return (uint32_t)fmin(nh_volts(p, PIN_VS) * VS_SHARE / AIN_VOLTS, 0x1fff);
}

static uint32_t warmth_seen(nh_part *p) {
    return (uint32_t)lround(7.7 * nh_ambient(p) + 2038);
}

static uint32_t status(nh_part *p, const chip *s) {
    uint32_t value = 0;
    engine_read(p, &s->e, DRV_STATUS, &value);
    return value | (uint32_t)(warmth_seen(p) >= s->thresholds >> 16) << 26 | (uint32_t)stalls(p, s) << 24 |
           load_seen(p, s);
}

static void show(nh_part *p, const chip *s) {
    uint32_t how = s->e.gconf, now = status(p, s);
    bool shorts = s->e.c[0].shorted || s->e.c[1].shorted, stall = now >> 24 & 1;
    bool zero = ((shorts || s->gstat & PUMP_WEAK) && how >> 5 & 1) || (now >> 26 & 1 && how >> 6 & 1) ||
                (stall && how >> 7 & 1);
    bool one = (stall && how >> 8 & 1) || (!place(p, &s->e) && how >> 9 & 1);
    nh_drive(p, PIN_DIAG0, how >> 12 & 1 ? (zero ? NH_HIGH : NH_LOW) : zero ? NH_LOW : NH_Z);
    if (nh_level(p, PIN_UART_EN))
        nh_drive(p, PIN_SDO_NAO, s->nao ? NH_HIGH : NH_LOW);
    else
        nh_drive(p, PIN_DIAG1_SW, how >> 13 & 1 ? (one ? NH_HIGH : NH_LOW) : one ? NH_LOW : NH_Z);
    nh_drive(p, PIN_OV, supply_seen(p) >= (s->thresholds & 0x1fff) ? NH_Z : NH_LOW);
}

/* ----------------------------------------------------------------- registers */

static uint32_t read_register(nh_part *p, const chip *s, uint8_t reg) {
    uint32_t value = 0;
    if (reg == DRV_STATUS)
        return status(p, s);
    if (engine_read(p, &s->e, reg, &value) || abn_read(&s->encoder, reg, &value))
        return value;
    switch (reg) {
    case GSTAT:
        return s->gstat;
    case IFCNT:
        return s->ifcnt;
    case NODECONF:
        return s->node;
    case IOIN:
        return 0x40u << 24 | (uint32_t)(nh_amps(p, ELEMENT_IREF) < -10e-6) << 13 | (uint32_t)s->nao << 12 |
               (uint32_t)nh_level(p, PIN_UART_EN) << 6 | (uint32_t)nh_level(p, PIN_ENCN) << 5 |
               (uint32_t)nh_level(p, PIN_DRV_ENN) << 4 | (uint32_t)nh_level(p, PIN_ENCA) << 3 |
               (uint32_t)nh_level(p, PIN_ENCB) << 2 | (uint32_t)nh_level(p, PIN_DIR) << 1 | nh_level(p, PIN_STEP);
    case DRV_CONF:
        return s->drv_conf;
    case GLOBAL_SCALER:
        return s->scaler;
    case ADC_VSUPPLY_AIN:
        return (uint32_t)fmin(fmax(nh_volts(p, PIN_AIN), 0) / AIN_VOLTS, 0x1fff) << 16 | supply_seen(p);
    case ADC_TEMP:
        return warmth_seen(p);
    case OTW_OV_VTH:
        return s->thresholds;
    case PWM_SCALE:
        /* The sum has two more bits than the automatic part. */
        return ((uint32_t)lround(s->e.automatic) & 0x1ff) << 16 |
               (uint32_t)lround(4 * fmin(fmax(feed(p, &s->e) + s->e.automatic, 0), 255));
    case SG4_THRS:
        return s->sg4;
    case SG4_RESULT:
        return s->e.spreads ? 0 : load_seen(p, s);
    default:
        nh_note(p, "register 0x%02x does not exist, or this model does not know it", reg);
        return 0;
    }
}

static void write_register(nh_part *p, chip *s, uint8_t reg, uint32_t value) {
    if (engine_write(p, &s->e, reg, value) || abn_write(&s->encoder, reg, value))
        return;
    switch (reg) {
    case GSTAT:
        s->gstat &= ~(uint8_t)value;
        break;
    case NODECONF:
        s->node = value & 0xfff;
        s->w.wait = 8 * (int)(bits(value, 8, 4) | 1);
        break;
    case IOIN:
        s->nao = value >> 12 & 1;
        break;
    case DRV_CONF: {
        static const int RON[4] = {ELEM_LA1_RON, ELEM_LA2_RON, ELEM_LB1_RON, ELEM_LB2_RON};
        s->drv_conf = value & 0x33;
        for (int i = 0; i < 4; i++)
            nh_tune(p, RON[i], low_ohms(p, value & 3));
        break;
    }
    case GLOBAL_SCALER:
        s->scaler = value & 0xff;
        if (s->scaler && s->scaler < 32)
            nh_fault(p, "GLOBALSCALER is %u: 1 to 31 are not allowed", s->scaler);
        break;
    case OTW_OV_VTH:
        s->thresholds = value & 0x1fff1fff;
        break;
    case SG4_THRS:
        s->sg4 = value & 0x3ff;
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

static void address(nh_part *p, chip *s) {
    s->w.address = (int)((s->node & 0xff) + (unsigned)(nh_level(p, PIN_CSN_AD2) << 2) +
                         (unsigned)(nh_level(p, PIN_SCK_AD1) << 1) + nh_level(p, PIN_SDI_AD0));
}

/* ----------------------------------------------------------------------- SPI */

static uint32_t chain_read(nh_part *p, void *state, uint8_t reg) {
    return read_register(p, state, reg);
}
static void chain_write(nh_part *p, void *state, uint8_t reg, uint32_t value) {
    write_register(p, state, reg, value);
}
static uint8_t chain_flags(nh_part *p, void *state) {
    const chip *s = state;
    uint32_t now = status(p, s);
    return (uint8_t)((now >> 31) << 3 | (now >> 24 & 1) << 2 | (s->gstat & 3));
}
static uint32_t spi(nh_part *p, void *state, int port, uint32_t in, int count) {
    chip *s = state;
    (void)p, (void)port;
    return s->live ? chain_bits(&s->chain, in, count) : 1;
}

/* ----------------------------------------------------------------- operation */

static void reset(nh_part *p, chip *s) {
    chopper k[2];
    *s = (chip){
        .live = true, .awake_at = nh_now(p) + WAKE_UP, .low_since = s->low_since, .gstat = WAS_RESET | REGISTERS_RESET};
    engine_reset(p, &s->e, HERTZ);
    s->e.currents = 4u << 24 | 1 << 16 | 31 << 8 | 8;
    s->e.chopconf = 0x10410150;
    s->e.pwmconf = 0xc40c001d;
    s->e.offset = 0x1d;
    s->thresholds = 0xb920f25;
    s->nao = true;
    s->w.wait = 8;
    s->chain.rests = clocks(&s->e, 4);
    s->chain.period = 100 * NH_NS;
    s->encoder.factor = 0x10000;
    s->encoder.ab = (uint8_t)(nh_level(p, PIN_ENCB) << 1 | nh_level(p, PIN_ENCA));
    choppers(p, s, k);
    release(p, &s->e, k);
    nh_tune(p, ELEM_LA1_RON, low_ohms(p, 0));
    nh_tune(p, ELEM_LA2_RON, low_ohms(p, 0));
    nh_tune(p, ELEM_LB1_RON, low_ohms(p, 0));
    nh_tune(p, ELEM_LB2_RON, low_ohms(p, 0));
    nh_load(p, PIN_VS, 2.3e-3);
    nh_load(p, PIN_VCC_IO, 35e-6);
    nh_tune(p, ELEM_ON_VOLTS, 1);
    flying_begin(p, &s->flying, ELEM_LIFT_VOLTS);
    nh_tune(p, ELEM_IREF_VOLTS, 0.9);
    nh_drive(p, PIN_SDO_NAO, NH_Z);
    nh_drive(p, PIN_DIAG1_SW, NH_Z);
}

/* Asleep, or without VCC_IO: the transistors are open and nothing is kept. */
static void lie_down(nh_part *p, chip *s) {
    chopper k[2];
    choppers(p, s, k);
    release(p, &s->e, k);
    s->live = s->wide_awake = false;
    nh_load(p, PIN_VS, 4e-6);
    nh_load(p, PIN_VCC_IO, 5e-6);
    nh_tune(p, ELEM_ON_VOLTS, 0);
    nh_tune(p, ELEM_PUMP_VOLTS, 0);
    flying_end(p, &s->flying, ELEM_LIFT_VOLTS);
    nh_tune(p, ELEM_IREF_VOLTS, 0);
    nh_drive(p, PIN_SDO_NAO, NH_Z);
    nh_drive(p, PIN_DIAG1_SW, NH_Z);
    nh_drive(p, PIN_DIAG0, NH_LOW);
    nh_drive(p, PIN_OV, NH_Z);
}

static bool supplied(nh_part *p, const chip *s) {
    return nh_volts(p, PIN_VCC_IO) > (s->live ? IO_FALLING : IO_RISING);
}

static void check_reference(nh_part *p) {
    double kohm = reference_kohms(p);
    if (kohm < 11.8 || kohm > 61)
        nh_fault(p, "IREF sees %.3g kohm to ground: 12 to 60 are allowed", kohm);
}

static void go_on(nh_part *p, chip *s) {
    nh_time now = nh_now(p), next = now + clocks(&s->e, s->live ? 2048 : 1250);
    nh_time told = ignored_steps(p, &s->ignored, WHY);
    bool sleeps = s->low_since != NH_NEVER && now >= s->low_since + PULSE_FILTER;
    if (s->low_since != NH_NEVER && !sleeps)
        next = earlier(next, s->low_since + PULSE_FILTER);
    if (s->live && (sleeps || !supplied(p, s)))
        lie_down(p, s);
    else if (!s->live && !sleeps && supplied(p, s))
        reset(p, s);
    if (!s->live) {
        nh_wake_at(p, sleeps ? told : next);
        return;
    }
    if (s->flying.at != FLYING_DONE) {
        next = earlier(next, flying_look(p, &s->flying, ELEM_LIFT_VOLTS, PIN_CPO, "CPI and CPO"));
        if (s->flying.good)
            nh_tune(p, ELEM_PUMP_VOLTS, PUMP_VOLTS);
    }
    if (now < s->awake_at) {
        nh_drive(p, PIN_DIAG0, NH_LOW);
        nh_wake_at(p, earlier(next, s->awake_at));
        return;
    }
    if (!s->wide_awake) {
        s->wide_awake = true;
        check_reference(p);
    }
    chopper k[2];
    choppers(p, s, k);
    next = earlier(next, wire_step(p, &s->w, PIN_DIAG1_SW, PORT_WIRE, s));
    next = earlier(next, chop(p, &s->e, k, s, s->flying.good && !nh_level(p, PIN_DRV_ENN)));
    if (s->e.c[0].shorted || s->e.c[1].shorted)
        s->gstat |= DRIVER_ERROR;
    if (!s->flying.good)
        s->gstat |= PUMP_WEAK;
    show(p, s);
    nh_wake_at(p, next);
}

/* ----------------------------------------------------------------- callbacks */

static void power(nh_part *p, void *state, bool on) {
    chip *s = state;
    if (!on) {
        s->live = false;
        return;
    }
    static const int DOWN[] = {PIN_UART_EN, PIN_CSN_AD2, PIN_SCK_AD1, PIN_SDI_AD0, PIN_SLEEPN};
    for (unsigned i = 0; i < sizeof DOWN / sizeof *DOWN; i++)
        nh_pull(p, DOWN[i], NH_LOW);
    nh_pull(p, PIN_DRV_ENN, NH_HIGH);
    *s = (chip){.low_since = nh_level(p, PIN_SLEEPN) ? NH_NEVER : 0};
    engine_reset(p, &s->e, HERTZ);
    nh_listen(p, PORT_SPI, &(nh_msg){.bits = 1, .flags = NH_CPHA | NH_CPOL});
    lie_down(p, s);
    go_on(p, s);
}

static void wake(nh_part *p, void *state) {
    go_on(p, state);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    chip *s = state;
    bool uart = nh_level(p, PIN_UART_EN);
    if (pin == PIN_SLEEPN) {
        s->low_since = high ? NH_NEVER : nh_now(p);
        go_on(p, s);
        return;
    }
    if (pin == PIN_STEP && (high || s->e.chopconf >> 29 & 1))
        ignored_step(p, &s->ignored, rests(p, s));
    if (!s->wide_awake) {
        if (pin == PIN_STEP)
            go_on(p, s);
        return;
    }
    if (!uart && (pin == PIN_CSN_AD2 || pin == PIN_SCK_AD1 || pin == PIN_SDI_AD0)) {
        if (pin == PIN_CSN_AD2)
            chain_select(p, &s->chain, PIN_SDO_NAO, s, high);
        else if (pin == PIN_SCK_AD1)
            chain_clock(p, &s->chain, PIN_SDI_AD0, PIN_SDO_NAO, high);
        if (pin != PIN_CSN_AD2 || !high)
            return;
    }
    if (uart && pin == PIN_DIAG1_SW) {
        address(p, s);
        wire_edge(p, &s->w, high);
    }
    if (pin == PIN_ENCA || pin == PIN_ENCB || pin == PIN_ENCN)
        abn_edge(&s->encoder, nh_level(p, PIN_ENCA), nh_level(p, PIN_ENCB), nh_level(p, PIN_ENCN));
    bool halted = s->e.gconf >> 15 & 1 && nh_level(p, PIN_ENCA);
    if (pin == PIN_STEP && (high || s->e.chopconf >> 29 & 1) && !halted)
        step(p, &s->e, nh_level(p, PIN_DIR) == !!(s->e.gconf & SHAFT));
    go_on(p, s);
}

static void stimulus(nh_part *p, void *state, int index, double value) {
    (void)index, (void)value;
    go_on(p, state);
}

const nh_model tmc2240 = {
    .name = "tmc2240",
    .state_size = sizeof(chip),
    .power = power,
    .wake = wake,
    .edge = edge,
    .stimulus = stimulus,
    .spi = spi,
};
