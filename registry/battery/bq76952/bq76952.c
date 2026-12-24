/* TI BQ76952, after its technical reference manual SLUUBY2B. The settings as they are after a
 * power-up stand in memory.csv, all of them, though not all do something here. */
#include "nh_math.h"
#include "nh_model.h"

typedef struct setting {
    const char *name;
    unsigned address, bytes, value;
} setting;

/* The first line of the table becomes a setting without bytes. */
#define name ""
#define address 0
#define bytes 0
#define value 0
#pragma GCC diagnostic push
#pragma GCC diagnostic ignored "-Wmissing-braces"
static const setting SETTINGS[] = {
#include "memory.csv"
};
#pragma GCC diagnostic pop
#undef name
#undef address
#undef bytes
#undef value

/* Settings that do something here. */
enum {
    MEMORY = 0x9180,
    CC_GAIN = 0x91a8,
    CAPACITY_GAIN = 0x91ac,
    VCELL_OFFSET = 0x91b0,
    BOARD_OFFSET = 0x91c8,
    TS1_OFFSET = 0x91ce,
    CC_DEADBAND = 0x922d,
    POWER_CONFIG = 0x9234,
    REG12_CONFIG = 0x9236,
    REG0_CONFIG = 0x9237,
    STACK_LIMIT = 0x9241,
    STACK_DELAY = 0x9243,
    SLEEP_CURRENT = 0x9248,
    SLEEP_PERIOD = 0x924a,
    WAKE_CURRENT = 0x924b,
    SLEEP_HYSTERESIS = 0x924d,
    CHARGER_VOLTAGE = 0x924e,
    CHARGER_DELTA = 0x9250,
    UNSEAL_KEYS = 0x9257,
    FULL_KEYS = 0x925b,
    ENABLED = 0x9261,
    CHG_PROTECTIONS = 0x9265,
    DSG_PROTECTIONS = 0x9269,
    ALARM_MASK = 0x926d,
    SF_MASK = 0x926f,
    BODY_DIODE = 0x9273,
    CUV_THRESHOLD = 0x9275,
    CUV_DELAY = 0x9276,
    COV_THRESHOLD = 0x9278,
    COV_DELAY = 0x9279,
    CUV_HYSTERESIS = 0x927b,
    COV_HYSTERESIS = 0x927c,
    OCC_THRESHOLD = 0x9280,
    OCC_DELAY = 0x9281,
    OCD1_THRESHOLD = 0x9282,
    OCD1_DELAY = 0x9283,
    OCD2_THRESHOLD = 0x9284,
    OCD2_DELAY = 0x9285,
    SCD_THRESHOLD = 0x9286,
    SCD_DELAY = 0x9287,
    OCC_RECOVERY = 0x9288,
    OCD3_THRESHOLD = 0x928a,
    OCD3_DELAY = 0x928c,
    OCD_RECOVERY = 0x928d,
    SCD_RECOVERY = 0x9294,
    OTC = 0x929a, /* and seven more, each with threshold, delay and recovery */
    RECOVERY_TIME = 0x92af,
    OCC_DELTA = 0x92b0,
    WATCHDOG_DELAY = 0x92b2,
    PF_ENABLED = 0x92c0,
    CFETOFF_PIN = 0x92fa,
    DFETOFF_PIN = 0x92fb,
    ALERT_PIN = 0x92fc,
    TS1_PIN = 0x92fd,
    HDQ_PIN = 0x9300,
    DCHG_PIN = 0x9301,
    DDSG_PIN = 0x9302,
    DA_CONFIG = 0x9303,
    VCELL_MODE = 0x9304,
    CC3_SAMPLES = 0x9307,
    FET_OPTIONS = 0x9308,
    PUMP_CONTROL = 0x9309,
    PRECHARGE_START = 0x930a,
    PRECHARGE_STOP = 0x930c,
    PREDISCHARGE_TIME = 0x930e,
    PREDISCHARGE_DELTA = 0x930f,
    DSG_CURRENT = 0x9310,
    CHG_CURRENT = 0x9312,
    BALANCING = 0x9335,
    BALANCE_COLDEST = 0x9336,
    BALANCE_HOTTEST = 0x9337,
    BALANCE_DIE = 0x9338,
    BALANCE_INTERVAL = 0x9339,
    BALANCE_CELLS = 0x933a,
    BALANCE_CHARGE = 0x933b, /* lowest voltage, and the difference to start and to stop at */
    BALANCE_RELAX = 0x933f,
    MANUFACTURING = 0x9343,
    MEMORY_END = 0x9345,
};

/* Direct commands. */
enum {
    CONTROL_STATUS = 0x00,
    SAFETY = 0x02, /* alert and status of A, B and C take turns */
    BATTERY_STATUS = 0x12,
    CELLS = 0x14,
    STACK = 0x34,
    PACK = 0x36,
    LD = 0x38,
    CC2 = 0x3a,
    SUBCOMMAND = 0x3e,
    BUFFER = 0x40,
    CHECKSUM = 0x60,
    LENGTH = 0x61,
    ALARM = 0x62,
    ALARM_RAW = 0x64,
    ALARM_ENABLE = 0x66,
    DIE = 0x68,
    TS1 = 0x70,
    FET_STATUS = 0x7f,
};

/* Safety, the bits of A, B and C one after the other. */
enum { CUV = 1 << 2, COV = 1 << 3, OCC = 1 << 4, OCD1 = 1 << 5, OCD2 = 1 << 6, SCD = 1 << 7 };
enum { UTC = 1 << 8, UTD = 1 << 9, UTINT = 1 << 10, OTC_ = 1 << 12, OTD = 1 << 13, OTINT = 1 << 14, OTF = 1 << 15 };
enum { HWDF = 1 << 17, PTO = 1 << 18, COVL = 1 << 20, OCDL = 1 << 21, SCDL = 1 << 22, OCD3 = 1 << 23 };
/* The transistors, as FET_STATUS has them. */
enum { CHG = 1, PCHG = 2, DSG = 4, PDSG = 8 };
/* FET_OPTIONS */
enum { SERIES = 1, SLEEP_CHG = 2, HOST_FETS = 4, FETS_CONTROLLED = 8, PREDISCHARGE = 16, OFF_AT_FIRST = 32 };
/* ALARM */
enum { SSBC = 1 << 15, SSA = 1 << 14, MASKED = 1 << 12, INITSTART = 1 << 10, INITCOMP = 1 << 9, FULLSCAN = 1 << 7 };
enum { XCHG = 1 << 6, XDSG = 1 << 5, SHUTV = 1 << 4, BALANCES = 1 << 2, ADSCAN = 1 << 1, WOKEN = 1 };
/* Functions of a pin, and how it drives. */
enum { ITS_OWN = 2, SENSOR = 3, ACTIVE_LOW = 0x80, FROM_REG1 = 0x20, PUSHES = 0x08 };
enum { SEALED = 3, UNSEALED = 2, FULL_ACCESS = 1 };

