/* The toy car's world on a page. The car's program (examples/blind/turtle-car/car/fw/main.c) is compiled as it is, with
 * the drivers of button and buzzer that it has on the chip; its hal ends here, in a small calculation of motors, gears,
 * tyres, table, sensors and hands. All time goes by inside of the hal: when the program sleeps for a millisecond, the
 * world goes on by one. When the time that the page has given is used up, pause() hands over to the page (Binaryen's
 * Asyncify folds the program's stack away and unfolds it at the next call).
 *
 * The equations are those of the fast world with which the car was judged: motors with their resistance and voltage
 * constant, gears that hold harder at rest than they take while they turn, tyres as springs that slip, a rear foot that
 * rubs, a gyro that is late and noisy. SI units, rad. */
#include <math.h>
#include <string.h>

#include "board.h"
#include "hal.h"
#include "hal_sleep.h"
#include "hal_spi.h"
#include "hal_store.h"

#define PAGE(name) __attribute__((export_name(#name))) name
int car_main(void);
__attribute__((import_module("env"), import_name("pause"))) void pause(void);

enum { UP, DOWN, LEFT, RIGHT, GO, CLEAR, KEYS };
static const double PI = 3.14159265358979323846;
static const double GRAVITY = 9.81;
static const double TRACK = 0.130, WHEEL = 0.0325;     /* m: between the tyres, radius */
static const double FOOT_AT = 0.035, FOOT_RUBS = 0.25; /* the rear foot, plastic on paper */
static const double EYE_X = 0.0545, EYE_Y = 0.043;     /* the four eyes from the middle of the axle */
static const double ON_WHEELS = 0.72;                  /* share of the weight */
static const double MASS = 0.27, YAW_INERTIA = 6.5e-4; /* kg, kg m2 */
static const double WHEEL_INERTIA = 1.55e-4;           /* of motor, gear and tyre at the axle */
static const double TYRE_STIFF = 4000, TYRE_DAMPS = 8; /* N/m, N s/m */
static const double GEAR_RUBS = 0.0095;                /* N m */
static const double FINGERS = 2;                       /* N m with which two fingers hold a wheel */
static const double STEP = 1e-4;                       /* s */
static const double SLOTS = 20;

/* What outlasts the car being switched off: the page hands it on to the next life of the program. */
static struct {
    double now;                       /* ms */
    double x, y, yaw, speed, turning; /* of the middle of the axle */
    double spin[2], angle[2], bent[2], amps[2];
    double to_turn;  /* rad that the hand has still to turn it */
    double charge;   /* of the cell, 0 to 1 */
    double table[4]; /* m: from x, y to x, y */
    double pressed_at[KEYS], let_go_at[KEYS];
    double ohms[2], constant[2], drags[2], sticks[2]; /* this very car */
    double slot[2], begins[2], gain[4], bias, scale, turns;
    bool finger[KEYS], lifted, held[2], charger, stored;
    uint8_t store[64];
    uint32_t dice;
} w;

/* What the page reads. */
static double at[24];
enum {
    AT_X,
    AT_Y,
    AT_YAW,
    AT_WHEEL,
    AT_SPEED = AT_WHEEL + 2,
    AT_TURNING,
    AT_AMPS,
    AT_LAMPS = AT_AMPS + 2,
    AT_AWAKE = AT_LAMPS + 7,
    AT_LIFTED,
    AT_HANGS,
    AT_NOW,
    AT_DEAD,
    AT_CHARGE
};

/* What ends with the supply. */
static double until, volts_of_cell, duty[2], bridge[4], late_turning[3];
static bool pins[PINS], off, dead, hangs;
static char said[4096];
static int said_n;
static struct {
    double at, hertz;
} tones[64];
static int tones_n;
static double tone;

static double chance(void) { /* 0 to 1, the same in every browser */
    w.dice ^= w.dice << 13, w.dice ^= w.dice >> 17, w.dice ^= w.dice << 5;
    return w.dice / 4294967296.0;
}
static double around(double middle, double most) {
    return middle + most * (2 * chance() - 1);
}
static double noise(void) {
    double sum = 0;
    for (int i = 0; i < 12; i++)
        sum += chance();
    return sum - 6;
}

/* ------------------------------------------------------------------ table and hands */

