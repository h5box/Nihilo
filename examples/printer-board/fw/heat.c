/* Two heaters: what the thermistors say, how much they get, and whether that can be true. Beside all this stands the
 * guard, which is no program. */
#include "board.h"
#include "hal.h"
#include "printer.h"

enum {
    PIECE_MS = 10, /* a heater is on or off for so long */
    LOOK_MS = 100, /* between two looks at the temperature */
    BEAT_US = 500,
    OPENS_MS = 900,  /* until the guard has let go */
    CLOSES_MS = 150, /* until it has closed */
};

typedef struct kind {
    hal_adc feels;
    hal_pin heats;
    float most;    /* C that one may ask for */
    float lag;     /* s until the thermistor knows */
    float watts;   /* at 24 V */
    float passes;  /* W into the air for each degree */
    float holds;   /* J for a degree */
    float expects; /* degrees in `patience` with full power, at the least */
    uint32_t patience;
    const char *loose, *cold, *hot, *fell;
} kind;

/* `watts`, `passes` and `holds` are estimates for the hot end and the bed of README.md. What is wrong with them the
 * slow part of the control makes good, in half a minute. */
static const kind KINDS[HEATERS] = {
    {BOARD_NOZZLE, BOARD_MELT, 260, 1.5f, 40, 0.091f, 12, 10, 15000, "nozzle: thermistor broken, shorted or loose",
     "nozzle: heats and does not get warmer", "nozzle: hotter than it was asked to be",
     "nozzle: gets colder while it heats"},
    {BOARD_BED, BOARD_WARM, 110, 3, 72, 0.56f, 180, 3, 30000, "bed: thermistor broken, shorted or loose",
     "bed: heats and does not get warmer", "bed: hotter than it was asked to be", "bed: gets colder while it heats"},
};

static struct {
    float wanted, is, was, rate, slow, duty, owed;
    bool there;           /* it has been as hot as wanted */
    float mark;           /* the temperature at `since` */
    uint32_t since, good; /* `good`: last moment at which it was as it should be */
} heaters[HEATERS];
static uint32_t piece, look, beaten;
static bool beats, high, ended;

/* Of x > 0, to some 1e-5: the exponent, and the series of artanh for what is left between 0.7 and 1.4. */
static float ln(float x) {
    union {
        float f;
        uint32_t u;
    } v = {.f = x};
    int e = (int)(v.u >> 23) - 127;
    v.u = (v.u & 0x7fffff) | 127u << 23;
    if (v.f > 1.4142f) {
        v.f /= 2;
        e++;
    }
    float t = (v.f - 1) / (v.f + 1), s = t * t;
    return 2 * t * (1 + s * (1.0f / 3 + s * (1.0f / 5 + s / 7))) + (float)e * 0.69314718f;
}

/* 100 kohm at 25 C, B 3950 K, below 4.7 kohm to the supply. Broken and shorted are no temperatures. */
static bool feel(const kind *k, float *celsius) {
    uint32_t sum = 0;
    for (int i = 0; i < 16; i++)
        sum += hal_adc_read(k->feels);
    float share = (float)sum / 16 / 65536;
    if (share > 0.988f || share < 0.02f)
        return false;
    float ohms = 4700 * share / (1 - share);
    *celsius = 1 / (1 / 298.15f + ln(ohms / 100000) / 3950) - 273.15f;
    return true;
}

static void beat(void) {
    if (beats && hal_micros() - beaten >= BEAT_US) {
        beaten = hal_micros();
        high = !high;
        hal_pin_write(BOARD_BEAT, high);
    }
}

/* 24 V arrive through 100 and 10 kohm as 2.18 V. */
static bool supplied(void) {
    return hal_adc_read(BOARD_HEAT_THERE) > 65536 / 3;
}

const char *heat_init(void) {
    for (int i = 0; i < HEATERS; i++) {
        hal_pin_write(KINDS[i].heats, false);
        if (!feel(&KINDS[i], &heaters[i].is))
            return KINDS[i].loose;
        heaters[i].was = heaters[i].is;
    }
    uint32_t since = hal_millis();
    /* After a reset in the middle of work the guard is still closed for a moment. */
    while (supplied())
        if (hal_millis() - since > OPENS_MS)
            return "guard: closed without being asked";
    beats = true;
    since = hal_millis();
    while (!supplied()) {
        beat();
        if (hal_millis() - since > CLOSES_MS)
            return "guard: does not close, a thermistor or the supply of the heaters";
    }
    piece = look = hal_millis();
    return NULL;
}