#define COMPARE (3300 * NH_US)
#define SHORT_COMPARE (50 * NH_US)
#define SCAN (63 * NH_MS)
#define QUARTER (250 * NH_MS)
#define SECOND NH_S
#define START_TIME (250 * NH_MS) /* 200 to 300 ms */
#define STEP 50.6                /* mV of the comparators for cells */
#define PUMP_VOLTS 11.0
#define PUMP_VOLTS_LOW 5.7
#define PRE_VOLTS 8.4
#define NORMAL_AMPS 286e-6
#define SLEEP_AMPS 41e-6
#define SHUTDOWN_AMPS 1e-6
#define WAKE_AT_LD 1.45
#define WAKE_AT_TS2 0.9
#define KEY_TIME (5 * NH_S)
#define TWICE_TIME (4 * NH_S)

enum { AT_COMPARE, AT_SHORT, AT_PAUSE, AT_SCAN, AT_QUARTER, AT_SECOND, JOBS };

typedef struct chip {
    uint8_t memory[MEMORY_END - MEMORY];
    uint8_t ram[128];
    uint8_t pointer;
    bool pointing;
    nh_time answered; /* when the subcommand under way is done */
    nh_time due[JOBS];
    bool asleep, configuring, down, started, sleep_allowed, reset;
    uint8_t access;
    uint16_t before; /* the last subcommand, and when it came */
    nh_time before_at, held_from;

    double cells[16], stack, pack, ld; /* mV */
    double charge;                     /* mA s */
    double cc1, cc1_sum, cc3;          /* mA */
    unsigned cc1_count;
    double die, coldest, hottest, mean, fet; /* C */
    bool has_cell, has_fet;

    uint32_t alerts, faults;
    uint16_t late[8];  /* rounds for which a comparator of A has seen it */
    uint8_t waits[24]; /* seconds until the fault */
    uint8_t heals[24]; /* seconds without the reason */
    uint8_t blocked;   /* transistors that the host keeps open */
    uint8_t tested;    /* transistors shut in the test mode */
    uint8_t fets;
    bool precharging;
    nh_time discharge_from; /* since when PDSG prepares for DSG */
    uint16_t manufacturing, alarm;

    uint16_t balanced, bypassed; /* the second: just now, not while cells are measured */
    bool by_host;
    uint16_t balance_left;
    uint32_t balance_time;
    uint32_t charge_time;
    uint16_t silent; /* seconds since the host was heard */
    uint8_t awake, rounds, low, scans;
} chip;

/* ------------------------------------------------------------------ settings */

static uint32_t raw(const chip *c, unsigned at, unsigned n) {
    uint32_t v = 0;
    while (n--)
        v = v << 8 | c->memory[at - MEMORY + n];
    return v;
}
static unsigned one(const chip *c, unsigned at) {
    return raw(c, at, 1);
}
static int signed_one(const chip *c, unsigned at) {
    return (int8_t)raw(c, at, 1);
}
static int two(const chip *c, unsigned at) {
    return (int16_t)raw(c, at, 2);
}
/* A binary floating-point number of 32 bits. */
static double real(const chip *c, unsigned at) {
    uint32_t v = raw(c, at, 4);
    double x = ((v & 0x7fffff) | 0x800000) / 8388608.0;
    for (int e = (int)(v >> 23 & 255) - 127; e; e += e < 0 ? 1 : -1)
        x *= e < 0 ? 0.5 : 2;
    return v >> 31 ? -x : x;
}
static bool used(const chip *c, unsigned cell) {
    unsigned mode = raw(c, VCELL_MODE, 2);
    return !mode || mode >> cell & 1;
}
/* What the user unit of a current is in mA, and that of a voltage in mV. */
static double user_amps(const chip *c) {
    static const double UNITS[] = {0.1, 1, 10, 100};
    return UNITS[one(c, DA_CONFIG) & 3];
}
static double user_volts(const chip *c) {
    return one(c, DA_CONFIG) & 4 ? 10 : 1;
}

/* Settings that switch on what this model does not do. */
static void leave_out(nh_part *p, chip *c) {
    if (one(c, ENABLED + 2) & (PTO | COVL | OCDL | SCDL) >> 16)
        nh_note(p, "the latches after several faults and the timeout of precharging are not simulated");
    if (raw(c, PF_ENABLED, 2) && c->manufacturing & 0x40)
        nh_note(p, "permanent failures are not simulated");
    if (one(c, REG0_CONFIG) & 1 && one(c, REG12_CONFIG) & 0x11)
        nh_note(p, "the regulator before REGIN is not simulated: feed REGIN with 5 V");
    static const uint16_t PINS[] = {CFETOFF_PIN, DFETOFF_PIN, ALERT_PIN, HDQ_PIN, DCHG_PIN, DDSG_PIN};
    for (unsigned i = 0; i < sizeof PINS / sizeof PINS[0]; i++) {
        unsigned how = one(c, PINS[i]) & 3;
        if (how == SENSOR || how == 1)
            nh_note(p, "pins other than TS1 to TS3 as thermistor or general output are not simulated");
    }
}

/* ------------------------------------------------------------------- results */

static void put(chip *c, unsigned at, double number) {
    int64_t v = (int64_t)(number + (number < 0 ? -0.5 : 0.5));
    v = v > 65535 ? 65535 : v < -32768 ? -32768 : v;
    c->ram[at] = (uint8_t)v;
    c->ram[at + 1] = (uint8_t)(v >> 8);
}
static unsigned get(const chip *c, unsigned at) {
    return c->ram[at] | (unsigned)c->ram[at + 1] << 8;
}
static void put_long(chip *c, unsigned at, uint32_t v) {
    for (unsigned i = 0; i < 4; i++)
        c->ram[at + i] = (uint8_t)(v >> 8 * i);
}

/* mV between SRP and SRN: more than 0 while charging. */
static double across(nh_part *p) {
    return (nh_volts(p, PIN_SRP) - nh_volts(p, PIN_SRN)) * 1000;
}
static double milliamps(nh_part *p, const chip *c) {
    double v = across(p);
    v = v > 200 ? 200 : v < -200 ? -200 : v;
    /* CC Gain is 7.4768 over the milliohms. */
    return v * real(c, CC_GAIN) / 7.4768 * 1000;
}

static double cell_of(nh_part *p, unsigned i) {
    static const uint8_t VC[] = {PIN_VC0, PIN_VC1,  PIN_VC2,  PIN_VC3,  PIN_VC4,  PIN_VC5,  PIN_VC6,  PIN_VC7, PIN_VC8,
                                 PIN_VC9, PIN_VC10, PIN_VC11, PIN_VC12, PIN_VC13, PIN_VC14, PIN_VC15, PIN_VC16};
    return (nh_volts(p, VC[i + 1]) - nh_volts(p, VC[i])) * 1000;
}
static void extremes(const chip *c, double *low, double *high) {
    *low = 1e9;
    *high = -1e9;
    for (unsigned i = 0; i < 16; i++) {
        if (!used(c, i))
            continue;
        *low = c->cells[i] < *low ? c->cells[i] : *low;
        *high = c->cells[i] > *high ? c->cells[i] : *high;
    }
}