/* From a point of the car to the nearest edge of the table, positive on it. */
static double inside(double ahead, double aside) {
    const double x = w.x + ahead * cos(w.yaw) - aside * sin(w.yaw), y = w.y + ahead * sin(w.yaw) + aside * cos(w.yaw);
    return fmin(fmin(x - w.table[0], w.table[2] - x), fmin(y - w.table[1], w.table[3] - y));
}

/* A hand does not let go where the car would fall: tyres and feet come to stand on the table. */
static void onto_the_table(void) {
    const double feet[][2] = {{0, 0.078}, {0, -0.078}, {FOOT_AT + 0.005, 0}, {-FOOT_AT - 0.005, 0}};
    for (int i = 0; i < 4; i++) {
        const double x = w.x + feet[i][0] * cos(w.yaw) - feet[i][1] * sin(w.yaw),
                     y = w.y + feet[i][0] * sin(w.yaw) + feet[i][1] * cos(w.yaw);
        w.x += fmax(0, w.table[0] - x) - fmax(0, x - w.table[2]);
        w.y += fmax(0, w.table[1] - y) - fmax(0, y - w.table[3]);
    }
}

/* ------------------------------------------------------------------ a millisecond */

static double rest_volts(void) { /* of the cell without a load, from its charge */
    static const double curve[] = {3.0, 3.55, 3.65, 3.78, 3.97, 4.18};
    const double place = w.charge * 5;
    const int i = place >= 4 ? 4 : (int)place;
    return curve[i] + (place - i) * (curve[i + 1] - curve[i]);
}

static void millisecond(void) {
    const bool drives = !dead && pins[BOARD_MOTORS] &&
                        !w.charger; /* while a charger is there the bridges sleep, whatever the program wants */
    double drawn = dead ? 0 : 0.045;
    for (int i = 2; i > 0; i--)
        late_turning[i] = late_turning[i - 1];
    late_turning[0] = w.turning;
    hangs = !w.lifted && (inside(0, TRACK / 2) < 0 || inside(0, -TRACK / 2) < 0);

    for (int step = 0; step < 10; step++) {
        double push[2];
        const double half = TRACK / 2 / w.turns;
        for (int i = 0; i < 2; i++) {
            const double slides = WHEEL * w.spin[i] * 0.995 - (w.speed + (i ? 1 : -1) * w.turning * half);
            const double most = 0.6 * ON_WHEELS * MASS * GRAVITY / 2;
            w.bent[i] += slides * STEP;
            push[i] = TYRE_STIFF * w.bent[i] + TYRE_DAMPS * slides;
            if (fabs(push[i]) > most)
                push[i] = copysign(most, push[i]), w.bent[i] = push[i] / TYRE_STIFF;
            if (w.lifted || (hangs && inside(0, (i ? -0.5 : 0.5) * TRACK) < 0))
                push[i] = w.bent[i] = 0;

            w.amps[i] = drives ? (duty[i] * volts_of_cell - w.constant[i] * w.spin[i]) / (w.ohms[i] + 0.29) : 0;
            const double turns = w.constant[i] * w.amps[i] - push[i] * WHEEL,
                         load = 0.7 * w.constant[i] * fabs(w.amps[i]) + (w.held[i] ? FINGERS : 0);
            const double rubs = GEAR_RUBS * w.drags[i];
            if (w.spin[i] == 0) {
                const double takes = rubs + load;
                if (fabs(turns) > rubs * w.sticks[i] + load)
                    w.spin[i] = (turns - copysign(takes, turns)) / WHEEL_INERTIA * STEP;
            } else {
                const double takes =
                    rubs * (1 + (w.sticks[i] - 1) * exp(-fabs(w.spin[i]) / 0.05)) + load + 1.1e-4 * fabs(w.spin[i]);
                const double free = w.spin[i] + turns / WHEEL_INERTIA * STEP, slower = takes / WHEEL_INERTIA * STEP;
                w.spin[i] = fabs(free) > slower ? free - copysign(slower, free) : 0;
            }
            w.angle[i] += w.spin[i] * STEP;
            if (step == 0)
                drawn += fabs(duty[i] * w.amps[i]);
        }
        if (w.lifted)
            continue;
        const double across = -w.turning * FOOT_AT, fast = sqrt(w.speed * w.speed + across * across + 1e-6);
        const double rub = FOOT_RUBS * (1 - ON_WHEELS) * MASS * GRAVITY;
        w.speed += (push[0] + push[1] - rub * w.speed / fast) / MASS * STEP;
        double turn = (push[1] - push[0]) * half + rub * FOOT_AT * across / fast;
        if (fabs(w.turning) > 1e-3)
            turn -= copysign(0.6 * ON_WHEELS * MASS * GRAVITY * 0.003, w.turning); /* the tyres scrub */
        w.turning += turn / YAW_INERTIA * STEP;
        w.x += w.speed * STEP * cos(w.yaw + w.turning * STEP / 2);
        w.y += w.speed * STEP * sin(w.yaw + w.turning * STEP / 2);
        w.yaw += w.turning * STEP;
    }
    if (w.lifted) { /* a hand turns it, softly */
        const double part = w.to_turn * 0.05;
        w.to_turn -= part, w.yaw += part, w.turning = part * 1e3, w.speed = 0;
    } else if (inside(0, 0) < 0.02)
        w.speed = w.turning = 0, onto_the_table(); /* it would fall: nobody wants to see that */

    w.charge += (w.charger ? (w.charge < 1 ? 1.0 : 0) : -drawn) * 1e-3 / (2.6 * 3600);
    if (w.charge < 0.02)
        w.charge = 0.02;
    volts_of_cell += (rest_volts() - 0.17 * drawn - volts_of_cell) * 0.4;
    w.now += 1;
}

