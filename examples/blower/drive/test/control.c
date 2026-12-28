/* control.c - fw/drive.c against a motor, a fan and a supply of a few equations, some hundred times as fast as `nihilo
 * sim`:
 *
 *     clang -O2 -Wall -Wextra -Wno-initializer-overrides -I../fw -I../../../../registry/firmware/foc control.c ../fw/drive.c \
 *         ../../../../registry/firmware/foc/foc.c -lm -o control && ./control
 *
 * It averages the pulses over a period and knows neither edges nor heat: what it finds good has to hold in the
 * scenarios of hw/main.nhl, too. It is here for the many motors that nobody has time to play there, and for a fault
 * that no scenario had shown: a winding that is colder than when it was measured let the current swing up to 39 A. */
#include "drive.h"

#include <math.h>
#include <stdio.h>
#include <stdlib.h>

#define EVER 1e9
#define TURNS (3.14159265358979 / 30)

typedef struct world {
    double ohms, henries, flux, inertia, air; /* a phase with all in its way; Nm s2 of the fan */
    double cells, noise;                      /* V; A of each reading */
    double cools;                             /* by this the resistance changes after 0.9 s, at one moment */
    double turns;                             /* a minute, before the start */
    double calm_at, blows_at, blow;           /* s: all of the air is gone; from outside comes a torque, Nm */
    double gone_at, jams_at, stops_at;        /* s: the pack; something in the blades; `v 0` */
    double rpm, seconds;                      /* that is asked for, and how long */
} world;

#define USUAL                                                                                                          \
    .ohms = 0.0285, .henries = 5e-6, .flux = 3.083e-4, .inertia = 4.14e-6, .air = 3.06e-9, .cells = 11.1,              \
    .noise = 0.1, .cools = 1, .calm_at = EVER, .blows_at = EVER, .gone_at = EVER, .jams_at = EVER, .stops_at = EVER,   \
    .rpm = 20000, .seconds = 1.6

typedef struct found {
    double rpm, top;    /* at the end, and the most */
    double low, high;   /* A in the motor after 1.2 s */
    double volts, amps; /* the most there was */
    double off;         /* share by which the speed that it tells is wrong in the end */
    int error;
} found;

/* As in fw/main.c. */
static const drive_config CONFIG = {
    .hertz = 30000,
    .dead_s = 200e-9f,
    .duty_most = 0.9475f,
    .third_s = 1.2e-6f,
    .poles = 7,
    .flux = 3.083e-4f,
    .ohms = 0.029f,
    .henries = 5e-6f,
    .inertia = 4.14e-6f,
    .amps_most = 30,
    .amps_long = 15,
    .amps_trip = 42,
    .amps_push = 12,
    .amps_weak = 5,
    .supply_long = 12,
    .supply_most = 18,
    .supply_s = 1,
    .volts_full = 9.6f,
    .volts_least = 8.8f,
    .pack_ohms = 0.07f,
    .volts_trip = 15,
    .volts_jump = 2,
    .rpm_least = 3000,
    .rpm_most = 26400,
    .rpm_fault = 28000,
    .fault_s = 0.02f,
    .ramp = 4000,
};

static double noise(void) {
    double sum = -1.5;
    for (int i = 0; i < 3; i++)
        sum += (double)rand() / RAND_MAX;
    return sum;
}