static void scan(nh_part *p, chip *c) {
    double offset = two(c, VCELL_OFFSET) + 5 * nh_stimulus(p, STIM_DEVIATION), unit = user_volts(c);
    for (unsigned i = 0; i < 16; i++) {
        c->cells[i] = cell_of(p, i) + offset;
        put(c, CELLS + 2 * i, c->cells[i]);
    }
    c->stack = nh_volts(p, PIN_VC16) * 1000;
    c->pack = nh_volts(p, PIN_PACK) * 1000;
    c->ld = nh_volts(p, PIN_LD) * 1000;
    put(c, STACK, c->stack / unit);
    put(c, PACK, c->pack / unit);
    put(c, LD, c->ld / unit);
    if (c->scans < 3)
        c->scans++;
}

/* Semitec 103AT with the small pull-up, 204AP-2 with the large one; not by the polynomials. */
static bool thermistor(nh_part *p, chip *c, unsigned i, double *celsius) {
    static const uint8_t PINS[] = {PIN_TS1, PIN_TS2, PIN_TS3};
    unsigned how = one(c, TS1_PIN + i), up = how >> 6;
    if ((how & 3) != SENSOR || up > 1 || !(how >> 2 & 3))
        return false;
    double at = nh_volts(p, PINS[i]), rail = nh_volts(p, PIN_REG18);
    double ohms = (up ? 178526.0 : 18826.0) * at / (rail - at > 1e-4 ? rail - at : 1e-4);
    double nominal = up ? 200e3 : 10e3, beta = up ? 4261 : 3435;
    *celsius = 1 / (1 / 298.15 + nh_log(ohms > 1 ? ohms / nominal : 1 / nominal) / beta) - 273.15;
    *celsius += signed_one(c, TS1_OFFSET + i) / 10.0;
    return true;
}

static void temperatures(nh_part *p, chip *c) {
    unsigned cells = 0;
    double sum = 0;
    c->die = nh_ambient(p);
    c->has_fet = false;
    put(c, DIE, (c->die + 273.15) * 10);
    for (unsigned i = 0; i < 4; i++) {
        double t = c->die;
        unsigned what;
        if (i == 3) {
            if (!(one(c, DA_CONFIG) & 8))
                continue;
            what = one(c, DA_CONFIG) & 16 ? 3 : 1;
        } else {
            if (!thermistor(p, c, i, &t)) {
                unsigned how = one(c, TS1_PIN + i);
                static const uint8_t PINS[] = {PIN_TS1, PIN_TS2, PIN_TS3};
                put(c, TS1 + 2 * i, (how & 3) == SENSOR ? nh_volts(p, PINS[i]) * 1000 : 0);
                continue;
            }
            put(c, TS1 + 2 * i, (t + 273.15) * 10);
            what = one(c, TS1_PIN + i) >> 2 & 3;
        }
        if (what == 1) {
            c->coldest = cells && c->coldest < t ? c->coldest : t;
            c->hottest = cells && c->hottest > t ? c->hottest : t;
            sum += t;
            cells++;
        } else if (what == 3) {
            c->fet = c->has_fet && c->fet > t ? c->fet : t;
            c->has_fet = true;
        }
    }
    c->has_cell = cells;
    c->mean = cells ? sum / cells : 0;
}

/* --------------------------------------------------------------- transistors */

static void drive(nh_part *p, chip *c, uint8_t fets) {
    if ((fets ^ c->fets) & (CHG | DSG)) {
        nh_tune(p, ELEM_CHG_ON_CLOSED, fets & CHG);
        nh_tune(p, ELEM_CHG_OFF_CLOSED, !(fets & CHG));
        nh_tune(p, ELEM_DSG_ON_CLOSED, !!(fets & DSG));
        nh_tune(p, ELEM_DSG_OFF_CLOSED, !(fets & DSG));
    }
    if ((fets ^ c->fets) & (PCHG | PDSG)) {
        nh_tune(p, ELEM_PRE_CHG_VOLTS, fets & PCHG ? PRE_VOLTS : 0);
        nh_tune(p, ELEM_PRE_DSG_VOLTS, fets & PDSG ? PRE_VOLTS : 0);
    }
    c->fets = fets;
}

/* An output with the polarity and the strength that its setting asks for. */
static void signal(nh_part *p, chip *c, int pin, unsigned setting_, bool active) {
    unsigned how = one(c, setting_);
    if ((how & 3) != ITS_OWN) {
        nh_drive(p, pin, NH_Z);
        return;
    }
    bool high = active != !!(how & ACTIVE_LOW);
    if (how & PUSHES && !(how & FROM_REG1))
        nh_note(p, "an output that is driven high from REG18 is not simulated: it is left open, set it to REG1");
    nh_drive(p, pin, !high ? NH_LOW : how & PUSHES && how & FROM_REG1 ? NH_HIGH : NH_Z);
}
static bool asserted(nh_part *p, chip *c, int pin, unsigned setting_) {
    unsigned how = one(c, setting_);
    return (how & 3) == ITS_OWN && nh_level(p, pin) != !!(how & ACTIVE_LOW);
}

/* Which transistors may be shut now. `now` in mA. */
static void decide(nh_part *p, chip *c, double now) {
    unsigned options = one(c, FET_OPTIONS);
    if (c->configuring || c->down || !c->started || !(options & FETS_CONTROLLED)) {
        drive(p, c, 0);
        return;
    }
    uint32_t for_chg = c->faults & raw(c, CHG_PROTECTIONS, 3), for_dsg = c->faults & raw(c, DSG_PROTECTIONS, 3);
    bool automatic = c->manufacturing & 0x10;
    uint8_t wanted = automatic ? CHG | DSG : c->tested;
    uint8_t blocked = automatic ? c->blocked : 0;
    if (for_chg || asserted(p, c, PIN_CFETOFF, CFETOFF_PIN) || (c->asleep && !(options & SLEEP_CHG)))
        blocked |= CHG | PCHG;
    if (for_dsg || asserted(p, c, PIN_DFETOFF, DFETOFF_PIN))
        blocked |= DSG | PDSG;

    if (automatic && c->precharging && wanted & CHG)
        wanted = (uint8_t)((wanted & ~CHG) | PCHG);
    wanted &= (uint8_t)~blocked;
    if (automatic && options & PREDISCHARGE && wanted & DSG && !(c->fets & DSG)) {
        if (!(c->fets & PDSG))
            c->discharge_from = nh_now(p);
        double since = (double)(nh_now(p) - c->discharge_from) / (double)NH_MS;
        unsigned longest = one(c, PREDISCHARGE_TIME) * 10, delta = one(c, PREDISCHARGE_DELTA) * 10;
        bool there = delta && c->fets & PDSG && nh_volts(p, PIN_LD) * 1000 >= c->stack - delta;
        if (!there && !(longest && since >= longest))
            wanted = (uint8_t)((wanted & ~DSG) | PDSG);
    }
    /* Transistors in series: the one whose body diode carries the current is shut, too. */
    if (options & SERIES) {
        if (!(wanted & CHG) && wanted & (DSG | PDSG) && now < -two(c, BODY_DIODE))
            wanted |= CHG;
        if (!(wanted & DSG) && wanted & (CHG | PCHG) && now > two(c, BODY_DIODE))
            wanted |= DSG;
    }
    drive(p, c, wanted);
}

