/* control.c - fw/drive.c against a motor, a fan and a supply of a few equations, some hundred times as fast as `nihilo
 * sim`:
 *
 *     TOP=../../../..
 *     FOC=$TOP/registry/firmware/foc CHIP=$TOP/registry/mcu/at32m41x/fw NATIVE=$TOP/crates/nihilo-native
 *     clang -O2 -Wall -Wextra -Wno-initializer-overrides -I../fw -I$FOC -isystem $NATIVE/tests/stm32f4/host \
 *         -isystem $CHIP -isystem $NATIVE/fw -isystem $TOP/registry \
 *         control.c chip.c $CHIP/hal_adc.c ../fw/drive.c $FOC/foc.c -lm -o control && ./control
 *
 * It averages the pulses over a period and knows neither edges nor heat: what it finds good has to hold in the
 * scenarios of hw/main.nhl, too. It is here for the many motors that nobody has time to play there, for a fault that no
 * scenario had shown (a winding that is colder than when it was measured let the current swing up to 39 A), and for a
 * transistor that is half broken and conducts all the time: it says who notices that, and where nobody does. */
#include "bridge.h"
#include "chip.h"

#include <math.h>
#include <stdio.h>
#include <stdlib.h>

#define EVER 1e9
#define TURNS (3.14159265358979 / 30)
/* A transistor when it conducts, and a shunt */
#define FET_OHMS 1.9e-3
#define SHUNT_OHMS 2e-3
/* The amplifiers by the datasheet of the DRV8323, SLVSDJ3D, 7.5: 5 V/V in the middle of 3.3 V, good up to 0.25 V from
 * either end, so many A; the gain good to 3 %, the shunt to 1 %; and 10 uV/K of drift, so many A while the board gets
 * 80 K warmer. The program learns the zeros anew whenever the bridge rests, so that only the drift within one run
 * counts. */
#define SHOWS 140.0
#define ODD 0.04
#define DRIFT 0.4
/* s for which a lower transistor has to be told to conduct after its current has been seen. Nothing here may count on
 * the way through the gate driver: 0.15 us is typical by the same table, and it names no least value. */
#define ROOM 0.2e-6
/* The oscillator inside of the AT32M412 from -40 to 105 C, by its datasheet 2.03, table 30 */
#define CLOCK_SLOW (-0.02)
#define CLOCK_FAST 0.015
/* The board in the handle opens the switch of the pack when that has given so many amperes more than the drive says it
 * takes, in so many looks one after the other. */
#define HANDLE_AMPS 3.0
#define HANDLE_LOOKS 4
#define HANDLE_EVERY 0.25

typedef struct world {
    double ohms, henries, flux, inertia, air; /* a phase with all in its way; Nm s2 of the fan */
    double cells, noise;                      /* V; A of each reading */
    double cools;                             /* by this the resistance changes after 0.9 s, at one moment */
    double turns;                             /* a minute, before the start */
    double calm_at, blows_at, blow;           /* s: all of the air is gone; from outside comes a torque, Nm */
    double gone_at, jams_at, stops_at;        /* s: the pack; something in the blades; `v 0` */
    double sags_at, sags_to;                  /* s, V: the cells give no more than that, all at once */
    double later_at, later;                   /* s, turns a minute: another level */
    double farads;                            /* that are left of the six capacitors at 12 V */
    bool one_way;                             /* the cells take nothing back */
    double rpm, seconds;                      /* that is asked for, and how long */
    /* From `breaks_at` on one transistor of phase `leg` lets current through all the time: so many ohms across the
     * upper or across the lower one, 0: that one is sound. */
    double breaks_at, upper, lower;
    int leg;
    double gain;  /* by this the amplifier of phase A shows too much, and the two others too little */
    double drift; /* A, that all three show too much from 0.9 s on */
    double clock; /* by this share the oscillator of the chip, and with it all that it counts, runs too fast */
} world;

#define USUAL                                                                                                          \
    .ohms = 0.0285, .henries = 5e-6, .flux = 3.083e-4, .inertia = 4.14e-6, .air = 3.06e-9, .cells = 11.1,              \
    .noise = 0.1, .cools = 1, .calm_at = EVER, .blows_at = EVER, .gone_at = EVER, .jams_at = EVER, .stops_at = EVER,   \
    .breaks_at = EVER, .sags_at = EVER, .later_at = EVER, .farads = 70e-6, .rpm = 20000, .seconds = 1.6