static found play(world w) {
    enum { STEPS = 50 };
    const double period = 1 / (double)CONFIG.hertz, h = period / STEPS;
    /* The pack: 71 mohm and 0.3 uH; six capacitors of 22 uF, of which some 70 uF are left at 12 V. */
    const double pack_ohms = 0.071, pack_henries = 0.3e-6, farads = 70e-6;
    double a = 0, b = 0, volts = w.cells, seen = w.cells, flows = 0, angle = 1, speed = w.turns * TURNS;
    float duty[3] = {0}, next[3] = {0};
    bool on = false;
    found f = {.low = EVER};
    drive d;
    drive_init(&d, &CONFIG);
    srand(1);
    for (long n = 0; n < (long)(w.seconds / period); n++) {
        const double t = (double)n * period;
        drive_wants(&d, t < 0.02 || t >= w.stops_at ? 0 : (float)w.rpm);
        if (t > 0.9) {
            w.ohms *= w.cools;
            w.cools = 1;
        }
        for (int s = 0; s < STEPS; s++) {
            const double sine = sin(7 * angle), cosine = cos(7 * angle), turn = 7 * speed * w.flux, ea = -turn * sine,
                         eb = turn * cosine;
            const double phase[3] = {a, -0.5 * a + 0.8660254 * b, -0.5 * a - 0.8660254 * b};
            double va = ea, vb = eb, drawn = 0;
            if (on) {
                double node[3];
                for (int x = 0; x < 3; x++) {
                    /* While neither transistor conducts the current chooses the diode. */
                    const double sway = phase[x] * 8 * w.henries / (volts * period), way = sway > 1    ? 1
                                                                                           : sway < -1 ? -1
                                                                                                       : sway;
                    const double share = duty[x] > 0 ? duty[x] - (double)CONFIG.dead_s / period * way : 0;
                    node[x] = share * volts;
                    drawn += share * phase[x];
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
            volts += (flows - drawn - 0.03) / farads * h;
            seen += (volts - seen) * h / 18e-6;
            f.volts = t > 0.02 ? fmax(f.volts, volts) : 0;

            if (s == STEPS / 2) {
                drive_sample now = {.volts = (float)seen};
                for (int x = 0; x < 3; x++) {
                    /* The amplifier settles while the lower transistor conducts; the third reading comes last. */
                    const double lower = (1 - duty[x]) * period / 2,
                                 settled = 1 - exp(-fmax(lower - 200e-9, 0) / 0.3e-6);
                    const double is = !on || (x == 2 && lower < 1.2e-6) ? 0 : phase[x] * settled;
                    now.amps[x] = (float)(is + w.noise * noise());
                }
                const bool stays = drive_step(&d, &now, next);
                on = drive_think(&d) && stays;
            }
        }
        for (int x = 0; x < 3; x++)
            duty[x] = next[x];
        f.top = fmax(f.top, speed / TURNS);
        f.amps = fmax(f.amps, hypot(a, b));
        if (t > 1.2) {
            f.low = fmin(f.low, hypot(a, b));
            f.high = fmax(f.high, hypot(a, b));
        }
    }
    f.rpm = speed / TURNS;
    f.off = f.rpm != 0 ? (double)drive_rpm(&d) / f.rpm - 1 : 0;
    f.error = d.error;
    return f;
}

static int bad, all;

/* `rpm` within 1 % at the end, the current steady, and nothing above what everything bears. */
static void holds(const char *what, world w, double rpm) {
    const found f = play(w);
    const bool good = f.error == 0 && fabs(f.rpm / rpm - 1) < 0.01 && fabs(f.off) < 0.005 &&
                      f.high - f.low < 1 + 4 * w.noise && f.amps < 40 && f.volts < 15.5;
    all++;
    bad += !good;
    if (!good)
        printf("FAIL %s: %.0f of %.0f turns, off by %.2f %%, %.1f .. %.1f A late, %.1f A and %.2f V at the most, error "
               "%d\n",
               what, f.rpm, rpm, 100 * f.off, f.low, f.high, f.amps, f.volts, f.error);
}

/* This error in the end, and nothing above so many turns and volts. */
static void ends(const char *what, world w, int error, double top, double volts) {
    const found f = play(w);
    const bool good = f.error == error && f.top <= top && f.volts <= volts;
    all++;
    bad += !good;
    printf("%s %s: error %d (%d), at most %.0f turns (%.0f), %.2f V (%.1f)\n", good ? "ok  " : "FAIL", what, f.error,
           error, f.top, top, f.volts, volts);
}

int main(void) {
    static const double speeds[4][2] = {{5000, 11.1}, {12000, 9.6}, {20000, 11.1}, {30000, 12.6}};
    for (int s = 0; s < 4; s++) {
        const double rpm = speeds[s][0], cells = speeds[s][1], gets = rpm > 26400 ? 26400 : rpm;
#define WITH(...)                                                                                                      \
    (world) {                                                                                                          \
        USUAL, .rpm = rpm, .cells = cells, __VA_ARGS__                                                                 \
    }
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
        holds("a rotor that turns the other way", WITH(.turns = -3000), gets);
        holds("a rotor that turns already", WITH(.turns = 12000), gets);
    }
    holds("a rotor caught at full speed", (world){USUAL, .turns = 25000, .cells = 12.6}, 20000);

    ends("all of the air gone at full speed", (world){USUAL, .rpm = 30000, .cells = 12.6, .calm_at = 1.2}, 0, 26640,
         13.5);
    ends("no air from the start", (world){USUAL, .rpm = 30000, .cells = 12.6, .calm_at = 0}, 0, 26640, 13.5);
    ends("air from outside",
         (world){USUAL, .rpm = 8000, .cells = 12.6, .blows_at = 0.47, .blow = 0.08, .seconds = 0.65}, 6, 32000, 13.5);
    ends("the pack gone at 8000 turns", (world){USUAL, .rpm = 8000, .gone_at = 1}, 4, 8100, 13.5);
    ends("the pack gone at full speed", (world){USUAL, .rpm = 30000, .cells = 12.6, .gone_at = 1.4}, 4, 26640, 13.5);
    ends("something in the blades", (world){USUAL, .jams_at = 1, .seconds = 3}, 2, 20200, 13.5);
    ends("a stop", (world){USUAL, .stops_at = 1}, 0, 20200, 13.5);
    printf("%d of %d good\n", all - bad, all);
    return bad > 0;
}