/* ---------------------------------------------------------------- protection */

static void alarms(nh_part *p, chip *c) {
    unsigned status = 0;
    if (c->faults >> 8)
        status |= SSBC;
    if (c->faults & 255)
        status |= SSA;
    if (c->alerts & raw(c, SF_MASK, 3))
        status |= MASKED;
    if (!(c->fets & CHG))
        status |= XCHG;
    if (!(c->fets & DSG))
        status |= XDSG;
    if (c->stack < two(c, STACK_LIMIT) * 10.0)
        status |= SHUTV;
    if (c->balanced)
        status |= BALANCES;
    status |= INITSTART | (c->started ? INITCOMP : 0) | (c->scans ? ADSCAN : 0) | (c->scans > 2 ? FULLSCAN : 0);
    put(c, ALARM_RAW, status);
    c->alarm |= (uint16_t)(status & get(c, ALARM_ENABLE));
    signal(p, c, PIN_ALERT, ALERT_PIN, c->alarm);
    signal(p, c, PIN_DCHG, DCHG_PIN, c->faults & raw(c, CHG_PROTECTIONS, 3));
    signal(p, c, PIN_DDSG, DDSG_PIN, c->faults & raw(c, DSG_PROTECTIONS, 3));
}

static void wake_up(nh_part *p, chip *c) {
    if (!c->asleep)
        return;
    c->asleep = false;
    c->awake = 0;
    /* Not only when the pause of its sleep is over. */
    c->due[AT_SCAN] = nh_now(p);
    if (c->ram[ALARM_ENABLE] & WOKEN)
        c->alarm |= WOKEN;
}

static void fail(nh_part *p, chip *c, unsigned bit, double now) {
    c->alerts &= ~(UINT32_C(1) << bit);
    c->faults |= UINT32_C(1) << bit;
    c->heals[bit] = 0;
    wake_up(p, c);
    decide(p, c, now);
    alarms(p, c);
}

/* A comparator of group A: `seen` for `rounds` of its period. */
static void compare(nh_part *p, chip *c, unsigned bit, bool seen, unsigned rounds, double now) {
    if (!(one(c, ENABLED) >> bit & 1) || !rounds || c->faults >> bit & 1) {
        c->late[bit] = 0;
        c->alerts &= ~(UINT32_C(1) << bit);
        return;
    }
    if (!seen) {
        c->late[bit] = 0;
        c->alerts &= ~(UINT32_C(1) << bit);
        return;
    }
    c->alerts |= UINT32_C(1) << bit;
    if (++c->late[bit] >= rounds)
        fail(p, c, bit, now);
}

static void comparators(nh_part *p, chip *c) {
    double low = 1e9, high = -1e9, now = milliamps(p, c), drop = across(p);
    for (unsigned i = 0; i < 16; i++) {
        double v = cell_of(p, i);
        if (!used(c, i))
            continue;
        low = v < low ? v : low;
        high = v > high ? v : high;
    }
    unsigned cuv = raw(c, CUV_DELAY, 2), cov = raw(c, COV_DELAY, 2);
    if (!c->bypassed) {
        compare(p, c, 2, low <= one(c, CUV_THRESHOLD) * STEP, cuv ? cuv + 2 : 0, now);
        compare(p, c, 3, high >= one(c, COV_THRESHOLD) * STEP, cov ? cov + 2 : 0, now);
    }
    unsigned occ = one(c, OCC_DELAY), ocd1 = one(c, OCD1_DELAY), ocd2 = one(c, OCD2_DELAY);
    compare(p, c, 4, drop > 2.0 * one(c, OCC_THRESHOLD), occ ? occ + 2 : 0, now);
    compare(p, c, 5, -drop > 2.0 * one(c, OCD1_THRESHOLD), ocd1 ? ocd1 + 2 : 0, now);
    compare(p, c, 6, -drop > 2.0 * one(c, OCD2_THRESHOLD), ocd2 ? ocd2 + 2 : 0, now);

    c->cc1_sum += now;
    c->cc1_count++;
    c->cc3 += (now - c->cc3) / (one(c, CC3_SAMPLES) ? one(c, CC3_SAMPLES) : 1);
    if (!c->asleep)
        put(c, CC2, now / user_amps(c));
    else if (now > two(c, WAKE_CURRENT) || now < -two(c, WAKE_CURRENT))
        wake_up(p, c);
    decide(p, c, now);
}

static void short_circuit(nh_part *p, chip *c) {
    static const uint16_t MILLIVOLTS[] = {10, 20, 40, 60, 80, 100, 125, 150, 175, 200, 250, 300, 350, 400, 450, 500};
    unsigned delay = one(c, SCD_DELAY);
    /* 1 is the fastest, 2 means 15 us. */
    unsigned rounds = 1 + (delay > 1 ? (delay - 1) * 15 / 50 : 0);
    compare(p, c, 7, -across(p) > MILLIVOLTS[one(c, SCD_THRESHOLD) & 15], rounds, milliamps(p, c));
}

/* A protection of the firmware, once a second. */
static void judge(nh_part *p, chip *c, unsigned bit, bool seen, unsigned seconds, bool healed) {
    uint32_t mask = UINT32_C(1) << bit;
    if (!(raw(c, ENABLED, 3) & mask)) {
        c->alerts &= ~mask;
        c->faults &= ~mask;
        return;
    }
    if (c->faults & mask) {
        c->heals[bit] = healed ? c->heals[bit] + 1 : 0;
        if (c->heals[bit] >= one(c, bit == 7 ? SCD_RECOVERY : RECOVERY_TIME))
            c->faults &= ~mask;
        return;
    }
    if (bit < 8)
        return;
    if (!seen) {
        c->waits[bit] = 0;
        c->alerts &= ~mask;
        return;
    }
    if (c->waits[bit]++ < seconds)
        c->alerts |= mask;
    else
        fail(p, c, bit, c->cc1);
}