typedef struct found {
    double rpm, top;    /* at the end, and the most */
    double low, high;   /* A in the motor after 1.2 s */
    double volts, amps; /* the most there was */
    double charges;     /* A into the cells, smoothed over 20 ms: the most there was */
    double off;         /* share by which the speed that it tells is wrong in the end, by its own clock */
    int error;
    double astray;       /* A, the sum of the three currents as the drive smooths it: the most there was */
    double fails, opens; /* s after `breaks_at`: the drive reports an error, the handle opens its switch */
    double watts, over;  /* W in the broken transistor, A that the pack gives more than the drive says: means */
} found;

/* s from the middle of the pulses until the current of each phase of the drive has been seen; main() asks the chip. */
static double seen_after[3];

static double noise(void) {
    double sum = -1.5;
    for (int i = 0; i < 3; i++)
        sum += (double)rand() / RAND_MAX;
    return sum;
}

static found play(world w) {
    enum { STEPS = 50 };
    const double period = 1 / ((double)CONFIG.hertz * (1 + w.clock)), h = period / STEPS;
    /* The pack: 71 mohm and 0.3 uH */
    const double pack_ohms = 0.071, pack_henries = 0.3e-6;
    double a = 0, b = 0, volts = w.cells, seen = w.cells, flows = 0, angle = 1, speed = w.turns * TURNS;
    float duty[3] = {0}, next[3] = {0};
    bool on = false;
    found f = {.low = EVER, .fails = EVER, .opens = EVER};
    drive d;
    drive_init(&d, &CONFIG);
    srand(1);
    const double leak_up = w.upper > 0 ? 1 / (w.upper + FET_OHMS + SHUNT_OHMS) : 0,
                 leak_down = w.lower > 0 ? 1 / (w.lower + FET_OHMS) : 0;
    double gives = 0;
    long hurts = 0; /* steps in which the bridge works with a broken transistor */
    int looks = 0;
    for (long n = 0; n < (long)(w.seconds / period); n++) {
        const double t = (double)n * period;
        drive_wants(&d, t < 0.02 || t >= w.stops_at ? 0 : (float)(t < w.later_at ? w.rpm : w.later));
        if (t >= w.sags_at)
            w.cells = w.sags_to;
        if (t > 0.9) {
            w.ohms *= w.cools;
            w.cools = 1;
        }
        for (int s = 0; s < STEPS; s++) {
            const double sine = sin(7 * angle), cosine = cos(7 * angle), turn = 7 * speed * w.flux, ea = -turn * sine,
                         eb = turn * cosine;
            const double phase[3] = {a, -0.5 * a + 0.8660254 * b, -0.5 * a - 0.8660254 * b};
            double va = ea, vb = eb, drawn = 0, leaks = 0;
            if (on) {
                double node[3];
                for (int x = 0; x < 3; x++) {
                    const double share = duty[x] > 0 ? duty[x] - (double)CONFIG.dead_s / period *
                                                                     shorter(phase, duty, x, volts, period, w.henries)
                                                     : 0;
                    node[x] = share * volts;
                    drawn += share * phase[x];
                    if (x != w.leg || t < w.breaks_at)
                        continue;
                    /* A broken one leads whenever its partner does. */
                    const double up = most(0, least(1, share)), ups = volts * leak_up, downs = volts * leak_down;
                    node[x] += ups * (FET_OHMS + SHUNT_OHMS) * (1 - up) - downs * FET_OHMS * up;
                    leaks = ups * (1 - up) + downs * up;
                    f.watts += ups * ups * w.upper * (1 - up) + downs * downs * w.lower * up;
                    f.over += gives - (double)d.told_amps;
                    hurts++;
                }
                va = (2 * node[0] - node[1] - node[2]) / 3;
                vb = (node[1] - node[2]) * 0.57735;
            } else if (hypot(a, b) > (volts + 1.4) * 0.6 * h / w.henries) {
                /* Off: the diodes lead the current back into the supply until there is none. */
                const double back = -(volts + 1.4) * 0.6 / hypot(a, b);
                va = back * a, vb = back * b, drawn = -hypot(a, b);
            } else {
                a = b = 0;
            }
            a += h / w.henries * (va - w.ohms * a - ea);
            b += h / w.henries * (vb - w.ohms * b - eb);

            const double air = t >= w.calm_at ? 0 : w.air, outside = t >= w.blows_at ? w.blow : 0;
            const double rubs = 0.002 + 1.4e-6 * fabs(speed) + (t >= w.jams_at ? 0.2 : 0);
            const double torque =
                10.5 * w.flux * (b * cosine - a * sine) + 0.002 * sin(84 * angle) - air * speed * fabs(speed) + outside;
            if (fabs(speed) < 0.05 && fabs(torque) < rubs) {
                speed = 0;
            } else {
                const double was = speed;
                speed += (torque - (speed > 0 || (speed == 0 && torque > 0) ? rubs : -rubs)) / w.inertia * h;
                speed = was * speed < 0 ? 0 : speed;
            }
            angle += speed * h;

            flows = t >= w.gone_at ? 0 : flows + (w.cells - pack_ohms * flows - volts) / pack_henries * h;
            flows = w.one_way ? most(flows, 0) : flows;
            volts += (flows - drawn - leaks - 0.03) / w.farads * h;
            gives += (flows - gives) * h / 0.02;
            f.charges = most(f.charges, -gives);
            seen += (volts - seen) * h / 18e-6;
            f.volts = t > 0.02 ? fmax(f.volts, volts) : 0;

            if (s == STEPS / 2) {
                drive_sample now = {.volts = (float)seen};
                for (int x = 0; x < 3; x++) {
                    /* The amplifier settles while the lower transistor conducts, and that has to go on until the
                     * current has been seen, and for some time more. */
                    const double lower = (1 - duty[x]) * period / 2,
                                 settled = 1 - exp(-fmax(lower - 200e-9, 0) / 0.3e-6);
                    double shows = x == w.leg && t >= w.breaks_at ? phase[x] - volts * leak_up : phase[x];
                    shows *= settled * (x == 0 ? 1 + w.gain : 1 - w.gain);
                    if (!on || lower < seen_after[x] + ROOM)
                        shows = 0;
                    shows += on && t > 0.9 ? w.drift : 0;
                    now.amps[x] = (float)(most(-SHOWS, least(SHOWS, shows)) + w.noise * noise());
                }
                const bool stays = drive_step(&d, &now, next);
                on = drive_think(&d) && stays;
            }
        }
        for (int x = 0; x < 3; x++)
            duty[x] = next[x];
        if (n % (long)(HANDLE_EVERY / period + 0.5) == 0) {
            looks = gives > (double)d.told_amps + HANDLE_AMPS ? looks + 1 : 0;
            if (looks == HANDLE_LOOKS)
                f.opens = least(f.opens, t - least(t, w.breaks_at));
        }
        f.astray = most(f.astray, fabs((double)d.astray));
        if (d.error && t >= w.breaks_at)
            f.fails = least(f.fails, t - w.breaks_at);
        if (w.breaks_at < EVER && (f.fails < EVER || f.opens < EVER))
            break;
        f.top = fmax(f.top, speed / TURNS);
        f.amps = fmax(f.amps, hypot(a, b));
        if (t > 1.2) {
            f.low = fmin(f.low, hypot(a, b));
            f.high = fmax(f.high, hypot(a, b));
        }
    }
    f.rpm = speed / TURNS;
    f.off = f.rpm != 0 ? (double)drive_rpm(&d) * (1 + w.clock) / f.rpm - 1 : 0;
    f.error = d.error;
    f.watts /= most(hurts, 1);
    f.over /= most(hurts, 1);
    return f;
}

