/* TI BQ76920, BQ76930 and BQ76940, after SLUSBK2I. The model of a part defines SETS, how many times
 * five cells it has, and CRC, whether its order number has checked bytes, and includes this file.
 *
 * Every 250 ms are twenty slots of 12.5 ms. A cell is measured for four of them, in a set in which one
 * is balanced for one: that takes the last five slots, and there is one before for the cells to
 * relax. Every set has its own clock; they start apart, but do not drift apart as real ones do. */
#include "nh_model.h"

#define COMPARE 31250000ull /* ps: the comparators run at 32 kHz */
#define SLOT (12500 * NH_US)
#define SLOTS 20
#define RELAX_SLOT 14
#define FIRST_SHORT_SLOT 15
#define BUS_READY (1 * NH_MS)
#define ALL_READY (10 * NH_MS)
#define ALERT_FALLS NH_MS /* how long ALERT is not looked at after it was let go: an estimate */
#define BOOT_POLL NH_MS
#define BOOT_ROUNDS 3 /* so 2 ms, after which every piece starts, have passed for sure */
#define BOOT_VOLTS 1.0
#define SET_SHUT 3.6
#define CAP_LOOK (10 * NH_US) /* 1 uF behind 20 ohm is at 1.3 V then, nothing at 3.3 V */
#define CAP_MISSING 2.6
#define TEMPERATURE_ROUNDS 8 /* 2 s */

#define GAIN 380   /* uV: the piece in the datasheet's example */
#define OFFSET 30  /* mV */
#define LSB 382e-6 /* V, of the temperatures */
#define CC_LSB 8.44e-6
#define CC_MOST 32000
#define UNUSED 0x0518
#define LOAD_VOLTS 0.7
#define BALANCE_OHMS 5.0
#define CELL_MOST 9.0
#define SET_MOST 36.0
#define BALANCE_MOST (SETS == 1 ? 0.070 : 0.005)

#define ADDRESS 0x08

enum { SYS_STAT, CELLBAL1, CELLBAL2, CELLBAL3, SYS_CTRL1, SYS_CTRL2, PROTECT1, PROTECT2, PROTECT3 };
enum { OV_TRIP = 9, UV_TRIP, CC_CFG, VC1, BAT = 0x2a, TS1 = 0x2c, CC = 0x32, LAST = 0x33 };
enum { ADCGAIN1 = 0x50, ADCOFFSET = 0x51, ADCGAIN2 = 0x59 };
/* SYS_STAT */
enum { OCD = 1, SCD = 2, OV = 4, UV = 8, OVRD_ALERT = 16, DEVICE_XREADY = 32, CC_READY = 128 };
/* SYS_CTRL1 and 2 */
enum { SHUT_B = 1, SHUT_A = 2, TEMP_SEL = 8, ADC_EN = 16, LOAD_PRESENT = 128 };
enum { CHG_ON = 1, DSG_ON = 2, CC_ONESHOT = 32, CC_EN = 64, DELAY_DIS = 128 };

#define CELLS (5 * SETS)

typedef struct chip {
    uint8_t regs[LAST + 1];
    bool running, ruined;
    nh_time ready;    /* when the bus answers */
    nh_time compared; /* the next round of the comparators */
    nh_time slotted;  /* and the next slot */
    nh_time looked;   /* and the look at the capacitors of CAP1 to 3 */
    int slot[SETS];   /* of each set; less than 0 before its first */
    unsigned round[SETS];
    uint8_t boots;
    uint8_t shutting;
    uint8_t drained[SETS]; /* cells whose transistor is shut now */
    uint16_t raw[CELLS];
    nh_time over, under;       /* since when a cell is; NH_NEVER */
    nh_time current, shorted;  /* since when the shunt has more than the limit */
    double sum;                /* of the coulomb counter, V */
    unsigned samples, cc_slot; /* slots of its reading that have passed */
    bool counting;
    bool alerting;
    nh_time listens; /* ALERT is an input from then on */
    bool pointing;
    uint8_t pointer, crc, taken;
    bool checked; /* the next byte is a CRC */
} chip;

static nh_time least(nh_time a, nh_time b) {
    return a < b ? a : b;
}
static void plan(nh_part *p, const chip *c) {
    nh_wake_at(p, least(c->looked, least(c->compared, c->slotted)));
}

/* ---------------------------------------------------------------- the outside */

