/* heat.c - the count of the motor's heat in fw/motor_heat.c against a motor and a board of two equations, minutes in a
 * blink:
 *
 *     clang -O2 -Wall -Wextra -I../fw heat.c ../fw/motor_heat.c -lm -o heat && ./heat
 *
 * The numbers of this world are guesses like those of the program (README.md, "What is a guess"); what is shown is that
 * the count and the limits hold together, also where the world is worse than the program believes. */
#include "motor_heat.h"

#include <math.h>
#include <stdio.h>

#define TURNS (3.14159265 / 30)

typedef struct world {
    double room;         /* C */
    double wind, still;  /* K/W from the motor to the air at 21 000 turns and more, and with a fan that stands */
    double board, dead;  /* K/W from the board to the air with the fan at full speed, and without any stream */
    double motor, plate; /* C, of the motor as a whole and of the board at its thermistor */
    double hottest;
    double rpm, slowest, jerk; /* turns a minute; the last for each second */
} world;

static const world OPEN = {.room = 25, .wind = 6, .still = 20, .board = 9, .dead = 43, .motor = 25, .plate = 25};

/* `seconds` in which the handle asks for `rpm`; 0: the fan is off. */
static void run(world *w, motor_heat *h, double rpm, double seconds, bool chip) {
    const double step = 0.005;
    for (double t = 0; t < seconds; t += step) {
        const double before = w->rpm, most = chip ? motor_heat_allows(h, (float)w->plate) : 0,
                     want = rpm < most ? rpm : most;
        /* Up along the ramp of the program, down as the air slows it. */
        w->rpm = want > w->rpm + 38000 * step   ? w->rpm + 38000 * step
                 : want < w->rpm - 13000 * step ? w->rpm - 13000 * step
                                                : want;
        const double rad = w->rpm * TURNS, drag = rad > 1 ? 0.002 + 1.4e-6 * rad : 0;
        const double amps = (3.06e-9 * rad * rad + drag) / 0.0032367, amps2 = amps * amps + (rad > 1 ? 6 : 0);
        const double share = w->rpm < 21000 ? w->rpm / 21000 : 1;
        const double way = 1 / w->still + (1 / w->wind - 1 / w->still) * share;
        const double copper = 1.5 * 0.025 * (1 + 0.0039 * (w->motor - 25)) * amps2;
        w->motor += (copper + drag * rad - (w->motor - w->room) * way) * step / 13;
        /* 0.5 W that it always takes, 1.9 W at 26 400 turns; 5 J/K. */
        const double watts = chip ? 0.5 + 1.4 * pow(w->rpm / 26400, 2.5) : 0;
        const double cools = 1 / w->dead + (1 / w->board - 1 / w->dead) * (w->rpm < 26400 ? w->rpm / 26400 : 1);
        w->plate += (watts - (w->plate - w->room) * cools) * step / 5;
        if (chip)
            motor_heat_step(h, (float)amps2, (float)rad, (float)step);
        if (w->motor > w->hottest)
            w->hottest = w->motor;
        if (want >= before - 1 && w->rpm < before - 1)
            w->jerk = 1e9;
        if (rpm > 0 && before <= rpm && w->rpm < before && (before - w->rpm) / step > w->jerk)
            w->jerk = (before - w->rpm) / step;
    }
}

/* What the program measures at a start: `off` as a share of the resistance. */
static float ohms(const world *w, double off) {
    return (float)((0.0039 + 0.025 * (1 + 0.0039 * (w->motor - 25))) * (1 + off));
}

static int bad;
static void expect(const char *what, double is, double least, double most) {
    const bool good = is >= least && is <= most;
    printf("  %s %-58s %9.1f   (%.0f .. %.0f)\n", good ? "ok  " : "FAIL", what, is, least, most);
    bad += !good;
}

static world three_minutes(world w, double off, double rpm, const char *name) {
    motor_heat h = {0};
    printf("%s\n", name);
    run(&w, &h, 0, 0.3, true);
    motor_heat_starts(&h, ohms(&w, off), (float)w.plate);
    run(&w, &h, rpm, 2, true);
    w.jerk = 0;
    double full = 2;
    for (; full < 180 && w.rpm > 0.98 * (rpm < 26400 ? rpm : 26400); full += 1)
        run(&w, &h, rpm, 1, true);
    run(&w, &h, rpm, 180 - full, true);
    printf("       %.0f s at full speed, then %.0f turns; motor %.0f C, counted %.0f, board %.0f\n", full, w.rpm,
           w.motor, w.plate + h.above, w.plate);
    return w;
}

int main(void) {
    world w = three_minutes(OPEN, 0, 30000, "Full speed for three minutes, from cold");
    expect("warmest, C", w.hottest, 0, 115);
    expect("turns after three minutes", w.rpm, 17000, 22000);
    expect("slower by so many turns in a second at the most", w.jerk, 0, 1500);

    w = three_minutes(OPEN, -0.12, 30000, "The same, with a winding that shows 12 % less than it has");
    expect("warmest, C", w.hottest, 0, 115);
    world hot = OPEN;
    hot.room = hot.motor = hot.plate = 40;
    w = three_minutes(hot, 0, 30000, "The same in a room of 40 C");
    expect("warmest, C", w.hottest, 0, 120);
    world worse = OPEN;
    worse.wind = 9, worse.still = 30;
    w = three_minutes(worse, 0, 30000,
                      "The same, with a motor that the air cools by a third less than the program believes");
    expect("warmest, C", w.hottest, 0, 120);

    printf("Off and on again while hot, ten times: 30 s of full speed, the chip without supply for 3 s\n");
    for (int k = 0; k < 3; k++) {
        const double off[3] = {0, -0.12, 0.12};
        motor_heat h = {0};
        w = OPEN;
        for (int n = 0; n < 10; n++) {
            h = (motor_heat){0};
            run(&w, &h, 0, 0.3, true);
            motor_heat_starts(&h, w.rpm > 1500 ? 0 : ohms(&w, off[k]), (float)w.plate);
            run(&w, &h, 30000, 30, true);
            run(&w, &h, 0, 3, false);
        }
        char text[80];
        snprintf(text, sizeof text, "warmest, C, resistance off by %.0f %%", 100 * off[k]);
        expect(text, w.hottest, 0, 120);
    }

    printf("Off for 20 s with the chip awake, and on again\n");
    motor_heat h = {0};
    w = OPEN;
    motor_heat_starts(&h, ohms(&w, 0), 25);
    run(&w, &h, 30000, 180, true);
    const double before = w.plate + h.above;
    run(&w, &h, 0, 20, true);
    expect("counted, C less", before - (w.plate + h.above), 0, 25);
    motor_heat_starts(&h, ohms(&w, 0), (float)w.plate);
    run(&w, &h, 30000, 60, true);
    expect("warmest, C", w.hottest, 0, 115);

    world shut = OPEN;
    shut.wind = 11, shut.board = 43;
    w = three_minutes(
        shut, 0, 20000,
        "No air at 20000 turns, from cold: 11 K/W for the motor, and the board as in a room without wind");
    expect("warmest, C", w.hottest, 0, 120);
    w.hottest = 0;
    shut.motor = 100, shut.plate = 45;
    w = three_minutes(shut, -0.12, 20000,
                      "The same, with a motor of 100 C to begin with, and a resistance that shows 12 % less");
    expect("warmest, C", w.hottest, 0, 120);
    shut.motor = shut.plate = shut.room = 40;
    w = three_minutes(shut, 0, 20000, "No air at 20000 turns in a room of 40 C");
    expect("warmest, C", w.hottest, 0, 120);
    return bad > 0;
}