void heat_want(heater which, float celsius) {
    float most = KINDS[which].most;
    heaters[which].wanted = celsius < 0 ? 0 : celsius > most ? most : celsius;
    heaters[which].there = false;
    heaters[which].slow = 0;
    heaters[which].mark = heaters[which].is;
    heaters[which].since = heaters[which].good = hal_millis();
}

float heat_wanted(heater which) {
    return heaters[which].wanted;
}
float heat_is(heater which) {
    return heaters[which].is;
}
bool heat_reached(heater which) {
    float off = heaters[which].is - heaters[which].wanted;
    return heaters[which].wanted == 0 || (off > -2 && off < 5);
}

/* What the air takes at the wanted temperature, more while it is colder, and a slow part for all that the numbers above
 * have wrong. */
static void control(int i) {
    const kind *k = &KINDS[i];
    float seconds = (float)LOOK_MS / 1000;
    heaters[i].rate += ((heaters[i].is - heaters[i].was) / seconds - heaters[i].rate) * 0.2f;
    heaters[i].was = heaters[i].is;
    if (heaters[i].wanted == 0) {
        heaters[i].duty = 0;
        return;
    }
    float comes = heaters[i].is + heaters[i].rate * k->lag, error = heaters[i].wanted - comes;
    /* Half of what is missing within three times the lag. */
    float gain = k->holds / (3 * k->lag);
    if (error < 10 && error > -10)
        heaters[i].slow += error * gain * seconds / (20 * k->lag);
    float watts = (heaters[i].wanted - 25) * k->passes + error * gain + heaters[i].slow;
    heaters[i].duty = watts <= 0 ? 0 : watts >= k->watts ? 1 : watts / k->watts;
}

/* Whether what it measures can be what it does. */
static const char *doubt(int i) {
    const kind *k = &KINDS[i];
    uint32_t now = hal_millis();
    float is = heaters[i].is, wanted = heaters[i].wanted;
    if (is > k->most + 15)
        return k->hot;
    if (wanted == 0)
        return NULL;
    if (is >= wanted - 3)
        heaters[i].there = true;
    if (!heaters[i].there) {
        if (now - heaters[i].since >= k->patience) {
            if (is < heaters[i].mark + k->expects)
                return k->cold;
            heaters[i].mark = is;
            heaters[i].since = now;
        }
        heaters[i].good = now;
        return NULL;
    }
    if (is > wanted - 15 && is < wanted + 20)
        heaters[i].good = now;
    /* One that was asked to be cooler takes its time. */
    if (heaters[i].rate < -0.05f && is > wanted)
        heaters[i].good = now;
    if (now - heaters[i].good > k->patience / 2)
        return is < wanted ? k->fell : k->hot;
    return NULL;
}

const char *heat_serve(void) {
    if (ended)
        return NULL;
    beat();
    uint32_t now = hal_millis();
    if (now - piece >= PIECE_MS) {
        piece = now;
        for (int i = 0; i < HEATERS; i++) {
            heaters[i].owed += heaters[i].duty;
            bool on = heaters[i].owed >= 0.5f;
            heaters[i].owed -= on ? 1 : 0;
            hal_pin_write(KINDS[i].heats, on);
        }
    }
    if (now - look >= LOOK_MS) {
        look = now;
        for (int i = 0; i < HEATERS; i++) {
            if (!feel(&KINDS[i], &heaters[i].is))
                return KINDS[i].loose;
            control(i);
            const char *why = doubt(i);
            if (why)
                return why;
        }
        if (!supplied())
            return "guard: has taken the supply of the heaters away";
        /* What cools the upper end of the hot end, or the filament melts where it should not. */
        hal_pin_write(BOARD_COOLING, heaters[NOZZLE].is > 50);
    }
    return NULL;
}

void heat_end(void) {
    ended = true;
    for (int i = 0; i < HEATERS; i++) {
        heaters[i].wanted = 0;
        hal_pin_write(KINDS[i].heats, false);
    }
    hal_pin_write(BOARD_COOLING, true);
}