static double set_volts(nh_part *p, int set) {
#if SETS > 2
    static const uint8_t AT[] = {PIN_VSS, PIN_VC5X, PIN_VC10X, PIN_BAT};
#elif SETS > 1
    static const uint8_t AT[] = {PIN_VSS, PIN_VC5X, PIN_BAT};
#else
    static const uint8_t AT[] = {PIN_VSS, PIN_BAT};
#endif
    return nh_volts(p, AT[set + 1]) - nh_volts(p, AT[set]);
}

static double cell_volts(nh_part *p, int cell) {
    static const uint8_t HIGH[] = {
        PIN_VC1,  PIN_VC2,  PIN_VC3,  PIN_VC4,  PIN_VC5,
#if SETS > 1
        PIN_VC6,  PIN_VC7,  PIN_VC8,  PIN_VC9,  PIN_VC10,
#endif
#if SETS > 2
        PIN_VC11, PIN_VC12, PIN_VC13, PIN_VC14, PIN_VC15,
#endif
    };
    static const uint8_t BOTTOM[] = {
        PIN_VC0,
#if SETS > 1
        PIN_VC5B,
#endif
#if SETS > 2
        PIN_VC10B,
#endif
    };
    return nh_volts(p, HIGH[cell]) - nh_volts(p, cell % 5 ? HIGH[cell - 1] : BOTTOM[cell / 5]);
}

/* The capacitors that hold the thermistors' supplies: 1 uF, which the part cannot do without. */
static void look_at_caps(nh_part *p) {
    static const uint8_t CAP[][2] = {
        {PIN_CAP1, PIN_VSS},
#if SETS > 1
        {PIN_CAP2, PIN_VC5X},
#endif
#if SETS > 2
        {PIN_CAP3, PIN_VC10X},
#endif
    };
    for (int set = 0; set < SETS; set++)
        if (nh_volts(p, CAP[set][0]) - nh_volts(p, CAP[set][1]) > CAP_MISSING)
            nh_fault(p, "CAP%d has no capacitor of 1 uF to the lower end of its five cells", set + 1);
}

static double thermistor_volts(nh_part *p, int set) {
#if SETS > 2
    if (set == 2)
        return nh_volts(p, PIN_TS3) - nh_volts(p, PIN_VC10X);
#endif
#if SETS > 1
    if (set == 1)
        return nh_volts(p, PIN_TS2) - nh_volts(p, PIN_VC5X);
#endif
    (void)set;
    return nh_volts(p, PIN_TS1);
}

#define CELL(n) ELEM_CELL##n##_CLOSED
static void shunt_cells(nh_part *p, int set, unsigned cells) {
    static const int CLOSED[] = {
        CELL(1),  CELL(2),  CELL(3),  CELL(4),  CELL(5),
#if SETS > 1
        CELL(6),  CELL(7),  CELL(8),  CELL(9),  CELL(10),
#endif
#if SETS > 2
        CELL(11), CELL(12), CELL(13), CELL(14), CELL(15),
#endif
    };
    for (int i = 0; i < 5; i++)
        nh_tune(p, CLOSED[5 * set + i], cells >> i & 1);
}

static void bias(nh_part *p, bool on, bool thermistors) {
    nh_tune(p, ELEM_REF1_VOLTS, on ? 3.3 : 0);
    nh_tune(p, ELEM_TS1_UP_CLOSED, on && thermistors);
#if SETS > 1
    nh_tune(p, ELEM_REF2_VOLTS, on ? 3.3 : 0);
    nh_tune(p, ELEM_TS2_UP_CLOSED, on && thermistors);
#endif
#if SETS > 2
    nh_tune(p, ELEM_REF3_VOLTS, on ? 3.3 : 0);
    nh_tune(p, ELEM_TS3_UP_CLOSED, on && thermistors);
#endif
}

static void drive_gates(nh_part *p, const chip *c) {
    unsigned on = c->running ? c->regs[SYS_CTRL2] : 0;
    nh_tune(p, ELEM_CHG_PUSH_CLOSED, !!(on & CHG_ON));
    nh_tune(p, ELEM_CHG_PULL_CLOSED, !(on & CHG_ON));
    nh_tune(p, ELEM_DSG_PUSH_CLOSED, !!(on & DSG_ON));
    nh_tune(p, ELEM_DSG_PULL_CLOSED, !(on & DSG_ON));
}