static int bad, all;

/* The transistors of this one are sound, and nobody says otherwise: the sum of the three currents keeps half of the
 * limit away from it, but for the drift. */
static bool sums(const world *w, const found *f) {
    return f->astray < 0.5 * (double)CONFIG.amps_astray + 3 * fabs(w->drift) && f->opens == EVER;
}

/* `rpm` within 1 % at the end, the current steady, and nothing above what everything bears. */
static void holds(const char *what, world w, double rpm) {
    const found f = play(w);
    const bool good = f.error == 0 && fabs(f.rpm / rpm - 1) < 0.01 && fabs(f.off) < 0.005 &&
                      f.high - f.low < 1 + 4 * w.noise + 2 * fabs(w.gain) * f.high + 2 * fabs(w.drift) && f.amps < 40 &&
                      f.volts < 15.5 && sums(&w, &f);
    all++;
    bad += !good;
    if (!good)
        printf("FAIL %s: %.0f of %.0f turns, off by %.2f %%, %.1f .. %.1f A late, %.1f A and %.2f V at the most, "
               "%.2f A astray, error %d\n",
               what, f.rpm, rpm, 100 * f.off, f.low, f.high, f.amps, f.volts, f.astray, f.error);
}

/* This error in the end, and nothing above so many turns and volts. */
static void ends(const char *what, world w, int error, double top, double volts) {
    const found f = play(w);
    const bool good = f.error == error && f.top <= top && f.volts <= volts && sums(&w, &f);
    all++;
    bad += !good;
    printf("%s %s: error %d (%d), at most %.0f turns (%.0f), %.2f V (%.1f)\n", good ? "ok  " : "FAIL", what, f.error,
           error, f.top, top, f.volts, volts);
}

