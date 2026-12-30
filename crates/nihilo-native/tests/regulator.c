/* The piece of a regulator with which Newton's method goes on: the first behind the one that it
 * comes from, on the straight way to where it wants to go. Looked for here step by step. */
#include "circuit_tables.h"
#include <stdio.h>

static double between(unsigned *dice, double low, double high) {
    *dice = *dice * 1664525u + 1013904223u;
    return low + (high - low) * (*dice >> 8) / 16777216.0;
}

static int walk(const nh_ldo *l, nh_footing at, double vin, double vout) {
    enum { STEPS = 20000 };
    for (int i = 1; i <= STEPS; i++) {
        double share = (double)i / STEPS;
        int zone = nh_regulator_zone(l, at.vin + share * (vin - at.vin), at.vout + share * (vout - at.vout));
        if (zone != at.zone)
            return zone;
    }
    return at.zone;
}

static int compare(const nh_ldo *l, double in, double out, double vin, double vout) {
    nh_footing at = {nh_regulator_zone(l, in, out), in, out};
    int wanted = walk(l, at, vin, vout), from = at.zone;
    /* An end in the same piece solves the circuit, whatever lies on the way. */
    if (nh_regulator_zone(l, vin, vout) == from)
        wanted = from;
    nh_regulate(l, vin, vout, &at);
    if (at.zone != wanted)
        printf("from %.9g %.9g in piece %d to %.9g %.9g: piece %d, and the first is %d\n", in, out, from, vin, vout,
               at.zone, wanted);
    return at.zone != wanted;
}

int main(void) {
    /* The supply of the gates of a DRV8323, full, as an emergency stop lets go. */
    nh_ldo l = {.ramp = 1,
                .volts = 11,
                .line = 1e-3,
                .per_out = 50,
                .dropout_volts = 1,
                .per_waking = 4,
                .per_drop = 2,
                .limit = 12,
                .shorted = 12};
    int wrong = compare(&l, 16.17829212, 11.00518043, 16.17829212, 0);
    /* And with less current into a short circuit. */
    nh_ldo folded = l;
    folded.shorted = 3;
    folded.per_volts = 1.0 / 8;
    unsigned dice = 1;
    for (int i = 0; i < 2000; i++) {
        const nh_ldo *which = i % 2 ? &l : &folded;
        l.iq = folded.iq = i % 3 ? 0 : 1e-3;
        double most = i % 4 < 2 ? 30 : 1.5, vin = between(&dice, 0, most), other = between(&dice, 0, 30);
        wrong += compare(which, vin, between(&dice, -2, 14), other, between(&dice, -2, 14));
    }
    printf("%d wrong\n", wrong);
    return wrong > 0;
}