static void draw(nh_part *p, const chip *c) {
    nh_load(p, PIN_BAT, !c->running ? 0.6e-6 : c->regs[SYS_CTRL1] & ADC_EN ? 50e-6 : 30e-6);
    nh_load(p, PIN_REGSRC, !c->running ? 0 : c->counting ? 80e-6 : 10e-6);
}

static void show_alert(nh_part *p, chip *c) {
    bool high = c->running && c->regs[SYS_STAT];
    if (high == c->alerting)
        return;
    c->alerting = high;
    c->listens = nh_now(p) + ALERT_FALLS;
    nh_drive(p, PIN_ALERT, high ? NH_HIGH : NH_Z);
}

/* ------------------------------------------------------------------ faults */

static void raise(nh_part *p, chip *c, unsigned bits) {
    unsigned off = 0;
    if (bits & (OV | OVRD_ALERT | DEVICE_XREADY))
        off |= CHG_ON;
    if (bits & (UV | OCD | SCD | OVRD_ALERT | DEVICE_XREADY))
        off |= DSG_ON;
    c->regs[SYS_STAT] |= (uint8_t)bits;
    if (c->regs[SYS_CTRL2] & off) {
        c->regs[SYS_CTRL2] &= (uint8_t)~off;
        drive_gates(p, c);
    }
    if (bits & DEVICE_XREADY)
        c->regs[CELLBAL1] = c->regs[CELLBAL2] = c->regs[CELLBAL3] = 0;
    show_alert(p, c);
}

/* Whether a condition has held for `wait` ps by now. */
static bool lasts(nh_part *p, nh_time *since, bool is, nh_time wait) {
    if (!is) {
        *since = NH_NEVER;
        return false;
    }
    if (*since == NH_NEVER)
        *since = nh_now(p);
    return nh_now(p) - *since >= wait;
}

static void compare(nh_part *p, chip *c) {
    static const uint16_t SHORT_US[] = {70, 100, 200, 400};
    unsigned one = c->regs[PROTECT1], two = c->regs[PROTECT2];
    /* The datasheet names SRP-SRN here, too; but SRN is at the side of the pack, which a discharge
     * lifts. The steps are those of the electrical characteristics, 5.56 and 22.2 mV. */
    double v = nh_volts(p, PIN_SRN) - nh_volts(p, PIN_SRP), half = one & 128 ? 1 : 0.5;
    bool now = c->regs[SYS_CTRL2] & DELAY_DIS;
    nh_time wait_short = now ? 0 : SHORT_US[one >> 3 & 3] * NH_US;
    nh_time wait_current = now ? 0 : (two >> 4 & 7 ? 10ull << (two >> 4 & 7) : 8) * NH_MS;
    if (lasts(p, &c->shorted, v > half * 22.2e-3 * ((one & 7) + 2), wait_short) && !(c->regs[SYS_STAT] & SCD))
        raise(p, c, SCD);
    if (lasts(p, &c->current, v > half * 5.56e-3 * ((two & 15) + 3), wait_current) && !(c->regs[SYS_STAT] & OCD))
        raise(p, c, OCD);
    if (c->counting) {
        c->sum -= v;
        c->samples++;
    }
}

static void check_cells(nh_part *p, chip *c) {
    static const uint8_t OVER_S[] = {1, 2, 4, 8}, UNDER_S[] = {1, 4, 8, 16};
    unsigned high = 0x2008u | c->regs[OV_TRIP] << 4, low = 0x1000u | c->regs[UV_TRIP] << 4;
    bool over = false, under = false, now = c->regs[SYS_CTRL2] & DELAY_DIS;
    for (int i = 0; i < CELLS; i++) {
        over |= c->raw[i] > high;
        under |= c->raw[i] < low && c->raw[i] >= UNUSED;
    }
    unsigned how = c->regs[PROTECT3];
    if (lasts(p, &c->over, over, now ? 0 : OVER_S[how >> 4 & 3] * NH_S))
        raise(p, c, OV);
    if (lasts(p, &c->under, under, now ? 0 : UNDER_S[how >> 6] * NH_S))
        raise(p, c, UV);
}

/* ------------------------------------------------------------- measurements */

static void put(chip *c, unsigned at, unsigned value) {
    c->regs[at] = (uint8_t)(value >> 8);
    c->regs[at + 1] = (uint8_t)value;
}
static unsigned code(double x, unsigned most) {
    return x <= 0 ? 0 : x >= most ? most : (unsigned)(x + 0.5);
}

