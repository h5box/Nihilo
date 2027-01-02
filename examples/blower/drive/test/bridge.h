/* bridge.h - for the worlds of control.c and heat.c: the numbers of the program, and what the dead time takes from a
 * phase. */
#pragma once

#include "drive.h"
#include "phases.h"

/* As in fw/main.c. */
static const drive_config CONFIG = {
    .hertz = 30000,
    .dead_s = 200e-9f,
    .duty_most = 0.9475f,
    .third_s = THIRD_SEEN_S + THIRD_ROOM_S,
    .poles = 7,
    .flux = 3.083e-4f,
    .ohms = 0.029f,
    .henries = 5e-6f,
    .inertia = 4.14e-6f,
    .amps_most = 30,
    .amps_long = 15,
    .amps_trip = 42,
    .amps_astray = 2.5f,
    .astray_s = 0.01f,
    .amps_push = 12,
    .amps_weak = 5,
    .supply_long = 12,
    .supply_most = 18,
    .supply_s = 1,
    .supply_back = 1,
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

static double least(double a, double b) {
    return a < b ? a : b;
}
static double most(double a, double b) {
    return a > b ? a : b;
}

/* While neither transistor of a phase conducts, its current chooses the diode: at the edge up a current into the motor
 * keeps the phase low for the dead time, at the edge down one out of the motor keeps it high. So what counts is the
 * current at each edge, and that differs from the one in the middle of the pulses by the ripple up to there. The ripple
 * comes from the phases that switched before, so there is hardly any while all three have the same share, as with a
 * rotor that stands still.
 *
 * Returns by how many dead times the pulse of phase x is shorter, -1 to 1. `amps` are those in the middle, `share` the
 * three duties. */
static double shorter(const double amps[3], const float share[3], int x, double volts, double period, double henries) {
    const double mean = (share[0] + share[1] + share[2]) / 3, edge = (1 - share[x]) * period / 2;
    double star = 0;
    for (int y = 0; y < 3; y++)
        star += volts / 3 * most(edge - (1 - share[y]) * period / 2, 0);
    const double ripple = (star + volts * (share[x] - mean) * edge) / henries;
    /* A transistor takes a few ns to discharge what the node holds: 0.3 A do it within the dead time. */
    const double up = (amps[x] - ripple) / 0.3, down = (amps[x] + ripple) / 0.3;
    return 0.5 * (most(-1, least(1, up)) + most(-1, least(1, down)));
}
