/* Micro Crystal RV-3028-C7, after its application manual rev. 1.1.
 *
 * It has two supplies, so it is a part without one here: it looks at both every millisecond. What its EEPROM
 * holds stays when both are gone. The calibration of the factory is 0 here, and its crystal then goes right. */
#include "nh_model.h"
#include <string.h>

enum { SECONDS, MINUTES, HOURS, WEEKDAY, DATE, MONTH, YEAR, ALARM, TIMER = 0x0a, COUNT = 0x0c, STATUS = 0x0e };
enum { CONTROL1 = 0x0f, CONTROL2, GENERAL, MASK, EVENT, STAMP, UNIX = 0x1b, PASSWORD = 0x21, EEADDR = 0x25 };
enum { EEDATA = 0x26, EECMD, ID, FACTORY = 0x2b, EEPWE = 0x30, EEPW, CLOCK = 0x35, OFFSET, BACKUP, REGISTERS = 0x40 };
enum { BUSY = 0x80, CLKF = 0x40, BSF = 0x20, UF = 0x10, TF = 0x08, AF = 0x04, EVF = 0x02, PORF = 0x01 };
enum { TRPT = 0x80, WADA = 0x20, USEL = 0x10, EERD = 0x08, TE = 0x04 };
enum { TSE = 0x80, CLKIE = 0x40, UIE = 0x20, TIE = 0x10, AIE = 0x08, EIE = 0x04, TWELVE = 0x02, RESET = 0x01 };
enum { CEIE = 0x08, CAIE = 0x04, CTIE = 0x02, CUIE = 0x01 };
enum { EHL = 0x40, TSR = 0x04, TSOW = 0x02, TSS = 0x01 };
enum { CLKOE = 0x80, PORIE = 0x08, BSIE = 0x40, TCE = 0x20, OFF = 0x80 };
enum { FIRST = 1, UPDATE = 0x11, REFRESH, WRITE = 0x21, READ }; /* what the EEPROM does; FIRST at power-up */
enum { USER = 0x2b };                                           /* bytes of the EEPROM that are the user's */

#define LEAST 0.8             /* V, below which everything is forgotten */
#define STARTS 1.3            /* V, from which the crystal starts */
#define THRESHOLD 2.0         /* V at VDD, of the level switching mode */
#define ANSWERS (134 * NH_MS) /* the start takes 200 ms with the first reading of the EEPROM, 66 ms */
#define FIRST_READ (66 * NH_MS)
#define PATIENCE (950 * NH_MS)
#define EVERY NH_MS

typedef enum { DEAD, STARTING, RUNNING } life;

typedef struct clock {
    uint8_t reg[REGISTERS], eeprom[REGISTERS], at;
    life life;
    bool backed;  /* lives on VBACKUP */
    bool open;    /* somebody reads or writes, and the calendar stands still */
    bool pending; /* a second that has to wait for that */
    bool renews;  /* UNIX is being written */
    bool commanded, matched, primed;
    uint8_t job, job_at, job_data; /* of the EEPROM */
    uint8_t seen;                  /* samples of EVI running that were active */
    bool event;                    /* the level of EVI at the last look */
    nh_time ready, second, done, limit;
    nh_time countdown, timer_pulse, update_pulse, sample; /* NH_NEVER: none */
    uint8_t shadow;
    int wave, charger; /* as they were set last */
} clock;

/* What can be written; the rest reads 0. */
static const uint8_t mask[REGISTERS] = {0x7f, 0x7f, 0x3f, 0x07, 0x3f, 0x1f, 0xff, 0xff, 0xbf, 0xbf, 0xff, 0x0f, 0,
                                        0,    0x7f, 0xbf, 0xfe, 0x7f, 0x0f, 0x73, 0,    0,    0,    0,    0,    0,
                                        0,    0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff,
                                        0xff, 0,    0,    0,    0,    0,    0,    0,    0,    0xff, 0xff, 0xff, 0xff,
                                        0xff, 0xcf, 0xff, 0xff, 0,    0,    0,    0,    0,    0,    0,    0};

static int number(uint8_t bcd) {
    return (bcd >> 4) * 10 + (bcd & 15);
}
static uint8_t bcd(int n) {
    return (uint8_t)(n / 10 << 4 | n % 10);
}