/* A contact bounces for some milliseconds, and a tap is never shorter than one of a quick child. */
static bool down(int key) {
    const double held = w.now - w.pressed_at[key], away = w.now - w.let_go_at[key];
    if (w.finger[key])
        return held < 3 ? chance() < 0.5 : true;
    if (w.pressed_at[key] == 0)
        return false;
    if (held < 70)
        return held < 3 ? chance() < 0.5 : true;
    return away < 3 && chance() < 0.5;
}

/* Time goes by for the program. When the supply lets go, it ends here: the page starts it anew with the next press of
 * GO. */
static void pass(uint32_t ms) {
    for (; ms; ms--) {
        millisecond();
        if (!pins[BOARD_HOLD] && !down(GO) && !w.charger) {
            dead = true;
            for (;;)
                pause();
        }
        while (w.now >= until)
            pause();
    }
}

/* ------------------------------------------------------------------ hal */

int hal_pin_mode(hal_pin pin, hal_mode mode) {
    (void)pin, (void)mode;
    return HAL_OK;
}
void hal_pin_write(hal_pin pin, bool on) {
    pins[pin] = on;
}
bool hal_pin_read(hal_pin pin) {
    switch (pin) {
    case BOARD_GO:
        return down(GO);
    case BOARD_CHARGER:
        return w.charger;
    case BOARD_K_UP:
        return !down(UP); /* the arrows and CLEAR pull their pins down */
    case BOARD_K_DOWN:
        return !down(DOWN);
    case BOARD_K_LEFT:
        return !down(LEFT);
    case BOARD_K_RIGHT:
        return !down(RIGHT);
    case BOARD_K_CLEAR:
        return !down(CLEAR);
    default:
        return pins[pin];
    }
}
uint32_t hal_millis(void) {
    return (uint32_t)w.now;
}
uint32_t hal_micros(void) {
    return (uint32_t)w.now * 1000u;
}
void hal_idle(void) {
    pass(1);
}
void hal_sleep_ms(uint32_t ms) {
    pass(ms);
}
uint32_t hal_sleep_deep(uint32_t ms) {
    pass(ms + 5);
    return ms;
} /* the crystal takes 5 ms to start */
int hal_pin_wakes(hal_pin pin, bool on) {
    (void)pin, (void)on;
    return HAL_OK;
}
uint32_t hal_supply_mv(void) {
    return 3300;
}
void hal_watchdog_start(uint32_t ms) {
    (void)ms;
}
void hal_watchdog_feed(void) {}
int hal_uart_init(hal_uart uart, uint32_t baud) {
    (void)uart, (void)baud;
    return HAL_OK;
}
void hal_uart_puts(hal_uart uart, const char *text) {
    (void)uart;
    off = !strcmp(text, "off\n");
    for (; *text && said_n < (int)sizeof said; text++)
        said[said_n++] = *text;
}

