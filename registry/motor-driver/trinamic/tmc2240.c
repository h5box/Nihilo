/* Analog Devices (Trinamic) TMC2240, datasheet revision 0 of February 2022, which is marked preliminary.
 *
 * The clock is the inner one of 12.5 MHz. Not in here besides what tmc_smart.h names: a clock at CLK, the warmth of
 * the chip's own losses, so that ADC_TEMP shows the ambient temperature and nothing ever overheats, the rate of the
 * edges, "chopper on" at DIAG1, SG4_IND, the detection of a failed charge pump. */
#include "tmc_smart.h"
#include "tmc_wire.h"

#define HERTZ 12.5e6
#define HIGH_OHMS 0.12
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
    ENCMODE = 0x38,
    X_ENC = 0x39,
    ENC_CONST = 0x3a,
    ENC_STATUS = 0x3b,
    ENC_LATCH = 0x3c,
    ADC_VSUPPLY_AIN = 0x50,
    ADC_TEMP = 0x51,
    OTW_OV_VTH = 0x52,
    SG4_THRS = 0x74,
    SG4_RESULT = 0x75,
    SG4_IND = 0x76,
};
enum { WAS_RESET = 1, DRIVER_ERROR = 2, REGISTERS_RESET = 8 }; /* GSTAT */

static const double LOW_OHMS[4] = {0.28, 0.15, 0.11, 0.11};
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

    uint32_t encmode, enc_const, enc_latch;
    int64_t position; /* of the encoder, in 1/65536 or 1/10000 */
    bool n_event, n_was;
    uint8_t ab;

    uint64_t shift, reply; /* 40 bits */
    int count;
    bool selected;
    nh_time clock_at, freed_at;
} chip;

static double reference_kohms(nh_part *p) {
    return nh_volts(p, PIN_IREF) / fmax(-nh_amps(p, ELEMENT_IREF), 1e-9) / 1000;
}

static double full_amps(nh_part *p, const chip *s) {
    return AMPS_KOHMS[s->drv_conf & 3] / fmax(reference_kohms(p), 0.1) * (s->scaler ? s->scaler : 256) / 256;
}

static void choppers(const chip *s, chopper out[2]) {
    int range = (int)(s->drv_conf & 3);
    chopper a = {{{ELEM_HA1_CLOSED, ELEM_LA1_CLOSED, PIN_OUT1A}, {ELEM_HA2_CLOSED, ELEM_LA2_CLOSED, PIN_OUT2A}},
                 PIN_VS,
                 PIN_EP,
                 HIGH_OHMS,
                 LOW_OHMS[range],
                 MOST_AMPS[range],
                 BLANKING};
    chopper b = a;
    b.legs[0] = (leg){ELEM_HB1_CLOSED, ELEM_LB1_CLOSED, PIN_OUT1B};
    b.legs[1] = (leg){ELEM_HB2_CLOSED, ELEM_LB2_CLOSED, PIN_OUT2B};
    out[0] = a;
    out[1] = b;
}

static double measure(nh_part *p, const void *state, int which) {
    const chip *s = state;
    chopper k[2];
    choppers(s, k);
    const coil *c = &s->e.c[which];
    return (c->is[0] == HIGH ? 1 : -1) * coil_amps(p, &k[which], c) / full_amps(p, s);
}

/* ------------------------------------------------------------- what it tells */

/* The datasheet has only the principle of its two measures of the load: a straight line that is at 0 where the motor
 * stalls. Where it begins, and how far a step of SGT moves it, are estimates; StallGuard4 is that of the TMC2209. */
static uint32_t load_seen(nh_part *p, const chip *s) {
    double load = nh_stimulus(p, STIM_LOAD);
    if (!s->e.spreads)
        return (uint32_t)(400 - 300 * load) & ~1u;
    int sgt = (int32_t)(s->e.coolconf << 9) >> 25;
    return (uint32_t)fmin(fmax(500 * (1 - load) + 10 * sgt, 0), 1023);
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
    bool zero = (shorts && how >> 5 & 1) || (now >> 26 & 1 && how >> 6 & 1) || (stall && how >> 7 & 1);
    bool one = (stall && how >> 8 & 1) || (!place(p, &s->e) && how >> 9 & 1);
    nh_drive(p, PIN_DIAG0, how >> 12 & 1 ? (zero ? NH_HIGH : NH_LOW) : zero ? NH_LOW : NH_Z);
    if (nh_level(p, PIN_UART_EN))
        nh_drive(p, PIN_SDO_NAO, s->nao ? NH_HIGH : NH_LOW);
    else
        nh_drive(p, PIN_DIAG1_SW, how >> 13 & 1 ? (one ? NH_HIGH : NH_LOW) : one ? NH_LOW : NH_Z);
    nh_drive(p, PIN_OV, supply_seen(p) >= (s->thresholds & 0x1fff) ? NH_Z : NH_LOW);
}

