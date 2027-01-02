/* drive.h - turns a fan on a brushless motor without a sensor, in portable C: currents and volts in, duties out.
 *
 * The voltage that the magnets induce tells where they are. It is not looked at itself but added up: what the bridge
 * applied, less what the copper took, is the flux in the windings, and without the part that the current makes it is
 * that of the magnets, whose size is known and whose direction is what the control needs. That works from some 1000 rpm
 * on. Below, a current of constant size takes the rotor along at a pace that the drive gives.
 *
 * Resistance and inductance stand on no page of the motor that this was made for, so they are measured at each start.
 *
 * Amplitudes are those of a phase, as in foc.h; speeds and angles are those of the field, `poles` times the shaft's. */
#ifndef DRIVE_H
#define DRIVE_H

#include "foc.h"

/* The numbers that the handle is told. */
typedef enum {
    DRIVE_GOOD,
    DRIVE_AMPS,    /* more current than there should ever be */
    DRIVE_BLOCKED, /* something holds the rotor */
    DRIVE_HOT,
    DRIVE_VOLTS,  /* the cells are empty */
    DRIVE_LOST,   /* the rotor is not where it should be, over and over */
    DRIVE_FAST,   /* it turns faster than the wheel bears, or than the supply can hold, and something else turns it */
    DRIVE_ASTRAY, /* a phase takes current that does not come back through the two others */
} drive_error;

typedef struct drive_config {
    float hertz;     /* periods in a second: one look, one answer */
    float dead_s;    /* in which neither transistor of a phase conducts */
    float duty_most; /* the lower transistors conduct for the rest, so that there is a current to be seen */
    float third_s;   /* so long after the middle the third lower transistor has to conduct for its current to count */

    float poles;   /* pairs of them */
    float flux;    /* Wb, the peak of what the magnets lead through a phase */
    float ohms;    /* of a phase with all that is in its way: where the measurement makes no sense */
    float henries; /* of a phase: the same */
    float inertia; /* kg m2, rotor and fan */

    float amps_most;   /* that the motor gets for a short time, */
    float amps_long;   /* and for good */
    float amps_trip;   /* everything off */
    float amps_astray; /* further from nothing than this the sum of the three, smoothed by */
    float astray_s;    /* so much, is only when a transistor, or something beside it, lets through what it should not */
    float amps_push;   /* at the start */
    float amps_weak;   /* against the magnets, where the voltage does not suffice */
    float supply_long; /* A out of the pack for good, */
    float supply_most; /* and for `supply_s` */
    float supply_s;
    float supply_back; /* A into the pack: more than that for `fault_s` comes only from a rotor that is driven */
    float volts_full;  /* from here down less current is taken out of the pack, */
    float volts_least; /* and here it stops */
    float pack_ohms;   /* between the cells and the place where the supply is measured */
    float volts_trip;
    float volts_jump; /* so far from its mean the supply comes only when the pack has gone */

    float rpm_least, rpm_most; /* that it can hold; what is asked for is brought in between */
    float rpm_fault,
        fault_s; /* faster than this for so long is an error: something else drives it, or the control has gone wrong */
    float ramp;  /* rad/s2 of the shaft, while it gets faster */
} drive_config;

typedef struct drive_sample {
    float amps[3]; /* into the motor, in the middle of a period */
    float volts;   /* of the supply */
} drive_sample;