int hal_pwm_set(hal_pwm out, uint32_t hertz, uint32_t permille) {
    if (out == BOARD_TONE) {
        const double now = permille ? hertz : 0;
        if (now == tone)
            return HAL_OK;
        tone = now;
        if (tones_n < 64)
            tones[tones_n].at = w.now, tones[tones_n++].hertz = now;
        return HAL_OK;
    }
    bridge[out] = hertz ? permille / 1000.0 : 0;
    for (int i = 0; i < 2; i++)
        duty[i] = bridge[2 * i] - bridge[2 * i + 1]; /* both high: the motor is shorted, the same as no voltage */
    return HAL_OK;
}

/* Two forks look at each disc, in front of and behind the axle; a slot opens and closes within a sixth of its width. */
static double seen_by(int fork) {
    const int i = fork / 2;
    const double apart = 2 * atan2(7.35, 7.9) / (2 * PI) * SLOTS;
    const double place = w.angle[i] / (2 * PI) * SLOTS + w.begins[i] - (fork % 2 ? apart : 0);
    const double open = (w.slot[i] / 2 - fabs(place - floor(place) - 0.5)) / 0.16 + 0.5;
    return fmin(1, fmax(0, open));
}

uint16_t hal_adc_read(hal_adc in) {
    double volts;
    if (in == BOARD_CELL)
        volts = volts_of_cell / 2;
    else if (in <= BOARD_RIGHT_B) {
        const int fork = in - BOARD_LEFT_A;
        volts = (pins[BOARD_FORKLIGHT] ? 0.225 * w.gain[fork] * seen_by(fork) : 0) + 0.002 * (chance() - 0.5);
    } else {
        const int eye = in - BOARD_EYE_FL;
        /* An eye sees a spot of 6 mm; in the air it sees nothing. */
        const double table = w.lifted ? 0 : inside(eye < 2 ? EYE_X : -EYE_X, eye % 2 ? -EYE_Y : EYE_Y) / 6e-3 + 0.5;
        volts = 0.05 + (pins[BOARD_EYELIGHT] ? 0.9 * fmin(1, fmax(0, table)) : 0);
    }
    const double steps = fmin(2.95, volts) / 3.3 * 65536;
    return (uint16_t)(steps < 0 ? 0 : steps);
}

int hal_spi_init(hal_spi spi, uint32_t hertz, int mode) {
    (void)spi, (void)hertz, (void)mode;
    return HAL_OK;
}
static void put(uint8_t *to, double value) {
    const int16_t n = (int16_t)lround(fmin(32767, fmax(-32768, value)));
    to[0] = (uint8_t)n, to[1] = (uint8_t)((uint16_t)n >> 8);
}
/* The gyro chip: who it is, and turn and gravity as it feels them. */
int hal_spi_exchange(hal_spi spi, hal_pin cs, const uint8_t *out, uint8_t *in, size_t n) {
    (void)spi, (void)cs;
    if (!in)
        return HAL_OK;
    memset(in, 0, n);
    if ((out[0] & 0x7f) == 0x0f)
        in[1] = 0x6a;
    if ((out[0] & 0x7f) == 0x26 && n >= 9) {
        const double back = 0.052,
                     side = hangs ? 0.24
                                  : 0; /* rad: it leans on its rear foot, and over the edge if a wheel hangs there */
        put(in + 1, ((late_turning[2] * 180 / PI + w.bias) * (1 + w.scale) + 0.07 * noise()) / 17.5e-3);
        put(in + 3, sin(back) / 0.061e-3);
        put(in + 5, sin(side) / 0.061e-3);
        put(in + 7, cos(back) * cos(side) / 0.061e-3);
    }
    return HAL_OK;
}
int hal_store_read(void *to, size_t n) {
    if (!w.stored || n > sizeof w.store)
        return HAL_EIO;
    memcpy(to, w.store, n);
    return HAL_OK;
}
int hal_store_write(const void *from, size_t n) {
    if (n > sizeof w.store)
        return HAL_EIO;
    memcpy(w.store, from, n);
    w.stored = true;
    return HAL_OK;
}

/* ------------------------------------------------------------------ for the page */