/* ----------------------------------------------------------------- registers */

static uint32_t encoder_shown(const chip *s) {
    return (uint32_t)(s->encmode >> 10 & 1 ? (s->position >= 0 ? s->position : s->position - 9999) / 10000
                                           : s->position >> 16);
}

static uint32_t read_register(nh_part *p, const chip *s, uint8_t reg) {
    uint32_t value = 0;
    if (reg == DRV_STATUS)
        return status(p, s);
    if (engine_read(p, &s->e, reg, &value))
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
    case ENCMODE:
        return s->encmode;
    case X_ENC:
        return encoder_shown(s);
    case ENC_CONST:
        return s->enc_const;
    case ENC_STATUS:
        return s->n_event;
    case ENC_LATCH:
        return s->enc_latch;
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
    if (engine_write(p, &s->e, reg, value))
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
            nh_tune(p, RON[i], LOW_OHMS[value & 3]);
        break;
    }
    case GLOBAL_SCALER:
        s->scaler = value & 0xff;
        if (s->scaler && s->scaler < 32)
            nh_fault(p, "GLOBALSCALER is %u: 1 to 31 are not allowed", s->scaler);
        break;
    case ENCMODE:
        s->encmode = value & 0x7ff;
        break;
    case X_ENC:
        s->position = (int64_t)(int32_t)value * (s->encmode >> 10 & 1 ? 10000 : 65536);
        break;
    case ENC_CONST:
        s->enc_const = value;
        break;
    case ENC_STATUS:
        s->n_event &= !(value & 1);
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

static bool give(const chip *s) {
    return s->shift >> 39 & 1;
}

/* What goes in comes out again 40 clocks later, for the next chip of a chain. */
static void take(chip *s, bool bit) {
    s->shift = (s->shift << 1 | bit) & 0xffffffffffu;
    if (s->count < 40)
        s->count++;
}

static void select_chip(nh_part *p, chip *s, bool high) {
    nh_time now = nh_now(p);
    if (!high) {
        if (s->freed_at && now - s->freed_at < clocks(&s->e, 4))
            nh_fault(p, "CSN was high for %.0f ns: it takes 4 clocks, %.0f ns", (double)(now - s->freed_at) / NH_NS,
                     (double)clocks(&s->e, 4) / NH_NS);
        s->selected = true;
        s->shift = s->reply;
        s->count = 0;
        nh_drive(p, PIN_SDO_NAO, give(s) ? NH_HIGH : NH_LOW);
        return;
    }
    nh_drive(p, PIN_SDO_NAO, NH_Z);
    if (!s->selected)
        return;
    s->selected = false;
    s->freed_at = now;
    if (!s->count)
        return;
    if (s->count < 40) {
        nh_fault(p, "SPI message of %d bits: they are 40 bits long, this one is ignored", s->count);
        return;
    }
    uint8_t first = (uint8_t)(s->shift >> 32), reg = first & 0x7f;
    uint32_t value = (uint32_t)s->shift;
    if (first & 0x80)
        write_register(p, s, reg, value);
    else
        value = read_register(p, s, reg);
    uint32_t now_is = status(p, s);
    uint64_t flags = (uint64_t)(now_is >> 31) << 3 | (now_is >> 24 & 1) << 2 | (s->gstat & 3);
    s->reply = flags << 32 | value;
}

static void clock_edge(nh_part *p, chip *s, bool high) {
    if (!s->selected)
        return;
    if (high) {
        if (s->clock_at && nh_now(p) - s->clock_at < 95 * NH_NS)
            nh_fault(p, "SCK period of %.0f ns, at least 100 ns are needed", (double)(nh_now(p) - s->clock_at) / NH_NS);
        s->clock_at = nh_now(p);
        take(s, nh_level(p, PIN_SDI_AD0));
    } else {
        nh_drive(p, PIN_SDO_NAO, give(s) ? NH_HIGH : NH_LOW);
    }
}

/* The bits of a transfer that comes as a message, one by one. */
static uint32_t spi(nh_part *p, void *state, int port, uint32_t in, int count) {
    chip *s = state;
    (void)p, (void)port;
    if (!s->live || !s->selected)
        return 1;
    if (count)
        take(s, in);
    return give(s);
}

/* ------------------------------------------------------------------- encoder */

static void latch(chip *s) {
    s->enc_latch = encoder_shown(s);
    s->n_event = true;
    if (s->encmode >> 8 & 1)
        s->position = 0;
    s->encmode &= ~(1u << 5); /* clr_once has done its work */
}