typedef struct drive {
    drive_config c;
    float period, per_flux; /* s, 1/Wb */

    /* Who changes it: main(). Each is one word, so the interrupt never sees half of one. */
    volatile float wanted; /* rad/s of the field, 0: stop */
    volatile float share;  /* of the current, as heat allows it */
    volatile float most;   /* rad/s of the field: no faster, whatever is wanted */
    volatile int refused;  /* an error that main() has found */
    volatile bool forgive; /* v 0 was heard: errors are over */
    /* Who changes it: the interrupt. */
    volatile int error;
    volatile float told_speed, told_amps, told_volts; /* rad/s of the field, A out of the pack, V */
    volatile float told_square;                       /* A2, of the current as the peak of a phase, smoothed */
    volatile uint32_t starts;                         /* so often the rotor has been taken hold of */
    volatile bool felt_ohms;                          /* `ohms` was measured for the last of them */

    int state;
    uint32_t since; /* periods */
    uint32_t mute;  /* periods for which the transistors still rest although the control is at work */
    int stumbles;
    uint32_t steady; /* periods of undisturbed running */

    foc_tuning tuning;
    foc_loop loop;
    float ohms, henries;
    float least;    /* rad/s of the field below which it is not to be trusted */
    float fault;    /* and above which it is an error */
    float per_most; /* 1 over the greatest one that may be asked for */

    float dead, lost;    /* the dead time as a share of a period; and for each ampere at 1 V of supply */
    float third_most;    /* the duty above which the third current is seen too late */
    float share_most;    /* the longest vector that the supply allows, over the supply; */
    float bus, per_volt; /* V, 1/V */
    float fits;          /* and in V */
    bool on, tripped;    /* see drive_trip() */
    bool gone;           /* the pack has */
    foc_ab amps;         /* of the period before */
    foc_ab volts[2];     /* that were said last, which count now, and those before them */
    float duty[3];       /* that were said last */
    foc_dq want;         /* A in the frame of the control, for the next period */
    foc_dq got, seen;    /* V and A there */
    foc_angle turning;   /* by which that frame turns in a period */

    foc_ab all;         /* Vs, flux of magnets and current */
    foc_ab gained;      /* Vs, by which that of the magnets has moved */
    foc_angle x, moves; /* where the magnets point to, and by how much they turn in a period */
    float speed;        /* rad/s with which they turn */
    float follow,
        pull;       /* of a reading that is a radian ahead: how far they are moved, and by how much they get faster */
    float induced;  /* what is left for the magnets of the voltage, over what it should be; smoothed */
    uint32_t doubt; /* periods */

    uint32_t at;  /* the frame that is turned by the drive itself */
    float pace;   /* rad/s */
    float swing;  /* V across the current that holds the rotor, smoothed */
    float aim;    /* rad/s of the field, what the speed is led along */
    float charge; /* A, the integral of the speed loop */
    float weak;   /* A against the magnets */
    float taken;  /* A out of the pack, smoothed */
    float supply; /* V, smoothed */
    float extra;  /* As above `supply_long` that are left */
    float warmth; /* A2 s above `amps_long` */
    float empty;  /* s for which the supply was too low, */
    float fast;   /* and the rotor too fast, */
    float back;   /* and current has gone back into the pack, */
    float before; /* which it did when the rotor turned so fast, rad/s */
    float astray; /* A, the sum of the three currents, smoothed: */
    float creeps; /* by this share of what is missing in a period, */
    float due;    /* and by this one at the next look, for all periods since the last */
    foc_ab felt;  /* sums and first looks of the measurements */
    float sum[4];
} drive;

void drive_init(drive *d, const drive_config *c);
/* From main(). What it wants, turns of the shaft per minute; 0 stops it and ends an error. */
void drive_wants(drive *d, float rpm);
/* Nobody wants anything any more: all six are off, and the air stops the fan. An error stays. */
void drive_stop(drive *d);
float drive_rpm(const drive *d);
/* From main(). Turns a minute that it does not exceed until this is called again. */
void drive_no_faster(drive *d, float rpm);

/* Both before drive_step(), from the interrupt. Something that watches the transistors has switched them off: an error.
 */
void drive_trip(drive *d);
/* Somebody has taken the bridge away and may give it back: the rotor coasts. */
void drive_let_go(drive *d);

/* One period, from the interrupt. First what must not wait: false if all six transistors are to be off, otherwise the
 * upper ones conduct for these shares of the next period. */
bool drive_step(drive *d, const drive_sample *now, float duty[3]);
/* Then, as soon as these are said, all the rest: speed, limits, what to do next. False if all are to be off at once. */
bool drive_think(drive *d);

#endif