static void measure(nh_part *p, chip *c, int cell) {
    double v = cell_volts(p, cell);
    if (v > CELL_MOST || v < -0.3)
        nh_fault(p, "cell input %d has %.1f V to the one below: more than 9 V or less than -0.3 V destroys it",
                 cell + 1, v);
    v += 0.010 * nh_stimulus(p, STIM_DEVIATION);
    c->raw[cell] = (uint16_t)code((v * 1000 - OFFSET) * 1000 / GAIN, 0x3fff);
}

static void balance(nh_part *p, chip *c, int set, bool on) {
    unsigned cells = on ? c->regs[CELLBAL1 + set] : 0;
    c->drained[set] = (uint8_t)cells;
    shunt_cells(p, set, cells);
    if (cells & cells >> 1)
        nh_fault(p, "cells beside each other are balanced at the same time");
}
static void look_at_balancing(nh_part *p, chip *c, int set) {
    for (int i = 0; i < 5; i++) {
        double amps = cell_volts(p, 5 * set + i) / BALANCE_OHMS;
        if (c->drained[set] >> i & 1 && amps > BALANCE_MOST)
            nh_fault(p, "balancing cell %d draws %.0f mA, more than %.0f", 5 * set + i + 1, amps * 1000,
                     BALANCE_MOST * 1000);
    }
}

static void temperature(nh_part *p, chip *c, int set) {
    double v = c->regs[SYS_CTRL1] & TEMP_SEL ? thermistor_volts(p, set) : 1.2 - 0.0042 * (nh_ambient(p) - 25);
    put(c, TS1 + 2u * (unsigned)set, code(v / LSB, 0x3fff));
}

static void count_charge(nh_part *p, chip *c) {
    unsigned how = c->regs[SYS_CTRL2];
    if (c->counting && ++c->cc_slot == SLOTS) {
        double x = c->samples ? c->sum / c->samples / CC_LSB : 0;
        x = x > CC_MOST ? CC_MOST : x < -CC_MOST ? -CC_MOST : x;
        put(c, CC, (unsigned)(int)(x + (x < 0 ? -0.5 : 0.5)) & 0xffff);
        c->counting = false;
        c->regs[SYS_CTRL2] &= (uint8_t)~CC_ONESHOT;
        raise(p, c, CC_READY);
    }
    if (!c->counting && how & CC_EN) {
        c->counting = true;
        c->sum = 0;
        c->samples = c->cc_slot = 0;
        draw(p, c);
    }
}

/* What the last 250 ms brought. */
static void finish(nh_part *p, chip *c, int set) {
    unsigned sum = 0;
    for (int i = 5 * set; i < 5 * set + 5; i++)
        put(c, VC1 + 2u * (unsigned)i, c->raw[i]);
    for (int i = 0; i < CELLS; i++)
        sum += (unsigned)c->regs[VC1 + 2 * i] << 8 | c->regs[VC1 + 2 * i + 1];
    put(c, BAT, sum / 4);
    if (!c->round[set])
        temperature(p, c, set);
    c->round[set] = (c->round[set] + 1) % TEMPERATURE_ROUNDS;
    check_cells(p, c);
    if (set_volts(p, set) > SET_MOST)
        nh_fault(p, "five cells have %.1f V, more than 36", set_volts(p, set));
}

/* The end of a slot. */
static void work(nh_part *p, chip *c) {
    bool on = c->regs[SYS_CTRL1] & ADC_EN;
    for (int set = 0; set < SETS; set++) {
        int slot = c->slot[set]++;
        if (slot < 0)
            continue;
        bool balanced = c->regs[CELLBAL1 + set];
        if (slot == RELAX_SLOT - 1)
            look_at_balancing(p, c, set);
        if (slot == RELAX_SLOT - 1 || slot == SLOTS - 1)
            balance(p, c, set, slot == SLOTS - 1);
        if (on && balanced && slot >= FIRST_SHORT_SLOT)
            measure(p, c, 5 * set + slot - FIRST_SHORT_SLOT);
        else if (on && !balanced && slot % 4 == 3)
            measure(p, c, 5 * set + slot / 4);
        if (slot == SLOTS - 1) {
            c->slot[set] = 0;
            if (on)
                finish(p, c, set);
        }
    }
    count_charge(p, c);
    if (!c->alerting && nh_now(p) >= c->listens && nh_level(p, PIN_ALERT))
        raise(p, c, OVRD_ALERT);
}