static void encoder_edge(nh_part *p, chip *s) {
    static const int8_t STEP[4][4] = {{0, 1, -1, 0}, {-1, 0, 0, 1}, {1, 0, 0, -1}, {0, -1, 1, 0}};
    bool a = nh_level(p, PIN_ENCA), b = nh_level(p, PIN_ENCB), n = nh_level(p, PIN_ENCN);
    uint8_t ab = (uint8_t)(b << 1 | a);
    int64_t whole = (int16_t)(s->enc_const >> 16), part = s->enc_const & 0xffff;
    s->position += STEP[s->ab][ab] * (s->encmode >> 10 & 1 ? whole * 10000 + part : whole * 65536 + part);
    s->ab = ab;
    bool active = n == (s->encmode >> 2 & 1);
    bool allowed = s->encmode >> 3 & 1 || (a == (s->encmode & 1) && b == (s->encmode >> 1 & 1));
    uint32_t edges = s->encmode >> 6 & 3;
    bool event = edges == 0 ? active : (edges & 1 && active && !s->n_was) || (edges & 2 && !active && s->n_was);
    if (event && allowed && s->encmode & (1 << 4 | 1 << 5))
        latch(s);
    s->n_was = active;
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
    s->ab = (uint8_t)(nh_level(p, PIN_ENCB) << 1 | nh_level(p, PIN_ENCA));
    choppers(s, k);
    release(p, &s->e, k);
    nh_tune(p, ELEM_LA1_RON, LOW_OHMS[0]);
    nh_tune(p, ELEM_LA2_RON, LOW_OHMS[0]);
    nh_tune(p, ELEM_LB1_RON, LOW_OHMS[0]);
    nh_tune(p, ELEM_LB2_RON, LOW_OHMS[0]);
    nh_load(p, PIN_VS, 2.3e-3);
    nh_load(p, PIN_VCC_IO, 35e-6);
    nh_tune(p, ELEM_ON_VOLTS, 1);
    nh_tune(p, ELEM_PUMP_VOLTS, PUMP_VOLTS);
    nh_tune(p, ELEM_IREF_VOLTS, 0.9);
    nh_drive(p, PIN_SDO_NAO, NH_Z);
    nh_drive(p, PIN_DIAG1_SW, NH_Z);
}

/* Asleep, or without VCC_IO: the transistors are open and nothing is kept. */
static void lie_down(nh_part *p, chip *s) {
    chopper k[2];
    choppers(s, k);
    release(p, &s->e, k);
    s->live = s->wide_awake = false;
    nh_load(p, PIN_VS, 4e-6);
    nh_load(p, PIN_VCC_IO, 5e-6);
    nh_tune(p, ELEM_ON_VOLTS, 0);
    nh_tune(p, ELEM_PUMP_VOLTS, 0);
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
    bool sleeps = s->low_since != NH_NEVER && now >= s->low_since + PULSE_FILTER;
    if (s->low_since != NH_NEVER && !sleeps)
        next = earlier(next, s->low_since + PULSE_FILTER);
    if (s->live && (sleeps || !supplied(p, s)))
        lie_down(p, s);
    else if (!s->live && !sleeps && supplied(p, s))
        reset(p, s);
    if (!s->live) {
        nh_wake_at(p, sleeps ? NH_NEVER : next);
        return;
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
    choppers(s, k);
    next = earlier(next, wire_step(p, &s->w, PIN_DIAG1_SW, PORT_WIRE, s));
    next = earlier(next, chop(p, &s->e, k, s, !nh_level(p, PIN_DRV_ENN)));
    if (s->e.c[0].shorted || s->e.c[1].shorted)
        s->gstat |= DRIVER_ERROR;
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
    if (!s->wide_awake)
        return;
    if (!uart && (pin == PIN_CSN_AD2 || pin == PIN_SCK_AD1 || pin == PIN_SDI_AD0)) {
        if (pin == PIN_CSN_AD2)
            select_chip(p, s, high);
        else if (pin == PIN_SCK_AD1)
            clock_edge(p, s, high);
        if (pin != PIN_CSN_AD2 || !high)
            return;
    }
    if (uart && pin == PIN_DIAG1_SW) {
        address(p, s);
        wire_edge(p, &s->w, high);
    }
    if (pin == PIN_ENCA || pin == PIN_ENCB || pin == PIN_ENCN)
        encoder_edge(p, s);
    bool halted = s->e.gconf >> 15 & 1 && nh_level(p, PIN_ENCA);
    if (pin == PIN_STEP && (high || s->e.chopconf >> 29 & 1) && !halted)
        step(p, &s->e, nh_level(p, PIN_DIR) == !!(s->e.gconf & SHAFT));
    go_on(p, s);
}

static void heard(nh_part *p, void *state, int port, const nh_msg *m) {
    chip *s = state;
    (void)port;
    if (!s->wide_awake || !nh_level(p, PIN_UART_EN))
        return;
    address(p, s);
    wire_heard(p, &s->w, m, s);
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
    .heard = heard,
};