/* Something drives the wheel while the drive has nothing to do with it: an error soon, and until then no more charge
 * for the cells than they take for a moment. */
static void blown(double cells, double blow) {
    const found f = play((world){USUAL, .rpm = 8000, .cells = cells, .blows_at = 0.47, .blow = blow, .seconds = 1.2});
    const bool good = f.error == DRIVE_FAST && f.charges < 6;
    all++;
    bad += !good;
    printf("%s air from outside, %.0f mNm, cells of %.1f V: error %d (%d), at most %.1f A into the cells (6)\n",
           good ? "ok  " : "FAIL", 1000 * blow, cells, f.error, DRIVE_FAST, f.charges);
}

/* A transistor that lets through what it should not while the motor runs, at five levels with three voltages. The drive
 * sees an upper one: its current goes down through the shunt while the readings are taken. That of a lower one flows
 * only while nobody looks, and then the handle has to see that the pack gives more than the drive says. Where neither
 * notices anything it is said here and in the README, and it is no failure of this program. */
static void broken(double ohms, bool upper, double drive_s, double handle_s) {
    static const double speeds[5] = {8000, 12000, 16000, 20000, 30000}, cells[3] = {9.6, 11.1, 12.6};
    double soon = EVER, late = 0, opens = 0, cool = EVER, hot = 0, over = EVER, above = 0;
    int by_drive = 0, by_handle = 0, wrong = 0, says[10] = {0};
    for (int k = 0; k < 30; k++) {
        const found f =
            play((world){USUAL, .rpm = speeds[k % 5], .cells = cells[k / 5 % 3], .leg = k < 15 ? 0 : 2, .seconds = 2.6,
                         .breaks_at = 1.01, .upper = upper ? ohms : 0, .lower = upper ? 0 : ohms});
        cool = least(cool, f.watts), hot = most(hot, f.watts);
        over = least(over, f.over), above = most(above, f.over);
        if (f.fails < EVER)
            by_drive++, soon = least(soon, f.fails), late = most(late, f.fails), says[f.error]++;
        else if (f.opens < EVER)
            by_handle++, opens = most(opens, f.opens);
        wrong += f.fails > drive_s && f.opens > handle_s;
    }
    all++;
    bad += wrong > 0;
    printf("%s %.1f ohm across %s transistor, %.0f to %.0f W in it:", wrong ? "FAIL" : "ok  ", ohms,
           upper ? "an upper" : "a lower", cool, hot);
    if (by_drive)
        printf(" the drive lets go in %d of 30 after %.1f to %.1f ms", by_drive, 1000 * soon, 1000 * late);
    for (int e = 1; e < 10; e++)
        if (says[e])
            printf(", %d times error %d", says[e], e);
    if (by_drive)
        printf(";");
    if (by_handle)
        printf(" the handle opens in %d of 30 after %.2f s at the latest;", by_handle, opens);
    if (by_drive + by_handle < 30)
        printf(" NOBODY notices in %d of 30;", 30 - by_drive - by_handle);
    if (!upper)
        printf(" the pack gives %.1f to %.1f A more than the drive says;", over, above);
    puts("");
}