/* ------------------------------------------------------------- power states */

static void ship(nh_part *p, chip *c) {
    c->running = false;
    c->counting = false;
    c->boots = 0;
    c->regs[SYS_STAT] = 0;
    nh_tune(p, ELEM_RUN_VOLTS, 0);
    bias(p, false, false);
    for (int set = 0; set < SETS; set++)
        shunt_cells(p, set, c->drained[set] = 0);
    drive_gates(p, c);
    show_alert(p, c);
    draw(p, c);
    c->compared = c->looked = NH_NEVER;
    c->slotted = nh_now(p) + BOOT_POLL;
}

static void boot(nh_part *p, chip *c) {
    /* Slots until the first cells of a set are there: 250, 400 and 800 ms altogether. */
    static const int WAITS[] = {0, 12, 44};
    for (unsigned i = 0; i <= LAST; i++)
        c->regs[i] = 0;
    c->regs[SYS_CTRL1] = ADC_EN;
    c->regs[OV_TRIP] = 0xac;
    c->regs[UV_TRIP] = 0x97;
    c->running = true;
    c->shutting = 0;
    for (int i = 0; i < CELLS; i++)
        c->raw[i] = 0;
    for (int set = 0; set < SETS; set++)
        c->slot[set] = -WAITS[set], c->round[set] = 0;
    c->over = c->under = c->current = c->shorted = NH_NEVER;
    c->ready = nh_now(p) + BUS_READY;
    c->listens = nh_now(p) + ALL_READY;
    nh_tune(p, ELEM_RUN_VOLTS, 3);
    bias(p, true, false);
    draw(p, c);
    c->looked = nh_now(p) + CAP_LOOK;
    c->compared = nh_now(p) + ALL_READY;
    c->slotted = nh_now(p) + ALL_READY;
}

static void power(nh_part *p, void *state, bool on) {
    chip *c = state;
    if (!on)
        return;
    c->alerting = false;
    ship(p, c);
    plan(p, c);
}

static void wake(nh_part *p, void *state) {
    chip *c = state;
    nh_time now = nh_now(p);
    if (!c->running) {
        c->boots = nh_volts(p, PIN_TS1) > BOOT_VOLTS ? (uint8_t)(c->boots + 1) : 0;
        c->slotted = now + BOOT_POLL;
        if (c->boots >= BOOT_ROUNDS && !c->ruined)
            boot(p, c);
        plan(p, c);
        return;
    }
    if (now >= c->looked) {
        look_at_caps(p);
        c->looked = NH_NEVER;
    }
    if (now >= c->compared) {
        for (int set = 0; SETS > 1 && set < SETS; set++) {
            if (set_volts(p, set) >= SET_SHUT)
                continue;
            c->ruined = true;
            nh_note(p, "one set of cells fell below 3.6 V: it starts again only after all of them have been off");
            ship(p, c);
            plan(p, c);
            return;
        }
        compare(p, c);
        c->compared = now + COMPARE;
    }
    if (now >= c->slotted) {
        work(p, c);
        c->slotted = now + SLOT;
    }
    plan(p, c);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    chip *c = state;
    if (pin == PIN_ALERT && high && c->running && !c->alerting && nh_now(p) >= c->listens)
        raise(p, c, OVRD_ALERT);
}

static void stimulus(nh_part *p, void *state, int index, double value) {
    chip *c = state;
    if (index == STIM_UPSET && value > 0.5 && c->running)
        raise(p, c, DEVICE_XREADY);
}

/* ---------------------------------------------------------------- registers */

static uint8_t load_register(nh_part *p, const chip *c, unsigned at) {
    if (at == SYS_CTRL1 && !(c->regs[SYS_CTRL2] & CHG_ON) && nh_volts(p, PIN_CHG) > LOAD_VOLTS)
        return c->regs[at] | LOAD_PRESENT;
    if (at <= LAST)
        return c->regs[at];
    return at == ADCGAIN1    ? (GAIN - 365) >> 3 << 2
           : at == ADCGAIN2  ? ((GAIN - 365) & 7) << 5
           : at == ADCOFFSET ? OFFSET
                             : 0;
}