static void protect(nh_part *p, chip *c) {
    double low, high, now = milliamps(p, c);
    extremes(c, &low, &high);
    judge(p, c, 2, false, 0, low > (one(c, CUV_THRESHOLD) + one(c, CUV_HYSTERESIS)) * STEP);
    judge(p, c, 3, false, 0, high < ((int)one(c, COV_THRESHOLD) - (int)one(c, COV_HYSTERESIS)) * STEP);
    judge(p, c, 4, false, 0, c->pack <= c->stack - two(c, OCC_DELTA) * 10.0 || c->cc1 <= two(c, OCC_RECOVERY));
    bool charged = c->cc1 >= two(c, OCD_RECOVERY);
    judge(p, c, 5, false, 0, charged);
    judge(p, c, 6, false, 0, charged);
    judge(p, c, 7, false, 0, !(c->alerts & SCD));
    judge(p, c, 23, c->cc1 <= two(c, OCD3_THRESHOLD) * user_amps(c), one(c, OCD3_DELAY), charged);

    /* OTC, OTD, OTF, OTINT, UTC, UTD and UTINT, three settings each. */
    static const uint8_t BITS[] = {12, 13, 15, 14, 8, 9, 10};
    for (unsigned i = 0; i < 7; i++) {
        unsigned at = OTC + 3 * i;
        bool fet = i == 2, inner = i == 3 || i == 6, there = fet ? c->has_fet : inner || c->has_cell;
        double t = fet ? c->fet : inner ? c->die : i < 4 ? c->hottest : c->coldest;
        int limit = fet ? (int)one(c, at) : signed_one(c, at);
        int back = fet ? (int)one(c, at + 2) : signed_one(c, at + 2);
        judge(p, c, BITS[i], there && (i < 4 ? t >= limit : t <= limit), one(c, at + 1), i < 4 ? t <= back : t >= back);
    }
    judge(p, c, 17, c->silent >= raw(c, WATCHDOG_DELAY, 2), 0, !c->silent);
    if (c->silent < 65535)
        c->silent++;
    decide(p, c, now);
}

/* ----------------------------------------------------------------- balancing */

static void close_bypass(nh_part *p, chip *c, uint16_t cells) {
#define CELL(n) nh_tune(p, ELEM_CELL##n##_CLOSED, cells >> (n - 1) & 1)
    if (cells == c->bypassed)
        return;
    CELL(1), CELL(2), CELL(3), CELL(4), CELL(5), CELL(6), CELL(7), CELL(8);
    CELL(9), CELL(10), CELL(11), CELL(12), CELL(13), CELL(14), CELL(15), CELL(16);
#undef CELL
    c->bypassed = cells;
}
static void bypass(nh_part *p, chip *c, uint16_t cells) {
    close_bypass(p, c, cells);
    c->balanced = cells;
}

static bool may_balance(const chip *c) {
    if (c->has_cell && (c->coldest < signed_one(c, BALANCE_COLDEST) || c->hottest > signed_one(c, BALANCE_HOTTEST)))
        return false;
    return c->die <= signed_one(c, BALANCE_DIE);
}

/* The highest cells, none beside another, whose voltage is `delta` mV above the lowest. */
static uint16_t choose(const chip *c, double low, double delta) {
    uint16_t cells = 0;
    for (unsigned n = 0; n < one(c, BALANCE_CELLS); n++) {
        int best = -1;
        for (int i = 0; i < 16; i++) {
            bool beside = (i > 0 && cells >> (i - 1) & 1) || (i < 15 && cells >> (i + 1) & 1);
            if (!used(c, (unsigned)i) || cells >> i & 1 || beside || c->cells[i] - low <= delta)
                continue;
            if (best < 0 || c->cells[i] > c->cells[best])
                best = i;
        }
        if (best < 0)
            break;
        cells |= (uint16_t)(1u << best);
    }
    return cells;
}

static void balance(nh_part *p, chip *c) {
    unsigned how = one(c, BALANCING);
    if (c->balanced)
        c->balance_time++;
    if (!may_balance(c)) {
        bypass(p, c, 0);
        return;
    }
    if (c->balanced && c->balance_left && --c->balance_left)
        return;
    double low, high;
    extremes(c, &low, &high);
    bool charging = c->cc1 > two(c, CHG_CURRENT) * user_amps(c);
    bool resting = !charging && c->cc1 > -two(c, DSG_CURRENT) * user_amps(c);
    bool on = !c->by_host && ((charging && how & 1) || (resting && how & 2)) && !(c->asleep && !(how & 4));
    unsigned at = charging ? BALANCE_CHARGE : BALANCE_RELAX;
    double delta = one(c, at + (c->balanced ? 3 : 2));
    if (on && low > two(c, at) && high - low > delta) {
        bypass(p, c, choose(c, low, one(c, at + 3)));
        c->balance_left = (uint16_t)one(c, BALANCE_INTERVAL);
        return;
    }
    c->by_host = false;
    bypass(p, c, 0);
}

/* --------------------------------------------------------------------- modes */

static void regulators(nh_part *p, unsigned how) {
    static const double VOLTS1[] = {1.84, 1.84, 1.84, 1.84, 2.55, 3.05, 3.36, 5.19};
    static const double VOLTS2[] = {1.84, 1.84, 1.84, 1.84, 2.55, 3.06, 3.38, 5.23};
    nh_tune(p, ELEM_REG1_VOLTS, VOLTS1[how >> 1 & 7]);
    nh_tune(p, ELEM_REG2_VOLTS, VOLTS2[how >> 5 & 7]);
    nh_tune(p, ELEM_ON1_VOLTS, how & 1 ? 3 : 0);
    nh_tune(p, ELEM_ON2_VOLTS, how & 16 ? 3 : 0);
    nh_tune(p, ELEM_REST1_CLOSED, !(how & 1));
    nh_tune(p, ELEM_REST2_CLOSED, !(how & 16));
}

static void pull_ups(nh_part *p, chip *c) {
    static const uint16_t RON[] = {ELEM_TS1_UP_RON, ELEM_TS2_UP_RON, ELEM_TS3_UP_RON};
    static const uint16_t CLOSED[] = {ELEM_TS1_UP_CLOSED, ELEM_TS2_UP_CLOSED, ELEM_TS3_UP_CLOSED};
    for (unsigned i = 0; i < 3; i++) {
        unsigned how = one(c, TS1_PIN + i), up = how >> 6;
        nh_tune(p, RON[i], up == 1 ? 178526 : 18826);
        nh_tune(p, CLOSED[i], !c->down && (how & 3) == SENSOR && up < 2);
    }
}