/* The same from the first moment: off before the rotor has moved. */
static void born_broken(double ohms) {
    const found f = play((world){USUAL, .breaks_at = 0, .upper = ohms, .seconds = 0.5});
    const bool good = f.error == DRIVE_ASTRAY && f.top < 1;
    all++;
    bad += !good;
    printf("%s a start with %.1f ohm across an upper transistor: error %d, %.0f turns", good ? "ok  " : "FAIL", ohms,
           f.error, f.top);
    if (f.fails < EVER)
        printf(", %.1f ms after the command", 1000 * f.fails - 20);
    puts("");
}

/* The drive does not count on the third current where the lower transistor lets go too soon after it has been seen, and
 * always on the two others. That says something only if the third one is the last, and if the drive knows when. */
static void looks_in_time(void) {
    const double shortest = (1 - (double)CONFIG.duty_most) / (double)CONFIG.hertz / 2;
    const double left[3] = {shortest - seen_after[0], shortest - seen_after[1], (double)CONFIG.third_s - seen_after[2]};
    const bool good = left[0] >= ROOM && left[1] >= ROOM && left[2] >= ROOM;
    all++;
    bad += !good;
    printf("%s the currents are seen %.3f, %.3f and %.3f us after the middle, %.3f, %.3f and %.3f us before the drive "
           "stops to count on them\n",
           good ? "ok  " : "FAIL", 1e6 * seen_after[0], 1e6 * seen_after[1], 1e6 * seen_after[2], 1e6 * left[0],
           1e6 * left[1], 1e6 * left[2]);
}