/* With the correction of the EEPROM, two's complement of 9 bits, 0.9537 ppm each. */
static nh_time seconds(nh_part *p, const clock *c, double s) {
    int offset = c->reg[OFFSET] << 1 | c->reg[BACKUP] >> 7;
    offset -= offset > 255 ? 512 : 0;
    return (nh_time)(s * (double)NH_S * (1 - 1e-6 * nh_stimulus(p, STIM_DRIFT) - offset / (16384.0 * 64)));
}

static bool switches(const clock *c) {
    return c->reg[BACKUP] & 0x04;
}
static bool by_level(const clock *c) {
    return (c->reg[BACKUP] & 0x0c) == 0x0c;
}

static bool locked(const clock *c) {
    return c->reg[EEPWE] == 255 && memcmp(&c->reg[PASSWORD], &c->reg[EEPW], 4) != 0;
}

/* An hour as it stands in a register, 0 to 23, and back. */
static int hour(uint8_t r, bool twelve) {
    return twelve ? number(r & 0x1f) % 12 + (r & 0x20 ? 12 : 0) : number(r & 0x3f);
}
static uint8_t as_hour(int h, bool twelve) {
    return twelve ? (uint8_t)((h >= 12 ? 0x20 : 0) | bcd((h + 11) % 12 + 1)) : bcd(h);
}

static nh_time step(nh_part *p, const clock *c) {
    static const double length[4] = {1 / 4096.0, 1 / 64.0, 1, 60};
    return seconds(p, c, length[c->reg[CONTROL1] & 3]);
}

static int preset(const clock *c) {
    return c->reg[TIMER] | c->reg[TIMER + 1] << 8;
}

/* The count as it is now, into the registers that show it. */
static void count(nh_part *p, clock *c) {
    if (c->countdown == NH_NEVER)
        return;
    nh_time rest = c->countdown - nh_now(p), one = step(p, c);
    int n = (int)((rest + one - 1) / one);
    c->reg[COUNT] = (uint8_t)n;
    c->shadow = (uint8_t)(n >> 8);
}

/* An interrupt also starts the wave, if both are wanted. */
static void starts_wave(clock *c, uint8_t enabled, uint8_t wanted) {
    if (c->reg[CONTROL2] & enabled && c->reg[MASK] & wanted && c->reg[CONTROL2] & CLKIE && !c->backed)
        c->reg[STATUS] |= CLKF;
}

static void show(nh_part *p, clock *c) {
    static const int hertz[6] = {32768, 8192, 1024, 64, 32, 1};
    const uint8_t *r = c->reg;
    uint8_t status = r[STATUS], enabled = r[CONTROL2];
    bool timer = c->timer_pulse != NH_NEVER && enabled & TIE, alive = c->life == RUNNING;
    bool low = timer || (c->update_pulse != NH_NEVER && enabled & UIE) || (status & AF && enabled & AIE) ||
               (status & EVF && enabled & EIE) || (status & BSF && r[BACKUP] & BSIE) ||
               (status & PORF && r[CLOCK] & PORIE);
    nh_drive(p, PIN_INT, alive && low ? NH_LOW : NH_Z);
    /* -1: low, -2: high, -3: nothing */
    int fd = r[CLOCK] & 7, wave = -1;
    if (c->life == DEAD)
        wave = -3;
    else if (c->life == STARTING || c->job == FIRST)
        wave = c->life == STARTING ? -1 : hertz[0];
    else if (!c->backed && fd == 6 && r[CLOCK] & CLKOE)
        wave = timer ? -1 : -2;
    else if (!c->backed && fd < 6 && (r[CLOCK] & CLKOE || status & CLKF))
        wave = hertz[fd];
    if (wave != c->wave) {
        if (wave > 0)
            nh_pwm(p, PIN_CLKOUT, wave == hertz[0] ? wave : wave * (double)NH_S / (double)seconds(p, c, 1), 0.5);
        else
            nh_drive(p, PIN_CLKOUT, wave == -1 ? NH_LOW : wave == -2 ? NH_HIGH : NH_Z);
        c->wave = wave;
    }
    double amps = c->life == DEAD ? 0 : !switches(c) ? 45e-9 : by_level(c) ? 115e-9 : 95e-9;
    /* 10 pF at CLKOUT, as the document counts it. */
    nh_load(p, PIN_VDD, c->backed ? 0 : amps + (wave > 0 ? 10e-12 * nh_volts(p, PIN_VDD) * wave : 0));
    nh_load(p, PIN_VBACKUP, c->backed ? amps : 0);
    static const double ohms[4] = {3000, 5500, 9300, 15500};
    bool charges = alive && !c->backed && r[BACKUP] & TCE;
    int charger = charges ? 1 + (r[BACKUP] & 3) : 0;
    /* Each of these makes the circuit be solved again. */
    if (charger == c->charger)
        return;
    c->charger = charger;
    nh_tune(p, ELEM_CHARGER_CLOSED, charges);
    if (charges)
        nh_tune(p, ELEM_CHARGER_RON, ohms[charger - 1]);
}