/* The firmware starts, after a reset or when the settings have been changed. */
static void start(nh_part *p, chip *c) {
    nh_time now = nh_now(p);
    c->started = c->asleep = c->precharging = c->has_cell = c->has_fet = c->by_host = false;
    c->alerts = c->faults = 0;
    for (unsigned i = 0; i < 24; i++)
        c->waits[i] = c->heals[i] = 0;
    for (unsigned i = 0; i < 8; i++)
        c->late[i] = 0;
    c->tested = 0;
    c->blocked = one(c, FET_OPTIONS) & OFF_AT_FIRST ? 15 : 0;
    c->sleep_allowed = raw(c, POWER_CONFIG, 2) & 0x100;
    c->manufacturing = (uint16_t)raw(c, MANUFACTURING, 2);
    c->cc1_sum = c->cc1 = c->cc3 = 0;
    c->cc1_count = 0;
    c->silent = 0;
    c->awake = c->rounds = c->low = c->scans = 0;
    c->balance_time = 0;
    bypass(p, c, 0);
    put(c, ALARM_ENABLE, raw(c, ALARM_MASK, 2));
    bool pump = one(c, PUMP_CONTROL) & 1;
    nh_tune(p, ELEM_PUMP_VOLTS, !pump ? 0 : one(c, PUMP_CONTROL) & 2 ? PUMP_VOLTS_LOW : PUMP_VOLTS);
    regulators(p, one(c, REG12_CONFIG));
    pull_ups(p, c);
    nh_load(p, PIN_BAT, NORMAL_AMPS);
    for (unsigned i = 0; i < JOBS; i++)
        c->due[i] = now + START_TIME;
    leave_out(p, c);
}

static void reset(nh_part *p, chip *c) {
    for (unsigned i = 0; i < sizeof c->memory; i++)
        c->memory[i] = 0;
    for (unsigned i = 1; i < sizeof SETTINGS / sizeof SETTINGS[0]; i++)
        for (unsigned k = 0; k < SETTINGS[i].bytes; k++)
            c->memory[SETTINGS[i].address - MEMORY + k] = (uint8_t)(SETTINGS[i].value >> 8 * k);
    for (unsigned i = 0; i < sizeof c->ram; i++)
        c->ram[i] = 0;
    c->access = FULL_ACCESS;
    c->reset = true;
    c->configuring = c->down = c->pointing = false;
    c->answered = 0;
    c->before = 0;
    c->alarm = 0;
    c->charge = 0;
    c->charge_time = 0;
    nh_tune(p, ELEM_LD_DOWN_CLOSED, 0);
    nh_tune(p, ELEM_TS2_HOLD_CLOSED, 0);
    start(p, c);
}

static void shut_down(nh_part *p, chip *c) {
    bypass(p, c, 0);
    drive(p, c, 0);
    c->down = true;
    regulators(p, 0);
    pull_ups(p, c);
    nh_tune(p, ELEM_PUMP_VOLTS, 0);
    nh_tune(p, ELEM_LD_DOWN_CLOSED, 1);
    nh_tune(p, ELEM_TS2_HOLD_CLOSED, 1);
    nh_drive(p, PIN_ALERT, NH_Z);
    nh_drive(p, PIN_DCHG, NH_Z);
    nh_drive(p, PIN_DDSG, NH_Z);
    nh_load(p, PIN_BAT, SHUTDOWN_AMPS);
    for (unsigned i = 0; i < JOBS; i++)
        c->due[i] = NH_NEVER;
    c->due[AT_QUARTER] = nh_now(p) + QUARTER;
}

static bool charger(const chip *c) {
    return c->pack >= c->stack + two(c, CHARGER_DELTA) * 10.0;
}

static void sleep_or_wake(nh_part *p, chip *c) {
    double quiet = two(c, SLEEP_CURRENT);
    bool still = c->cc1 < quiet && c->cc1 > -quiet;
    bool stays = charger(c) && c->stack < two(c, CHARGER_VOLTAGE) * 10.0;
    if (c->asleep) {
        bool look = ++c->rounds >= one(c, SLEEP_PERIOD);
        c->rounds = look ? 0 : c->rounds;
        if ((look && !still) || stays || !c->sleep_allowed)
            wake_up(p, c);
    } else {
        c->awake = c->awake < 255 ? c->awake + 1 : 255;
        if (c->sleep_allowed && still && !stays && c->awake > one(c, SLEEP_HYSTERESIS) && !c->faults) {
            c->asleep = true;
            c->rounds = 0;
        }
    }
    nh_load(p, PIN_BAT, c->asleep ? SLEEP_AMPS : NORMAL_AMPS);
}

static void quarter(nh_part *p, chip *c) {
    if (c->down) {
        if (nh_volts(p, PIN_LD) > WAKE_AT_LD || nh_volts(p, PIN_TS2) < WAKE_AT_TS2)
            reset(p, c);
        return;
    }
    if (nh_level(p, PIN_RST_SHUT) && nh_now(p) - c->held_from >= SECOND) {
        shut_down(p, c);
        return;
    }
    if (c->cc1_count) {
        c->cc1 = c->cc1_sum / c->cc1_count;
        c->cc1_sum = 0;
        c->cc1_count = 0;
        /* The deadband is one of the counter, 234 nV a step. */
        double band = one(c, CC_DEADBAND) * 234e-6 * real(c, CC_GAIN) / 7.4768 * 1000;
        if (c->cc1 > band || c->cc1 < -band)
            c->charge += c->cc1 / 4 * real(c, CAPACITY_GAIN) / real(c, CC_GAIN) / 298261.6178;
    }
    double low, high;
    extremes(c, &low, &high);
    if (low < two(c, PRECHARGE_START))
        c->precharging = true;
    else if (low >= two(c, PRECHARGE_STOP))
        c->precharging = false;
    temperatures(p, c);
    alarms(p, c);
}

static void second(nh_part *p, chip *c) {
    c->charge_time++;
    protect(p, c);
    balance(p, c);
    sleep_or_wake(p, c);
    c->low = c->stack < two(c, STACK_LIMIT) * 10.0 && !charger(c) ? c->low + 1 : 0;
    if (c->low > one(c, STACK_DELAY))
        shut_down(p, c);
}

static void plan(nh_part *p, chip *c) {
    nh_time first = NH_NEVER;
    for (unsigned i = 0; i < JOBS; i++)
        first = c->due[i] < first ? c->due[i] : first;
    nh_wake_at(p, first);
}

static bool comes(nh_part *p, chip *c, unsigned job, nh_time period) {
    if (nh_now(p) < c->due[job])
        return false;
    c->due[job] += period;
    return true;
}

/* --------------------------------------------------------------- subcommands */

static uint8_t checksum(const chip *c, unsigned n) {
    unsigned sum = c->ram[SUBCOMMAND] + c->ram[SUBCOMMAND + 1];
    for (unsigned i = 0; i < n; i++)
        sum += c->ram[BUFFER + i];
    return (uint8_t)~sum;
}

