/* joint.h - a brushless joint: from three currents and an angle to three duties, once per
 * PWM period, with everything that keeps motor, board and supply alive. Portable C; what
 * touches the chip stands in the firmware that calls it:
 *
 *     period():  read the shunts and the encoder, joint_step(), write duties and enable, joint_rest()
 *     main():    voltages, temperatures and commands from the bus into joint_*()
 *
 * joint_step() belongs into the interrupt of the converter. Everything else writes state that
 * joint_step() reads: call it with that interrupt held off.
 *
 * Positions, speeds and torques are those of the joint, behind the gear; positive currents
 * turn the joint in its positive direction unless `reversed` says otherwise. Torques are
 * those of the magnets times the ratio: what the gear loses is not taken into account. */
#ifndef JOINT_H
#define JOINT_H

#include "foc.h"

#define JOINT_BINS 64

/* What happens when no more commands come, and after a fault that leaves the encoder and the
 * bridge in working order. The names are those of the machine: docs/LANGUAGE.md. */
typedef enum {
    JOINT_COAST, /* all transistors off */
    JOINT_DAMP,  /* a torque against the speed */
    JOINT_HOLD,  /* stay where it is */
    JOINT_BRAKE, /* the low sides short the motor; needs neither encoder nor supply */
} joint_reaction;

/* The order is the order of importance: the first one that comes is kept. */
typedef enum {
    JOINT_FINE,
    JOINT_OVERCURRENT,    /* one sample above `amps_trip`, or the gate driver reports it */
    JOINT_SHUNTS,         /* the phase currents do not add up to nothing: a shunt or an amplifier is broken.
                           * A phase that touches ground is not seen here, for its current passes the
                           * high side only: the gate driver has to watch that */
    JOINT_OVERVOLTAGE,    /* supply above `volts_max` */
    JOINT_UNDERVOLTAGE,   /* supply below `volts_min` while in use */
    JOINT_ENCODER,        /* no valid angle, or one that jumps */
    JOINT_ANGLE,          /* the voltage that the rotor induces is not where the encoder says */
    JOINT_TOO_HOT,        /* a sensor or the calculated winding is above its limit */
    JOINT_NO_THERMOMETER, /* a sensor says what cannot be */
    JOINT_SILENCE,        /* no command for `patience_s` */
    JOINT_STOPPED,        /* joint_stop(), or `asleep` while in use */
    JOINT_OFFSETS,        /* calibration: current without voltage */
    JOINT_NO_MOTOR,       /* calibration: a phase is open, or the resistance cannot be */
    JOINT_NO_TURN,        /* calibration: the rotor did not follow the field */
    JOINT_WRONG_MOTOR,    /* calibration: other pole pairs than `poles` */
    JOINT_UNGUARDED,      /* one of two ways to stop does not work: see `unguarded` */
    JOINT_OUTPUT,         /* an encoder behind the gear says nothing, or another place: joint_doubt() */
} joint_fault;

typedef enum {
    JOINT_OFF,         /* coasting, nothing wrong */
    JOINT_RUNNING,     /* follows commands */
    JOINT_CALIBRATING, /* measures the motor; it has to turn freely by one turn of the rotor */
    JOINT_FAULT,       /* reacts, until joint_clear() */
} joint_state;

/* What a calibration finds. Store it; without it a joint does not run. */
typedef struct {
    float ohms, henries; /* of one phase, with transistor and shunt */
    float dead_s;        /* what a leg loses of each pulse: the dead time, and what its transistors take to
                          * switch, which is often more */
    uint32_t offset;     /* electrical angle when the encoder says 0 */
    uint16_t poles;      /* pairs */
    int8_t direction;    /* -1: the encoder counts down when the field turns forward */
    bool valid;
    int16_t bent[JOINT_BINS]; /* error of the encoder over one turn, in 1/65536 turn */
} joint_calibration;

typedef struct {
    /* Board */
    float hertz;     /* PWM; one joint_step() per period */
    float delay;     /* periods from the sample until the duties take effect, up to 1 */
    float duty_max;  /* so that the low sides are on long enough to measure */
    float amps_max;  /* limit of the current, amplitude */
    float amps_trip; /* fault */
    float volts_min, volts_max;
    float volts_soft;            /* above it, braking gives less and less back; nothing at volts_max - 1 V */
    float board_warm, board_hot; /* C; between them the current is taken back */
    /* Motor */
    uint16_t poles;               /* pairs; 0: whatever the calibration finds */
    float kt;                     /* Nm per ampere of amplitude, motor side */
    float motor_warm, motor_hot;  /* C, of winding and sensor */
    float winding_k_w, winding_s; /* winding against housing: K/W for all three together, time constant */
    float housing_k_w, housing_s; /* housing against air */
    float copper_ohms;            /* of one phase at 25 C, without the board */
    /* Encoder */
    float encoder_age_s; /* how old an angle is at the moment when the currents are sampled */
    float encoder_hertz; /* of the filter that follows it */
    /* Joint */
    float ratio; /* turns of the motor per turn of the joint */
    bool reversed;
    uint32_t output;  /* an encoder behind the gear, for joint-can: 0 none, 1 it counts up with the joint, 2 down */
    float torque_max; /* Nm */
    float speed_max;  /* rad/s; above it no torque in the direction of the motion */
    float low, high;  /* range of position, rad */
    float patience_s; /* without a command */
    joint_reaction silent;  /* then */
    joint_reaction failed;  /* after a fault */
    float damping;          /* Nm s/rad, of JOINT_DAMP */
    float hold_kp, hold_kd; /* of JOINT_HOLD */
    float calibration_amps;
} joint_config;