static bool alarmed(const clock *c) {
    const uint8_t *a = &c->reg[ALARM];
    if (a[0] & a[1] & a[2] & OFF)
        return false;
    uint8_t day = c->reg[c->reg[CONTROL1] & WADA ? DATE : WEEKDAY];
    return (a[0] & OFF || a[0] == c->reg[MINUTES]) && (a[1] & OFF || a[1] == c->reg[HOURS]) &&
           (a[2] & OFF || a[2] == day);
}

static void stamp(clock *c) {
    uint8_t *r = c->reg;
    uint8_t *to = &r[STAMP];
    if (r[CONTROL2] & TSE) {
        to[0]++;
        if (r[EVENT] & TSOW || !(r[STATUS] & EVF)) {
            memcpy(&to[1], &r[SECONDS], 3);
            memcpy(&to[4], &r[DATE], 3);
        }
    }
    if (r[CONTROL2] & (TSE | EIE)) {
        r[STATUS] |= EVF;
        starts_wave(c, EIE, CEIE);
    }
}

static void begin_job(nh_part *p, clock *c, uint8_t job, nh_time length) {
    c->job = job;
    c->job_at = c->reg[EEADDR];
    c->job_data = c->reg[EEDATA];
    c->done = nh_now(p) + length;
    c->reg[STATUS] |= BUSY;
}

static bool in_eeprom(uint8_t at) {
    return at < USER || (at >= EEPWE && at <= BACKUP);
}

static void end_job(clock *c) {
    switch (c->job) {
    case UPDATE:
        memcpy(&c->eeprom[EEPWE], &c->reg[EEPWE], 8);
        break;
    case WRITE:
        if (in_eeprom(c->job_at))
            c->eeprom[c->job_at] = c->job_data;
        break;
    case READ:
        c->reg[EEDATA] = in_eeprom(c->job_at) ? c->eeprom[c->job_at] : 0;
        break;
    default:
        memcpy(&c->reg[EEPWE], &c->eeprom[EEPWE], 8);
    }
    c->job = 0;
    c->done = NH_NEVER;
    c->reg[STATUS] &= (uint8_t)~BUSY;
}

/* The calendar goes on by a second. */
static void onward(clock *c) {
    static const uint8_t days[13] = {31, 31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31};
    uint8_t *r = c->reg;
    bool twelve = r[CONTROL2] & TWELVE;
    r[SECONDS] = bcd((number(r[SECONDS]) + 1) % 60);
    if (r[SECONDS])
        return;
    r[MINUTES] = bcd((number(r[MINUTES]) + 1) % 60);
    if (!r[MINUTES]) {
        int h = (hour(r[HOURS], twelve) + 1) % 24;
        r[HOURS] = as_hour(h, twelve);
        if (!h) {
            int month = number(r[MONTH]), year = number(r[YEAR]), date = number(r[DATE]) + 1;
            r[WEEKDAY] = (uint8_t)((r[WEEKDAY] + 1) % 7);
            if (date > days[month > 12 ? 0 : month] + (month == 2 && year % 4 == 0)) {
                date = 1;
                month = month % 12 + 1;
                r[MONTH] = bcd(month);
                if (month == 1)
                    r[YEAR] = bcd((year + 1) % 100);
            }
            r[DATE] = bcd(date);
        }
    }
    bool now = alarmed(c);
    if (now && !c->matched) {
        r[STATUS] |= AF;
        starts_wave(c, AIE, CAIE);
    }
    c->matched = now;
}

