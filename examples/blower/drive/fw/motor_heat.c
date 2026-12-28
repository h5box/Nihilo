/* motor_heat.c - see motor_heat.h. All that is known of the way of the heat is a guess until somebody has measured the
 * first bell. */
#include "motor_heat.h"

/* J/K, and K/W to the air at full speed. Estimate, replace after measuring the first bell: 32 g of iron, copper and
 * magnets; and 6 K/W in a free stream by a sum of the ways of the heat, some 11 with the inlet or the outlet shut.
 * Nothing tells the program which of them it is, so it takes 7: with that no case of test/heat.c gets above 120 C. */
#define HEAT_J_K 13.0f
#define HEAT_K_W 7.0f
/* K/W with a fan that stands. Estimate, replace after measuring the first bell. Between that and `FULL_WIND`, rad/s, 21
 * 000 turns a minute, the air takes more as the speed grows. */
#define HEAT_STILL_K_W 20.0f
#define FULL_WIND 2199.0f

/* Ohms of a phase at 25 C: half of 50 mohm between two wires, by the maker; 1.9 of a transistor and 2 of a shunt. */
#define WINDING 0.025f
#define IN_ITS_WAY 0.0039f
#define COPPER_K 0.0039f
/* Nm, and Nm for each rad/s: iron and friction as in packages/my/motor, an estimate. */
#define DRAG 0.002f
#define DRAG_SPEED 1.4e-6f

/* K over the thermistor, and C, from which on the wheel gets slower: by 1800 turns for each kelvin more. The wheel is
 * of PA12, of which nobody tells anything above 100 C, and its bell is cooler than the winding. The second one counts
 * where there is no air: then the board gets warm. */
#define WARMEST_ABOVE 75.0f
#define WARMEST 115.0f
#define SLOWER 1800.0f
#define FASTEST 26400.0f
/* Turns a minute that the motor bears for good. */
#define BORNE 12000.0f

/* So far, as a share, the resistance can be off: 8 % of the motor's, an estimate, for the maker states no tolerance,
 * and 4 of the measurement, which is what it gets too little in the scenarios. That is as much as 36 K in a cold
 * winding and 45 K in a hot one. */
#define DOUBT 0.12f

static float within(float x, float least, float most) {
    return x < least ? least : x > most ? most : x;
}

/* Of a winding that shows so many ohms */
static float celsius(float ohms) {
    return 25 + (ohms - IN_ITS_WAY - WINDING) / (WINDING * COPPER_K);
}

void motor_heat_starts(motor_heat *h, float ohms, float board) {
    if (!(ohms > 0)) {
        /* A rotor that turns when the chip wakes up has just run, and nobody knows for how long. */
        if (!h->known)
            h->above = WARMEST_ABOVE;
        h->known = true;
        return;
    }
    /* Never at cold: as warm as a winding may be that shows no more than this. */
    const float most = celsius(ohms / (1 - DOUBT)) - board, least = celsius(ohms / (1 + DOUBT)) - board;
    if (!h->known)
        h->above = within(most, 0, WARMEST_ABOVE);
    else if (h->above < least)
        h->above = within(least, 0, WARMEST_ABOVE); /* the count has lost its way */
    h->known = true;
}

void motor_heat_step(motor_heat *h, float amps2, float rad_s, float seconds) {
    const float speed = rad_s < 0 ? -rad_s : rad_s;
    /* The winding as warm as it may get: this errs by a watt at the most. */
    const float copper = 1.5f * amps2 * WINDING * (1 + COPPER_K * (WARMEST - 25));
    const float iron = speed * (DRAG + DRAG_SPEED * speed);
    const float wind = within(speed / FULL_WIND, 0, 1);
    const float way = 1 / HEAT_STILL_K_W + (1 / HEAT_K_W - 1 / HEAT_STILL_K_W) * wind;
    h->above += (copper + iron - h->above * way) * seconds / HEAT_J_K;
}

float motor_heat_allows(const motor_heat *h, float board) {
    const float most = WARMEST - board < WARMEST_ABOVE ? WARMEST - board : WARMEST_ABOVE;
    return within(FASTEST - SLOWER * (h->above - most), BORNE, FASTEST);
}