int main(void) {
    double until[3];
    chip_sees(until);
    for (int x = 0; x < 3; x++)
        seen_after[x] = until[PHASE[x]];
    looks_in_time();
    static const double speeds[4][2] = {{5000, 11.1}, {12000, 9.6}, {20000, 11.1}, {30000, 12.6}};
    for (int s = 0; s < 4; s++) {
        const double rpm = speeds[s][0], cells = speeds[s][1], gets = rpm > 26400 ? 26400 : rpm;
#define WITH(...) ((world){USUAL, .rpm = rpm, .cells = cells, __VA_ARGS__})
        holds("as assumed", WITH(.turns = 0), gets);
        for (int k = 0; k < 5; k++) {
            static const double cools[5] = {0.5, 0.7, 0.85, 1.3, 1.6};
            holds("a winding that is colder or hotter than when it was measured", WITH(.cools = cools[k]), gets);
        }
        holds("the same with little flux", WITH(.cools = 0.6, .flux = 2.75e-4), gets);
        holds("the same with little inductance", WITH(.cools = 0.7, .henries = 2.5e-6), gets);
        holds("the same with much inductance", WITH(.cools = 0.7, .henries = 12e-6), gets);
        holds("the same with much inertia", WITH(.cools = 0.6, .inertia = 9e-6), gets);
        holds("half the resistance", WITH(.ohms = 0.015), gets);
        holds("little inertia", WITH(.inertia = 2.5e-6), gets);
        holds("much noise", WITH(.noise = 0.5), gets);
        holds("amplifiers that do not agree", WITH(.gain = ODD), gets);
        holds("the same the other way round, and drift", WITH(.gain = -ODD, .drift = DRIFT), gets);
        holds("a rotor that turns the other way", WITH(.turns = -3000), gets);
        holds("a rotor that turns already", WITH(.turns = 12000), gets);
        /* The speed is as good as the clock of the chip, and the drive adds no more than the 1 % of `holds`. */
        holds("a clock that is too slow", WITH(.clock = CLOCK_SLOW), gets * (1 + CLOCK_SLOW));
        holds("a clock that is too fast", WITH(.clock = CLOCK_FAST), gets * (1 + CLOCK_FAST));
    }
    holds("a rotor caught at full speed", (world){USUAL, .turns = 25000, .cells = 12.6}, 20000);

    ends("all of the air gone at full speed", (world){USUAL, .rpm = 30000, .cells = 12.6, .calm_at = 1.2}, 0, 26640,
         13.5);
    /* A hand before the inlet and all of the air gone at once, with a clock that is too fast: the machine promises
     * 27 000 turns at the most. Nobody has weighed the wheel, so it may have half of what the drawings say. */
    ends("the greatest load gone at full speed, a fast clock",
         (world){USUAL, .rpm = 30000, .cells = 12.6, .calm_at = 1.2, .air = 4.13e-9, .clock = CLOCK_FAST}, 0, 27000,
         13.5);
    ends("the same with a wheel of half the weight",
         (world){USUAL, .rpm = 30000, .cells = 12.6, .calm_at = 1.2, .air = 4.13e-9, .clock = CLOCK_FAST,
                 .inertia = 3.32e-6},
         0, 27000, 13.5);
    ends("no air from the start", (world){USUAL, .rpm = 30000, .cells = 12.6, .calm_at = 0}, 0, 26640, 13.5);
    ends("air from outside",
         (world){USUAL, .rpm = 8000, .cells = 12.6, .blows_at = 0.47, .blow = 0.08, .seconds = 0.65}, 6, 32000, 13.5);
    static const double cells[4] = {9, 9.6, 11.1, 12.6};
    for (int k = 0; k < 8; k++)
        blown(cells[k % 4], k < 4 ? 0.08 : 0.05);
    /* Nobody drives the wheel here, it is only faster than the bridge has voltage for, and gives current back until it
     * is not: no error. */
    for (int k = 0; k < 3; k++) {
        static const double air[3] = {3.06e-9, 0.5e-9, 0};
        const world fast = {USUAL, .rpm = 30000, .cells = 11.1, .air = air[k], .seconds = 2.2};
        world w = fast;
        w.sags_at = 1.4, w.sags_to = 9.2;
        ends("cells that sag at full speed", w, 0, 26640, 13.5);
        w = fast;
        w.cells = 9.6, w.later_at = 1.4, w.later = 8000;
        ends("from full speed down to the lowest level", w, 0, 26640, 13.5);
        w.inertia = 9e-6;
        ends("the same with much inertia", w, 0, 26640, 13.5);
    }
    /* What a start and a stop put back stays in the capacitors, and they may have a fifth less than they say. */
    ends("cells that take nothing back", (world){USUAL, .cells = 12.6, .stops_at = 1, .farads = 56e-6, .one_way = true},
         0, 20200, 13.1);
    ends("the pack gone at 8000 turns", (world){USUAL, .rpm = 8000, .gone_at = 1}, 4, 8100, 13.5);
    ends("the pack gone at full speed", (world){USUAL, .rpm = 30000, .cells = 12.6, .gone_at = 1.4}, 4, 26640, 13.5);
    ends("something in the blades", (world){USUAL, .jams_at = 1, .seconds = 3}, 2, 20200, 13.5);
    /* The motor holds 30 A then, and letting go of them lifts the supply of full cells by 1.8 V for a moment, whatever
     * the amplifiers say. That is above the 13.5 V that all of the board bears for good, and below the 25 V of the
     * capacitors, which are the parts that bear the least. */
    ends("something in the blades at full speed, amplifiers that do not agree, and drift",
         (world){USUAL, .rpm = 30000, .cells = 12.6, .jams_at = 1.3, .seconds = 3, .gain = ODD, .drift = DRIFT}, 2,
         26640, 14.5);
    ends("the same with drift the other way",
         (world){USUAL, .rpm = 30000, .cells = 12.6, .jams_at = 1.3, .seconds = 3, .gain = ODD, .drift = -DRIFT}, 2,
         26640, 14.5);
    ends("a stop", (world){USUAL, .stops_at = 1}, 0, 20200, 13.5);

    const double looks = (HANDLE_LOOKS + 1) * HANDLE_EVERY;
    broken(0.3, true, 0.002, 0);
    broken(1, true, 0.005, 0);
    broken(3, true, 0.02, 0);
    broken(0.3, false, 0.15, looks);
    broken(1, false, 0, looks);
    broken(3, false, EVER, EVER);
    born_broken(0.3);
    born_broken(1);
    born_broken(3);
    printf("%d of %d good\n", all - bad, all);
    return bad > 0;
}