typedef enum {
    JOINT_COMMAND_OFF,
    JOINT_COMMAND_TORQUE, /* torque = kp (position - p) + kd (speed - v) + torque, within +-limit */
    JOINT_COMMAND_AMPS,   /* `amps`, for tests on the bench */
} joint_kind;

typedef struct {
    joint_kind kind;
    float position, speed, kp, kd, torque, limit;
    foc_dq amps;
} joint_command;

/* Once per period. */
typedef struct {
    float amps[3];    /* out of the bridge into the motor */
    float bus;        /* V */
    uint32_t encoder; /* fraction of a turn */
    bool encoder_ok;
    bool tripped;   /* the gate driver has switched off by itself */
    bool asleep;    /* something else, such as an emergency stop, has taken the gate driver's enable
                     * or its supply away, or it is waking up: `amps` say nothing */
    bool unguarded; /* an emergency stop has not come through on every way that it has. The joint stays
                     * off for as long as this is so */
} joint_sense;

typedef struct {
    bool on;       /* false: all six gates low */
    float duty[3]; /* of the high sides */
} joint_drive;

typedef struct {
    joint_config config;
    joint_calibration motor;
    joint_state state;
    joint_fault fault;
    joint_command command;

    /* What a status message tells. */
    float position, speed, torque; /* joint side */
    foc_dq amps;                   /* measured */
    float bus;                     /* smoothed */
    float board_c, motor_c;        /* sensors */
    float winding_c;               /* calculated, of the hottest phase */
    float amps_allowed;            /* at the moment */
    bool referenced;               /* position 0 has been told: joint_reference() */

    /* Inside. */
    float period;
    float joint_per_motor; /* with the sign of `reversed` */
    float flux;            /* of the magnets through one phase, Vs */
    foc_tuning tuning;
    foc_loop loop;
    foc_dq volts, stood; /* since the last joint_step(), and before it */
    float phases[3];     /* A, of this period */
    bool owes;           /* joint_rest() */
    bool cut;            /* nothing may switch any more */
    bool pumps;          /* the short of the motor has been too much once */
    float zero[3];
    float warm[3]; /* phases above the housing, K */
    float housing; /* above the air, K */
    float squares[3];
    uint32_t squared;
    float hold_at;
    uint32_t silence, settled; /* periods */
    uint16_t leaking, astray;
    foc_dq stray; /* induced voltage that the encoder does not explain */

    foc_tracker rotor;
    uint32_t reading; /* the last one that was in order, as it came */
    bool seen;        /* the encoder has said something */
    bool fresh;       /* but only once, so nobody knows the speed */
    uint16_t blind;
    int64_t home; /* rotor where the joint is at 0 */

    /* Calibration. */
    uint8_t stage;
    uint32_t count;
    float push, sum[4], first_volts, first_amps;
    float turning;  /* rate of the field, turns per period */
    int64_t field;  /* turns, 32 bits behind the point */
    int64_t travel; /* of the encoder, likewise */
    int64_t field_end;
    uint32_t before, reference;
    int64_t bends[JOINT_BINS];
    uint32_t bent_by[JOINT_BINS];
} joint;

/* Whether the numbers can be meant: ranges the right way round, nothing divided by 0. */
bool joint_sane(const joint_config *c);
/* `motor` from an earlier calibration, or 0. The configuration has to be sane. */
void joint_init(joint *j, const joint_config *config, const joint_calibration *motor);
void joint_step(joint *j, const joint_sense *in, joint_drive *out);
/* What can wait until the duties are written: heat, whether the angle fits, how long nobody has spoken. Call it
 * after them; otherwise the next joint_step() does it first, and its duties come later. */
void joint_rest(joint *j);
/* Refused in a fault, during calibration, without calibration, and with a position (kp above
 * 0) before joint_reference(). JOINT_COMMAND_OFF is always taken and ends a calibration. */
bool joint_order(joint *j, const joint_command *c);
/* In degrees, a few times a second. */
void joint_temperatures(joint *j, float board, float motor);
/* The joint is at about `position`: right within half a turn of the rotor, for the encoder
 * on the rotor knows the rest. `zero_turn` is its reading where the joint is at 0. Only
 * while off. */
bool joint_reference(joint *j, float position, uint32_t zero_turn);
/* Somebody who knows better has found that the position is wrong, or that nobody can tell any more: a fault, and the
 * reference is lost. */
void joint_doubt(joint *j);
/* Only while off. */
bool joint_calibrate(joint *j);
/* What a calibration found on this motor before. Only while off, and only if it makes sense with the
 * configuration; `valid` does not matter. The reference is lost. */
bool joint_restore(joint *j, const joint_calibration *found);
/* Other numbers. Only while off, and only sane ones. The reference is lost where the gear, the
 * motor or the filter of the encoder has become another. */
bool joint_configure(joint *j, const joint_config *config);
/* At once, whatever it does: the reaction to silence. */
void joint_stop(joint *j);
/* The way back to JOINT_OFF once the cause is gone. */
void joint_clear(joint *j);

#endif