static void store(nh_part *p, chip *c, unsigned at, uint8_t v) {
    if (at == SYS_STAT) {
        c->regs[at] &= (uint8_t)~v;
        show_alert(p, c);
    } else if (at <= CELLBAL3) {
        int set = (int)(at - CELLBAL1);
        c->regs[at] = set < SETS ? v & 31 : 0;
        /* A cell whose bit goes is let go of at once; one whose bit comes waits for the next 250 ms. */
        if (set < SETS && c->drained[set] & ~v)
            shunt_cells(p, set, c->drained[set] &= v);
    } else if (at == SYS_CTRL1) {
        unsigned shut = v & (SHUT_A | SHUT_B);
        bool second = c->shutting == 1 && shut == SHUT_A;
        c->shutting = shut == SHUT_B && !(c->regs[at] & (SHUT_A | SHUT_B));
        if (v & 4)
            nh_fault(p, "SYS_CTRL1 bit 2 is reserved and must not be set");
        c->regs[at] = v & (ADC_EN | TEMP_SEL | SHUT_A | SHUT_B);
        if (second) {
            ship(p, c);
            plan(p, c);
            return;
        }
        bias(p, true, v & TEMP_SEL);
        draw(p, c);
    } else if (at == SYS_CTRL2) {
        /* A transistor stays open until the bit of its fault is cleared: so the datasheet asks for
         * it; what the chip does with a host that forgets it does not say. */
        unsigned faults = c->regs[SYS_STAT], off = 0;
        off |= faults & (OV | OVRD_ALERT | DEVICE_XREADY) ? CHG_ON : 0;
        off |= faults & (UV | OCD | SCD | OVRD_ALERT | DEVICE_XREADY) ? DSG_ON : 0;
        if (v & off)
            nh_note(p, "a transistor cannot be shut before the bit of its fault in SYS_STAT is cleared");
        c->regs[at] = (uint8_t)(v & ~off & ~28u);
        if (!(v & (CC_EN | CC_ONESHOT))) {
            c->counting = false;
        } else if (!c->counting) {
            c->counting = true;
            c->sum = 0;
            c->samples = c->cc_slot = 0;
        }
        drive_gates(p, c);
        draw(p, c);
    } else if (at <= CC_CFG) {
        if (at == PROTECT1 && v & 32)
            nh_fault(p, "PROTECT1 bit 5 is reserved and must not be set");
        c->regs[at] = at == PROTECT1 ? v & 0x9f : at == PROTECT2 ? v & 0x7f : at == PROTECT3 ? v & 0xf0 : v;
    }
}

/* ---------------------------------------------------------------------- bus */

static uint8_t crc8(uint8_t crc, uint8_t byte) {
    crc ^= byte;
    for (int i = 0; i < 8; i++)
        crc = (uint8_t)(crc << 1 ^ (crc & 128 ? 7 : 0));
    return crc;
}

static bool i2c_start(nh_part *p, void *state, int port, bool read) {
    chip *c = state;
    (void)port;
    if (!c->running || nh_now(p) < c->ready)
        return false;
    c->pointing = !read;
    c->checked = false;
    c->crc = crc8(0, (uint8_t)(ADDRESS << 1 | read));
    return true;
}

static bool i2c_write(nh_part *p, void *state, int port, uint8_t byte) {
    chip *c = state;
    (void)port;
    if (!c->running)
        return false;
    if (c->pointing) {
        c->pointing = false;
        c->pointer = byte;
        c->crc = crc8(c->crc, byte);
        return true;
    }
    if (CRC && !c->checked) {
        c->taken = byte;
        c->crc = crc8(c->crc, byte);
        c->checked = true;
        return true;
    }
    if (CRC) {
        bool right = byte == c->crc;
        c->checked = false;
        c->crc = 0;
        if (!right)
            return false;
        byte = c->taken;
    }
    store(p, c, c->pointer++, byte);
    return true;
}

static uint8_t i2c_read(nh_part *p, void *state, int port) {
    chip *c = state;
    (void)port;
    if (CRC && c->checked) {
        uint8_t crc = c->crc;
        c->checked = false;
        c->crc = 0;
        return crc;
    }
    uint8_t byte = load_register(p, c, c->pointer++);
    c->crc = crc8(c->crc, byte);
    c->checked = true;
    return byte;
}

const nh_model bq769x0 = {
    .name = "bq769x0",
    .state_size = sizeof(chip),
    .power = power,
    .wake = wake,
    .edge = edge,
    .stimulus = stimulus,
    .i2c_start = i2c_start,
    .i2c_write = i2c_write,
    .i2c_read = i2c_read,
};