static void status5(nh_part *p, chip *c) {
    double low, high, sum = 0;
    extremes(c, &low, &high);
    for (unsigned i = 0; i < 16; i++)
        sum += used(c, i) ? c->cells[i] : 0;
    /* A step is 5/3 of the first reference over 32768. */
    put(c, BUFFER, nh_volts(p, PIN_REG18) / (5 * 1.212 / 3 / 32768));
    put(c, BUFFER + 4, high);
    put(c, BUFFER + 6, low);
    put(c, BUFFER + 8, sum / 10);
    put(c, BUFFER + 10, c->has_cell ? (c->mean + 273.15) * 10 : 0);
    put(c, BUFFER + 12, c->has_fet ? (c->fet + 273.15) * 10 : 0);
    put(c, BUFFER + 14, c->has_cell ? (c->hottest + 273.15) * 10 : 0);
    put(c, BUFFER + 16, c->has_cell ? (c->coldest + 273.15) * 10 : 0);
    put(c, BUFFER + 18, c->has_cell ? (c->mean + 273.15) * 10 : 0);
    put(c, BUFFER + 20, c->cc3 / user_amps(c));
    put(c, BUFFER + 22, c->cc1 / user_amps(c));
    /* 29.56 nV a step. */
    int32_t counts = (int32_t)(across(p) / 29.56e-6);
    put_long(c, BUFFER + 24, (uint32_t)counts);
    put_long(c, BUFFER + 28, (uint32_t)counts);
}

/* Charge in user ampere-hours, a whole number and what is above it; it begins with a half. */
static void status6(chip *c) {
    double hours = c->charge / 3600 / user_amps(c) + 0.5;
    int32_t whole = (int32_t)hours;
    if (hours < whole)
        whole--;
    put_long(c, BUFFER, (uint32_t)whole);
    put_long(c, BUFFER + 4, (uint32_t)((hours - whole) * 4294967295.0));
    put_long(c, BUFFER + 8, c->charge_time);
}

static uint16_t manufacturing(const chip *c) {
    unsigned tests = (c->tested & PDSG ? 32 : 0) | (c->tested & DSG ? 4 : 0) | (c->tested & CHG ? 2 : 0) |
                     (c->tested & PCHG ? 1 : 0);
    return (uint16_t)((c->manufacturing & 0xd0) | tests);
}

static void toggle(chip *c, uint8_t fet) {
    if (!(c->manufacturing & 0x10))
        c->tested ^= fet;
}
static void block(chip *c, uint8_t fets, bool replace) {
    unsigned options = one(c, FET_OPTIONS);
    if (options & HOST_FETS || c->access != SEALED)
        c->blocked = replace ? fets : c->blocked | fets;
}

/* Whether the last one was `word`, too, not longer ago than `most`. */
static bool follows(nh_part *p, const chip *c, uint16_t word, nh_time most) {
    return c->before == word && nh_now(p) - c->before_at <= most;
}

/* Keys: two words, one after the other. */
static void keys(nh_part *p, chip *c, uint16_t word) {
    if (c->access == SEALED && word == raw(c, UNSEAL_KEYS + 2, 2) &&
        follows(p, c, (uint16_t)raw(c, UNSEAL_KEYS, 2), KEY_TIME))
        c->access = UNSEALED;
    else if (c->access == UNSEALED && word == raw(c, FULL_KEYS + 2, 2) &&
             follows(p, c, (uint16_t)raw(c, FULL_KEYS, 2), KEY_TIME))
        c->access = FULL_ACCESS;
}

/* Returns the microseconds that it takes, and in `n` the bytes that it answers. */
static unsigned obey(nh_part *p, chip *c, uint16_t word, unsigned *n) {
    bool open = c->access != SEALED;
    *n = 0;
    keys(p, c, word);
    if (word >= MEMORY && word < MEMORY_END) {
        if (!open)
            return 50;
        for (unsigned i = 0; i < 32; i++)
            c->ram[BUFFER + i] = word + i < MEMORY_END ? c->memory[word + i - MEMORY] : 0;
        *n = 32;
        return 660;
    }
    switch (word) {
    case 0x0001: /* taken from the 0x7694 that SLUAA11B shows for the BQ76942 */
        put(c, BUFFER, 0x7695);
        *n = 2;
        return 400;
    case 0x0010:
        if (follows(p, c, word, TWICE_TIME) || open)
            shut_down(p, c);
        return 500;
    case 0x0012:
        if (open)
            reset(p, c);
        return 500;
    case 0x001c:
        toggle(c, open ? PDSG : 0);
        return 550;
    case 0x001e:
        toggle(c, open ? PCHG : 0);
        return 900;
    case 0x001f:
        toggle(c, open ? CHG : 0);
        return 550;
    case 0x0020:
        toggle(c, open ? DSG : 0);
        return 550;
    case 0x0022:
        c->manufacturing ^= open ? 0x10 : 0;
        return 500;
    case 0x0024:
        c->manufacturing ^= open ? 0x40 : 0;
        return 500;
    case 0x0030:
        c->access = SEALED;
        c->manufacturing = (uint16_t)raw(c, MANUFACTURING, 2);
        return 500;
    case 0x0057:
        put(c, BUFFER, manufacturing(c));
        *n = 2;
        return 605;
    case 0x0075:
        status5(p, c);
        *n = 32;
        return 660;
    case 0x0076:
        status6(c);
        *n = 32;
        return 660;
    case 0x0082:
        c->charge = 0;
        c->charge_time = 0;
        return 600;
    case 0x0083:
        put(c, BUFFER, c->balanced);
        *n = 2;
        return 560;
    case 0x0085:
        put(c, BUFFER, c->balance_time);
        *n = 2;
        return 575;
    case 0x0090:
        if (c->access != FULL_ACCESS)
            return 50;
        c->configuring = true;
        bypass(p, c, 0);
        decide(p, c, 0);
        for (unsigned i = 0; i < JOBS; i++)
            c->due[i] = NH_NEVER;
        return 2000;
    case 0x0092:
        if (c->configuring) {
            c->configuring = false;
            c->reset = false;
            start(p, c);
        }
        return 1000;
    case 0x0093:
        block(c, DSG | PDSG, false);
        return 550;
    case 0x0094:
        block(c, CHG | PCHG, false);
        return 550;
    case 0x0095:
        block(c, 15, false);
        return 550;
    case 0x0096:
        block(c, 0, true);
        return 500;
    case 0x0097:
    case 0x0098:
        return 495;
    case 0x0099:
        c->sleep_allowed = true;
        return 500;
    case 0x009a:
        c->sleep_allowed = false;
        wake_up(p, c);
        return 500;
    default:
        if (word && word != raw(c, UNSEAL_KEYS, 2) && word != raw(c, UNSEAL_KEYS + 2, 2) &&
            word != raw(c, FULL_KEYS, 2))
            nh_note(p, "subcommand 0x%04x is not simulated", (unsigned)word);
        return 500;
    }
}

static void command(nh_part *p, chip *c) {
    uint16_t word = (uint16_t)get(c, SUBCOMMAND);
    unsigned n = 0, micros;
    if (c->down)
        return;
    micros = obey(p, c, word, &n);
    if (c->down)
        return;
    c->before = word;
    c->before_at = nh_now(p);
    c->ram[SUBCOMMAND] = (uint8_t)word;
    c->ram[SUBCOMMAND + 1] = (uint8_t)(word >> 8);
    c->ram[LENGTH] = (uint8_t)(n + 4);
    c->ram[CHECKSUM] = checksum(c, n);
    c->answered = nh_now(p) + micros * NH_US;
    if (!c->configuring && c->started)
        decide(p, c, milliamps(p, c));
}

