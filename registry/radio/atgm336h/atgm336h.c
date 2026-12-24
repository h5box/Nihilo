/* ZhongKe ATGM336H-5N31, after its user manual 1.3, for what it says at 9600 baud.
 *
 * Once in a second it sends GGA, GSA, RMC, ZDA of NMEA 0183 and what its antenna is like.
 * Not in the manual, and estimates: which sentences it sends without being asked, that they
 * begin 50 ms after the full second, that 1PPS is high for 100 ms and silent without a fix,
 * and what it draws while it is switched off. The calendar begins at a made-up date.
 * Left out: the commands of its maker, of which it says so when one comes; other rates; the
 * backup supply, so each start is a cold one; satellites one by one (GSV); I2C; the errors
 * of a real position; and the supply of the antenna, which is a resistor in the package. */
#include "nh_model.h"

#define SAID_BY_THE_ANTENNA "ANTENNA OK"
enum { BAUD = 9600, LONGEST = 480 };
enum { FIRST_HOUR = 12, FIRST_DAY = 24, MONTH = 12, YEAR = 2026 };

#define ON_AMPS 25e-3
#define OFF_AMPS 10e-6
#define PULSE (100 * NH_MS)
#define PAUSE (50 * NH_MS)

typedef struct chip {
    nh_time second;   /* the next full one */
    nh_time falls;    /* 1PPS, or NH_NEVER */
    nh_time begins;   /* the first start bit, or NH_NEVER */
    nh_time searches; /* since then */
    uint32_t seconds; /* since the made-up date */
    uint16_t length, bit;
    bool runs, fix, told;
    char text[LONGEST];
} chip;

static double knob(nh_part *p, int index, double low, double high) {
    double v = nh_stimulus(p, index);
    return v > low ? (v < high ? v : high) : low;
}

/* --------------------------------------------------------------- sentences */

static void letter(chip *c, char x) {
    if (c->length < LONGEST)
        c->text[c->length++] = x;
}
static void word(chip *c, const char *s) {
    while (*s)
        letter(c, *s++);
}
static void number(chip *c, uint32_t v, int digits) {
    char d[10];
    int n = 0;
    do
        d[n++] = (char)('0' + v % 10);
    while ((v /= 10) || n < digits);
    while (n)
        letter(c, d[--n]);
}
static int begin(chip *c, const char *name) {
    letter(c, '$');
    int from = c->length;
    word(c, name);
    return from;
}
static void end(chip *c, int from) {
    static const char HEX[] = "0123456789ABCDEF";
    unsigned sum = 0;
    for (int i = from; i < c->length; i++)
        sum ^= (uint8_t)c->text[i];
    letter(c, '*');
    letter(c, HEX[sum >> 4 & 15]);
    letter(c, HEX[sum & 15]);
    word(c, "\r\n");
}

/* ,ddmm.mmmmm,N */
static void angle(chip *c, double degrees, int digits, const char *sides) {
    double size = degrees < 0 ? -degrees : degrees;
    uint32_t parts = (uint32_t)(size * 60e5 + 0.5); /* of a minute, 1e-5 */
    letter(c, ',');
    number(c, parts / 6000000, digits);
    number(c, parts % 6000000 / 100000, 2);
    letter(c, '.');
    number(c, parts % 100000, 5);
    letter(c, ',');
    letter(c, sides[degrees < 0]);
}
static void place(nh_part *p, chip *c) {
    if (!c->fix) {
        word(c, ",,,,");
        return;
    }
    angle(c, knob(p, STIM_LATITUDE, -90, 90), 2, "NS");
    angle(c, knob(p, STIM_LONGITUDE, -180, 180), 3, "EW");
}
static void hour(chip *c) {
    uint32_t s = c->seconds % 86400;
    letter(c, ',');
    if (!c->fix)
        return;
    number(c, s / 3600, 2);
    number(c, s / 60 % 60, 2);
    number(c, s % 60, 2);
    word(c, ".000");
}
static uint32_t day(const chip *c) { /* a simulation does not last until the next month */
    return FIRST_DAY + c->seconds / 86400;
}
static void tenths(chip *c, double v) {
    if (v < 0)
        letter(c, '-');
    uint32_t t = (uint32_t)((v < 0 ? -v : v) * 10 + 0.5);
    number(c, t / 10, 1);
    letter(c, '.');
    number(c, t % 10, 1);
}