static void calendar(nh_part *p, clock *c) {
    uint8_t *r = c->reg;
    onward(c);
    bool minutes = r[CONTROL1] & USEL;
    if (!minutes || !r[SECONDS]) {
        r[STATUS] |= UF;
        c->update_pulse = nh_now(p) + (minutes ? 7813 * NH_US : 500 * NH_MS);
        starts_wave(c, UIE, CUIE);
    }
    /* Each day before midnight the settings are read again: whoever has changed only the RAM loses that. */
    if (!(r[CONTROL1] & EERD) && !c->backed && !c->job && r[SECONDS] == 0x59 && r[MINUTES] == 0x59 &&
        hour(r[HOURS], r[CONTROL2] & TWELVE) == 23)
        begin_job(p, c, REFRESH, 3500 * NH_US);
}

static void close(nh_part *p, clock *c) {
    bool pending = c->open && c->pending;
    c->open = c->pending = c->renews = false;
    c->limit = NH_NEVER;
    if (pending)
        calendar(p, c);
}

static void quiet(clock *c) {
    c->second = c->done = c->limit = c->countdown = c->timer_pulse = c->update_pulse = c->sample = NH_NEVER;
}

static void reset(clock *c) {
    uint8_t *r = c->reg;
    memset(r, 0, sizeof c->reg);
    r[DATE] = r[MONTH] = 1;
    memset(&r[ALARM], OFF, 3);
    r[STATUS] = BUSY | PORF;
    c->backed = c->open = c->pending = c->primed = c->matched = false;
    c->job = 0;
    c->shadow = c->seen = 0;
    quiet(c);
}

static void switched(nh_part *p, clock *c, bool backed) {
    c->backed = backed;
    if (!backed)
        return;
    close(p, c);
    c->reg[STATUS] |= BSF;
    if (c->reg[EVENT] & TSS)
        stamp(c);
}

static void supplies(nh_part *p, clock *c) {
    double vdd = nh_volts(p, PIN_VDD), backup = nh_volts(p, PIN_VBACKUP);
    if (c->life == DEAD) {
        if (vdd >= STARTS) {
            c->life = STARTING;
            c->ready = nh_now(p) + ANSWERS;
        }
        return;
    }
    if (c->life == RUNNING && switches(c)) {
        double level = by_level(c) ? THRESHOLD : backup, rise = by_level(c) ? 0.1 : 0.06;
        if (!c->backed && vdd < level && (!by_level(c) || backup > THRESHOLD))
            switched(p, c, true);
        else if (c->backed && vdd > level + rise)
            switched(p, c, false);
    } else {
        c->backed = false;
    }
    if (c->job && c->job != READ && c->job != FIRST && c->job != REFRESH && vdd < 1.5) {
        nh_fault(p, "its EEPROM is being written at %.2f V, and needs 1.5 V", vdd);
        c->job = 0;
        c->done = NH_NEVER;
        c->reg[STATUS] &= (uint8_t)~BUSY;
    }
    if ((c->backed ? backup : vdd) < LEAST) {
        reset(c);
        c->life = DEAD;
    }
}

static bool active(nh_part *p, const clock *c) {
    double supply = nh_volts(p, c->backed ? PIN_VBACKUP : PIN_VDD);
    return (nh_volts(p, PIN_EVI) > supply / 2) == !!(c->reg[EVENT] & EHL);
}

/* EVI at a change, or while the part lives on VBACKUP and no change is told, every millisecond. */
static void look(nh_part *p, clock *c) {
    bool now = active(p, c);
    if (now && !c->event && !(c->reg[EVENT] & (TSS | 0x30)) && c->life == RUNNING)
        stamp(c);
    c->event = now;
}

static nh_time sampling(nh_part *p, const clock *c) {
    static const double period[4] = {0, 1 / 256.0, 1 / 64.0, 1 / 8.0};
    return seconds(p, c, period[c->reg[EVENT] >> 4 & 3]);
}