/* This very car: motors, gears and discs differ a little from one to the next, here by a third of what the makers
 * allow. */
void PAGE(car_build)(uint32_t seed) {
    memset(&w, 0, sizeof w);
    w.dice = seed * 2654435761u + 1;
    for (int i = 0; i < 8; i++)
        chance();
    w.charge = 0.8;
    w.now = 1;
    for (int i = 0; i < 2; i++) {
        w.ohms[i] = around(3.5, 0.3), w.constant[i] = around(0.2065, 0.007);
        w.drags[i] = around(1, 0.2), w.sticks[i] = around(1.4, 0.2);
        w.slot[i] = around(0.5, 0.03), w.begins[i] = chance();
        w.gain[2 * i] = around(2.5, 0.8), w.gain[2 * i + 1] = around(2.5, 0.8);
    }
    w.bias = around(0, 1), w.scale = around(0, 0.002), w.turns = around(1, 0.05);
    w.table[0] = w.table[1] = -1, w.table[2] = w.table[3] = 1;
}

/* The program runs until the time given to it is over. The page calls this again and again, and only its first call
 * begins. */
void PAGE(car_go)(void) {
    volts_of_cell = rest_volts();
    car_main();
}
void PAGE(car_give)(double ms) {
    until = w.now + ms;
}

/* Without a program: the car is switched off, and hands may move it all the same. */
void PAGE(car_rests)(double ms) {
    dead = true;
    for (; ms >= 1; ms--)
        millisecond();
}

void PAGE(car_key)(int key, int press) {
    if (press && !w.finger[key])
        w.pressed_at[key] = w.now;
    if (!press && w.finger[key])
        w.let_go_at[key] = w.now;
    w.finger[key] = press;
}
void PAGE(car_lift)(int on) {
    if (w.lifted && !on)
        onto_the_table();
    w.lifted = on;
    w.to_turn = w.speed = w.turning = 0;
}
void PAGE(car_place)(double x, double y, double yaw) {
    if (!w.lifted)
        return;
    w.x = x, w.y = y;
    w.to_turn = yaw - w.yaw;
}
void PAGE(car_hold)(int side, int on) {
    w.held[side] = on;
}
void PAGE(car_charger)(int on) {
    w.charger = on;
}
void PAGE(car_table)(double x0, double y0, double x1, double y1) {
    w.table[0] = x0, w.table[1] = y0, w.table[2] = x1, w.table[3] = y1;
}

double *PAGE(car_at)(void) {
    static const int lamps[] = {BOARD_L_UP, BOARD_L_DOWN, BOARD_L_LEFT, BOARD_L_RIGHT, BOARD_L_BAD};
    at[AT_X] = w.x, at[AT_Y] = w.y, at[AT_YAW] = w.yaw, at[AT_SPEED] = w.speed, at[AT_TURNING] = w.turning;
    for (int i = 0; i < 2; i++)
        at[AT_WHEEL + i] = w.angle[i], at[AT_AMPS + i] = w.amps[i];
    for (int i = 0; i < 5; i++)
        at[AT_LAMPS + i] = !dead && pins[lamps[i]];
    at[AT_LAMPS + 5] = w.charger && w.charge < 1, at[AT_LAMPS + 6] = w.charger && w.charge >= 1;
    at[AT_AWAKE] = !dead && !off, at[AT_LIFTED] = w.lifted, at[AT_HANGS] = hangs, at[AT_NOW] = w.now,
    at[AT_DEAD] = dead, at[AT_CHARGE] = w.charge;
    return at;
}
const char *PAGE(car_said)(void) {
    return said;
}
int PAGE(car_said_n)(void) {
    const int n = said_n;
    said_n = 0;
    return n;
}
const void *PAGE(car_tones)(void) {
    return tones;
}
int PAGE(car_tones_n)(void) {
    const int n = tones_n;
    tones_n = 0;
    return n;
}
void *PAGE(car_keeps)(void) {
    return &w;
}
int PAGE(car_keeps_n)(void) {
    return sizeof w;
}

/* Where the folded stack of the program lies while the page has its turn. */
static uint32_t folded[4096];
void *PAGE(car_folded)(void) {
    return folded;
}
int PAGE(car_folded_n)(void) {
    return sizeof folded;
}