/* Checksum and length have come: the buffer goes where the subcommand says. */
static void take(nh_part *p, chip *c) {
    unsigned word = get(c, SUBCOMMAND), n = c->ram[LENGTH] - 4u;
    if (n < 1 || n > 32 || c->ram[CHECKSUM] != checksum(c, n)) {
        nh_note(p, "checksum or length of the data for 0x%04x is wrong: it is not taken", word);
        return;
    }
    if (word >= MEMORY && word + n <= MEMORY_END) {
        if (c->access != FULL_ACCESS)
            return;
        if (!c->configuring)
            nh_fault(p, "a setting is written outside of CONFIG_UPDATE, which may have unexpected consequences");
        for (unsigned i = 0; i < n; i++)
            c->memory[word + i - MEMORY] = c->ram[BUFFER + i];
        return;
    }
    if (word == 0x0083 && !(one(c, BALANCING) & 16)) {
        uint16_t cells = (uint16_t)get(c, BUFFER);
        c->by_host = cells;
        c->balance_left = (uint16_t)one(c, BALANCE_INTERVAL);
        c->balance_time = 0;
        bypass(p, c, may_balance(c) && !c->configuring ? cells : 0);
    } else if (word == 0x0097) {
        unsigned off = c->ram[BUFFER];
        block(c, (off & 1 ? DSG : 0) | (off & 2 ? PDSG : 0) | (off & 4 ? CHG : 0) | (off & 8 ? PCHG : 0), true);
    } else if (word == 0x0098) {
        regulators(p, c->ram[BUFFER]);
    }
    if (!c->configuring && c->started)
        decide(p, c, milliamps(p, c));
}

/* ----------------------------------------------------------------- callbacks */

static void power(nh_part *p, void *state, bool on) {
    if (!on)
        return;
    reset(p, state);
    plan(p, state);
}

static void wake(nh_part *p, void *state) {
    chip *c = state;
    if (c->down) {
        c->due[AT_QUARTER] = nh_now(p) + QUARTER;
        quarter(p, c);
        plan(p, c);
        return;
    }
    if (!c->started) {
        scan(p, c);
        temperatures(p, c);
        c->started = true;
    }
    bool shorts = one(c, ENABLED) & SCD;
    if (!shorts)
        c->due[AT_SHORT] = NH_NEVER;
    if (nh_now(p) >= c->due[AT_SHORT]) {
        c->due[AT_SHORT] = nh_now(p) + SHORT_COMPARE;
        short_circuit(p, c);
    }
    if (comes(p, c, AT_PAUSE, SCAN))
        close_bypass(p, c, 0);
    if (comes(p, c, AT_COMPARE, COMPARE))
        comparators(p, c);
    if (comes(p, c, AT_SCAN, c->asleep ? one(c, SLEEP_PERIOD) * SECOND : SCAN)) {
        scan(p, c);
        close_bypass(p, c, c->balanced);
        /* The cells are measured without the current of the balancing in their resistors. */
        c->due[AT_PAUSE] = c->due[AT_SCAN] - 2 * COMPARE;
    }
    if (comes(p, c, AT_QUARTER, QUARTER))
        quarter(p, c);
    if (comes(p, c, AT_SECOND, SECOND))
        second(p, c);
    plan(p, c);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    chip *c = state;
    /* RST_SHUT starts the firmware anew and leaves the transistors as they are; after a second
     * it shuts everything down. That the settings survive the first is what "partial reset" is
     * taken to mean here: the manual does not say. */
    if (pin == PIN_RST_SHUT) {
        if (high && !c->down) {
            c->held_from = nh_now(p);
            start(p, c);
            plan(p, c);
        }
        return;
    }
    if (!c->down && (pin == PIN_CFETOFF || pin == PIN_DFETOFF) && c->started)
        decide(p, c, milliamps(p, c));
}

static bool i2c_start(nh_part *p, void *state, int port, bool read) {
    chip *c = state;
    (void)p, (void)port;
    if (c->down)
        return false;
    c->pointing = !read;
    return true;
}

static bool i2c_write(nh_part *p, void *state, int port, uint8_t byte) {
    chip *c = state;
    (void)port;
    c->silent = 0;
    if (c->pointing) {
        c->pointing = false;
        c->pointer = byte & 127;
        return byte < 128;
    }
    uint8_t at = c->pointer;
    c->pointer = (at + 1) & 127;
    if (at == ALARM || at == ALARM + 1) {
        c->alarm &= (uint16_t) ~(byte << (at == ALARM ? 0 : 8));
        alarms(p, c);
        return true;
    }
    if (at != ALARM_ENABLE && at != ALARM_ENABLE + 1 && (at < SUBCOMMAND || at > LENGTH))
        return true;
    c->ram[at] = byte;
    if (at == SUBCOMMAND + 1)
        command(p, c);
    else if (at == LENGTH)
        take(p, c);
    plan(p, c);
    return true;
}

static unsigned battery_status(const chip *c) {
    return (c->asleep ? 0x8000u : 0) | (c->faults ? 0x0800u : 0) | (unsigned)c->access << 8 |
           (c->manufacturing & 0x80 ? 0 : 0x80u) | (c->reset ? 8u : 0) | (c->sleep_allowed ? 4u : 0) |
           (c->precharging ? 2u : 0) | (c->configuring ? 1u : 0);
}

static uint8_t i2c_read(nh_part *p, void *state, int port) {
    chip *c = state;
    (void)port;
    uint8_t at = c->pointer;
    c->pointer = (at + 1) & 127;
    c->silent = 0;
    if (at >= SAFETY && at < SAFETY + 6) {
        unsigned group = (at - SAFETY) / 2u;
        return (uint8_t)((at & 1 ? c->faults : c->alerts) >> 8 * group);
    }
    if (at == BATTERY_STATUS || at == BATTERY_STATUS + 1)
        return (uint8_t)(battery_status(c) >> 8 * (at - BATTERY_STATUS));
    if (at == ALARM || at == ALARM + 1)
        return (uint8_t)(c->alarm >> 8 * (at - ALARM));
    if (at == FET_STATUS)
        return (uint8_t)(c->fets | (c->faults & raw(c, CHG_PROTECTIONS, 3) ? 16 : 0) |
                         (c->faults & raw(c, DSG_PROTECTIONS, 3) ? 32 : 0) | (c->alarm ? 64 : 0));
    if ((at == SUBCOMMAND || at == SUBCOMMAND + 1) && nh_now(p) < c->answered)
        return 0xff;
    return c->ram[at];
}

const nh_model bq76952 = {
    .name = "bq76952",
    .state_size = sizeof(chip),
    .power = power,
    .wake = wake,
    .edge = edge,
    .i2c_start = i2c_start,
    .i2c_write = i2c_write,
    .i2c_read = i2c_read,
};