static void go_on(nh_part *p, clock *c) {
    nh_time now = nh_now(p);
    if (c->life == STARTING && now >= c->ready) {
        reset(c);
        c->life = RUNNING;
        c->second = now + seconds(p, c, 1);
        c->event = active(p, c);
        begin_job(p, c, FIRST, FIRST_READ);
    }
    if (c->limit <= now) {
        nh_note(p, "a transfer took longer than 950 ms, and the clock has ended it");
        close(p, c);
    }
    if (c->done <= now)
        end_job(c);
    if (c->timer_pulse <= now)
        c->timer_pulse = NH_NEVER;
    if (c->update_pulse <= now)
        c->update_pulse = NH_NEVER;
    if (c->countdown <= now) {
        c->reg[STATUS] |= TF;
        c->timer_pulse = now + (c->reg[CONTROL1] & 3 ? 7813 * NH_US : 122 * NH_US);
        starts_wave(c, TIE, CTIE);
        if (c->reg[CONTROL1] & TRPT) {
            c->countdown += (nh_time)(preset(c) ? preset(c) : 64) * step(p, c);
        } else {
            c->countdown = NH_NEVER;
            c->reg[CONTROL1] &= (uint8_t)~TE;
            c->reg[COUNT] = c->shadow = 0;
        }
    }
    if (c->sample <= now) {
        c->sample += sampling(p, c);
        c->seen = active(p, c) ? (uint8_t)(c->seen < 3 ? c->seen + 1 : 3) : 0;
        if (c->seen == 2 && !(c->reg[EVENT] & TSS))
            stamp(c);
    }
    if (c->second <= now) {
        c->second += seconds(p, c, 1);
        for (int i = 0; !c->renews && i < 4; i++)
            if (++c->reg[UNIX + i])
                break;
        if (c->open)
            c->pending = true;
        else
            calendar(p, c);
    }
    supplies(p, c);
    if (c->backed)
        look(p, c);
    show(p, c);
    const nh_time all[] = {c->life == STARTING ? c->ready : NH_NEVER,
                           c->second,
                           c->done,
                           c->limit,
                           c->countdown,
                           c->timer_pulse,
                           c->update_pulse,
                           c->sample};
    nh_time next = now + EVERY;
    for (int i = 0; i < 8; i++)
        next = all[i] < next ? all[i] : next;
    nh_wake_at(p, next);
}

static void power(nh_part *p, void *state, bool on) {
    clock *c = state;
    if (!on)
        return;
    c->eeprom[CLOCK] = 0xc0;
    c->eeprom[BACKUP] = 0x10;
    c->wave = -4;
    c->charger = -1;
    reset(c);
    go_on(p, c);
}

static void wake(nh_part *p, void *state) {
    go_on(p, state);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    clock *c = state;
    (void)high;
    if (pin != PIN_EVI || c->backed)
        return;
    look(p, c);
    show(p, c);
}

static bool i2c_start(nh_part *p, void *state, int port, bool read) {
    clock *c = state;
    (void)port, (void)read;
    if (c->life != RUNNING || c->backed)
        return false;
    if (!c->open)
        c->limit = nh_now(p) + PATIENCE;
    c->open = true;
    c->commanded = false;
    go_on(p, c);
    return true;
}

static void i2c_stop(nh_part *p, void *state, int port) {
    (void)port;
    close(p, state);
    go_on(p, state);
}

static void command(nh_part *p, clock *c, uint8_t job) {
    static const nh_time length[4] = {63 * NH_MS, 3500 * NH_US, 16 * NH_MS, 1400 * NH_US};
    if (!job) {
        c->primed = true;
        return;
    }
    if (job != UPDATE && job != REFRESH && job != WRITE && job != READ) {
        nh_note(p, "0x%02x is no command for its EEPROM", job);
        return;
    }
    if (!c->primed || c->job) {
        nh_note(p, "command 0x%02x for its EEPROM is lost: %s", job,
                c->job ? "it is busy with the last one" : "0x00 has to come first");
        return;
    }
    c->primed = false;
    if (switches(c)) {
        nh_fault(p, "its EEPROM is used while the switch to VBACKUP is on: BSM has to be 0 meanwhile");
        return;
    }
    begin_job(p, c, job, length[job < WRITE ? job - UPDATE : job - WRITE + 2]);
}

/* Sets the prescaler back. The first second is up to 244 us short. */
static void synchronise(nh_part *p, clock *c) {
    c->pending = false;
    c->second = nh_now(p) + seconds(p, c, 1) - 122 * NH_US;
}

static void control2(nh_part *p, clock *c, uint8_t byte) {
    uint8_t *r = c->reg;
    if ((byte ^ r[CONTROL2]) & TWELVE) {
        bool twelve = byte & TWELVE;
        r[HOURS] = as_hour(hour(r[HOURS], !twelve), twelve);
        r[STAMP + 3] = r[STAMP + 5] ? as_hour(hour(r[STAMP + 3], !twelve), twelve) : 0;
    }
    if (byte & RESET)
        synchronise(p, c);
    r[CONTROL2] = byte & 0xfe;
}