static void compose(nh_part *p, chip *c) {
    c->length = 0;
    int from = begin(c, "GNGGA");
    hour(c);
    place(p, c);
    word(c, c->fix ? ",1,12,0.8," : ",0,00,25.5,");
    if (c->fix)
        tenths(c, knob(p, STIM_ALTITUDE, -500, 18000));
    word(c, c->fix ? ",M,0.0,M,," : ",,,,,");
    end(c, from);

    from = begin(c, "GNGSA");
    word(c, c->fix ? ",A,3,,,,,,,,,,,,,1.5,0.8,1.3" : ",A,1,,,,,,,,,,,,,25.5,25.5,25.5");
    end(c, from);

    from = begin(c, "GNRMC");
    hour(c);
    word(c, c->fix ? ",A" : ",V");
    place(p, c);
    letter(c, ',');
    if (c->fix) {
        tenths(c, knob(p, STIM_SPEED, 0, 515) * 3600 / 1852); /* knots */
        letter(c, ',');
        tenths(c, knob(p, STIM_COURSE, 0, 359.9));
        letter(c, ',');
        number(c, day(c) * 10000 + MONTH * 100 + YEAR % 100, 6);
        word(c, ",,,A");
    } else {
        word(c, ",,,,,N");
    }
    end(c, from);

    from = begin(c, "GNZDA");
    hour(c);
    if (c->fix) {
        letter(c, ',');
        number(c, day(c), 2);
        letter(c, ',');
        number(c, MONTH, 2);
        letter(c, ',');
        number(c, YEAR, 4);
        word(c, ",00,00");
    } else {
        word(c, ",,,,,");
    }
    end(c, from);

    from = begin(c, "GPTXT,01,01,01," SAID_BY_THE_ANTENNA);
    end(c, from);
}

/* ---------------------------------------------------------------- the pins */

static nh_time next_bit(const chip *c) {
    return c->begins == NH_NEVER ? NH_NEVER : c->begins + (nh_time)((double)c->bit * NH_S / BAUD);
}
static void plan(nh_part *p, const chip *c) {
    nh_time t = c->second;
    t = c->falls < t ? c->falls : t;
    t = next_bit(c) < t ? next_bit(c) : t;
    nh_wake_at(p, c->runs ? t : NH_NEVER);
}

static void start_or_stop(nh_part *p, chip *c) {
    bool runs = nh_level(p, PIN_NRESET) && nh_level(p, PIN_ON_OFF);
    if (runs == c->runs)
        return;
    c->runs = runs;
    c->fix = false;
    c->searches = nh_now(p);
    c->second = nh_now(p) + NH_S;
    c->falls = c->begins = NH_NEVER;
    nh_load(p, PIN_VCC, runs ? ON_AMPS : OFF_AMPS);
    nh_drive(p, PIN_TXD, runs ? NH_HIGH : NH_Z);
    nh_drive(p, PIN_1PPS, runs ? NH_LOW : NH_Z);
    plan(p, c);
}

static void full_second(nh_part *p, chip *c) {
    nh_time now = nh_now(p);
    if (knob(p, STIM_SKY, 0, 1) < 0.5) {
        c->searches = now;
        c->fix = false;
    }
    if ((double)(now - c->searches) >= knob(p, STIM_FIRST_FIX, 0, 1000) * NH_S && c->searches != now)
        c->fix = true;
    c->seconds++;
    c->second = now + NH_S;
    if (c->fix) {
        nh_drive(p, PIN_1PPS, NH_HIGH);
        c->falls = now + PULSE;
    }
    compose(p, c);
    c->begins = now + PAUSE;
    c->bit = 0;
}

static void send(nh_part *p, chip *c) {
    int byte = c->bit / 10, bit = c->bit % 10;
    if (byte == c->length) {
        c->begins = NH_NEVER;
        return;
    }
    bool high = bit == 9 || (bit && (uint8_t)c->text[byte] >> (bit - 1) & 1);
    nh_drive(p, PIN_TXD, high ? NH_HIGH : NH_LOW);
    c->bit++;
}

/* --------------------------------------------------------------- callbacks */

static void power(nh_part *p, void *state, bool on) {
    chip *c = state;
    if (!on)
        return;
    c->seconds = FIRST_HOUR * 3600;
    nh_pull(p, PIN_NRESET, NH_HIGH);
    nh_pull(p, PIN_ON_OFF, NH_HIGH);
    nh_load(p, PIN_VCC, OFF_AMPS);
    nh_load(p, PIN_VBAT, 10e-6);
    start_or_stop(p, c);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    chip *c = state;
    if (pin == PIN_NRESET || pin == PIN_ON_OFF) {
        start_or_stop(p, c);
    } else if (pin == PIN_RXD && !high && c->runs && !c->told) {
        c->told = true;
        nh_note(
            p,
            "something comes at RXD: its commands stand in a document of their own, and this model does not know them");
    }
}

static void wake(nh_part *p, void *state) {
    chip *c = state;
    nh_time now = nh_now(p);
    if (!c->runs)
        return;
    if (c->falls <= now) {
        nh_drive(p, PIN_1PPS, NH_LOW);
        c->falls = NH_NEVER;
    }
    if (next_bit(c) <= now)
        send(p, c);
    if (c->second <= now)
        full_second(p, c);
    plan(p, c);
}

const nh_model atgm336h = {
    .name = "atgm336h",
    .state_size = sizeof(chip),
    .power = power,
    .edge = edge,
    .wake = wake,
};