static void events(nh_part *p, clock *c, uint8_t byte) {
    uint8_t was = c->reg[EVENT];
    c->reg[EVENT] = byte & mask[EVENT];
    if (byte & TSR)
        memset(&c->reg[STAMP], 0, 7);
    if ((was ^ byte) & 0x70) {
        c->seen = 0;
        c->sample = byte & 0x30 ? nh_now(p) + sampling(p, c) : NH_NEVER;
        c->event = active(p, c);
    }
}

static void control1(nh_part *p, clock *c, uint8_t byte) {
    count(p, c);
    c->reg[CONTROL1] = byte;
    c->countdown = byte & TE && preset(c) ? nh_now(p) + (nh_time)preset(c) * step(p, c) : NH_NEVER;
}

static bool sensible(uint8_t at, uint8_t v, bool twelve) {
    static const uint8_t low[7] = {0, 0, 0, 0, 1, 1, 0}, high[7] = {59, 59, 23, 6, 31, 12, 99};
    if (at == HOURS && twelve)
        return number(v & 0x1f) >= 1 && number(v & 0x1f) <= 12;
    return (v & 15) <= 9 && number(v) >= low[at] && number(v) <= high[at];
}

static void store(nh_part *p, clock *c, uint8_t at, uint8_t byte) {
    uint8_t v = byte & mask[at];
    bool password = at >= PASSWORD && at < PASSWORD + 4;
    if (locked(c) && !password)
        return;
    switch (at) {
    case STATUS:
        /* A flag is cleared by 0 and kept by 1. */
        if (c->reg[STATUS] & ~v & EVF)
            c->seen = 0;
        c->reg[STATUS] &= v | BUSY;
        if (!(v & TF))
            c->timer_pulse = NH_NEVER;
        if (!(v & UF))
            c->update_pulse = NH_NEVER;
        return;
    case CONTROL1:
        control1(p, c, v);
        c->matched = alarmed(c);
        return;
    case CONTROL2:
        control2(p, c, byte);
        return;
    case EVENT:
        events(p, c, byte);
        return;
    case EECMD:
        command(p, c, v);
        return;
    case FACTORY:
        nh_fault(p, "register 0x2b holds what the factory has measured and must not be written");
        return;
    default:
        break;
    }
    if (!mask[at])
        return;
    c->reg[at] = v;
    if (at <= YEAR && !sensible(at, v, c->reg[CONTROL2] & TWELVE))
        nh_note(p, "0x%02x is no value for the time register 0x%02x", byte, at);
    if (at == SECONDS)
        synchronise(p, c);
    if (at >= UNIX && at < UNIX + 4)
        c->renews = true;
    /* The flag comes only when the time goes on to a match, not when one is written. */
    if (at <= ALARM + 2)
        c->matched = alarmed(c);
}

static bool i2c_write(nh_part *p, void *state, int port, uint8_t byte) {
    clock *c = state;
    (void)port;
    if (!c->open)
        return false;
    if (!c->commanded) {
        c->at = byte % REGISTERS;
        c->commanded = true;
        return true;
    }
    store(p, c, c->at, byte);
    c->at = (uint8_t)((c->at + 1) % REGISTERS);
    go_on(p, c);
    return true;
}

static uint8_t i2c_read(nh_part *p, void *state, int port) {
    clock *c = state;
    (void)port;
    if (!c->open)
        return 0xff;
    uint8_t at = c->at;
    c->at = (uint8_t)((c->at + 1) % REGISTERS);
    if (at == COUNT)
        count(p, c);
    if (at == COUNT + 1)
        return c->shadow;
    bool secret = (at >= PASSWORD && at < PASSWORD + 4) || at == EECMD || (at >= EEPW && at < EEPW + 4);
    return secret ? 0 : c->reg[at];
}

const nh_model rv3028 = {
    .name = "rv3028",
    .state_size = sizeof(clock),
    .power = power,
    .wake = wake,
    .edge = edge,
    .i2c_start = i2c_start,
    .i2c_write = i2c_write,
    .i2c_read = i2c_read,
    .i2c_stop = i2c_stop,
};
