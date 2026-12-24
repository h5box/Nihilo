/* guard.h - stands between a computer and the servos of an arm.
 *
 * Every packet of the computer goes to the bus as it came and every answer goes back, so a program
 * that was written for a plain adapter notices nothing. In the gaps the guard reads what the
 * servos say about themselves and watches the supply. When something is wrong it stops the arm in the
 * mildest way that helps:
 *
 *     run      the computer leads
 *     hold     every servo that has its torque on holds where it is; the computer may read, but what
 *              it writes no longer reaches the servos
 *     sink     the torque goes down within SINK_MS, so that the arm sinks instead of falling
 *     off      the servos have no supply
 *
 * and stays there until somebody presses the button or a program writes COMMAND_CLEAR.
 *
 * The board itself is on the bus as number GUARD_ID: with the same READ and WRITE a program learns
 * why the arm stopped. A ping to all does not reach it, so nobody takes it for a servo.
 *
 * Plain C without a chip: guard.c calls the functions board_.. below, everything else is called
 * from the main loop. Times are in microseconds and wrap around.
 */
#ifndef GUARD_H
#define GUARD_H

#include "sts_servo.h"

#define GUARD_ID 200
#define GUARD_MODEL 0x4e48 /* where a servo has its model number */

typedef enum { GUARD_OFF, GUARD_RUN, GUARD_HOLD, GUARD_SINK } guard_state;

/* Why it does not run. The numbers are what a program reads: never give one a new meaning. */
typedef enum {
    WHY_NOTHING = 0,
    WHY_STOP = 1,      /* the emergency stop is pressed or its cable is off */
    WHY_LOW = 2,       /* supply too low */
    WHY_HIGH = 3,      /* supply too high */
    WHY_CURRENT = 4,   /* all servos together take too much */
    WHY_SHORT = 5,     /* far too much: the supply goes at once */
    WHY_BLOCKED = 6,   /* one servo pushes against something */
    WHY_HOT = 7,       /* one servo is too warm */
    WHY_LOST = 8,      /* one servo answers no more */
    WHY_GARBLED = 9,   /* answers arrive damaged: two servos with one number, or a bad cable */
    WHY_FAULT = 10,    /* one servo reports a fault of its own */
    WHY_COMPUTER = 11, /* USB was pulled while the arm moved; ends when it is back */
    WHY_ASKED = 12,    /* the button, or a program */
    WHY_BUS = 13,      /* the monitor of the supply does not answer */
} guard_why;

/* Registers of the board; words with the low byte first. Only GUARD_REG_COMMAND can be written. */
enum {
    GUARD_REG_MODEL = 3,     /* 2 */
    GUARD_REG_NUMBER = 5,    /* GUARD_ID */
    GUARD_REG_STATE = 16,    /* guard_state */
    GUARD_REG_WHY = 17,      /* guard_why: now */
    GUARD_REG_SERVO = 18,    /* the servo meant, or 0 */
    GUARD_REG_LAST_WHY = 19, /* of the last stop, also after a loss of supply */
    GUARD_REG_LAST_SERVO = 20,
    GUARD_REG_SERVOS = 21,     /* how many it knows */
    GUARD_REG_MILLIVOLTS = 22, /* 2 */
    GUARD_REG_CURRENT = 24,    /* 2; 10 mA */
    GUARD_REG_COMMAND = 32,
    GUARD_REGISTERS = 33,
};
enum { COMMAND_NOTHING = 0, COMMAND_CLEAR = 1, COMMAND_STOP = 2, COMMAND_SINK = 3 };

/* Limits of the board and of an arm of STS3215 at 12 V. */
enum {
    SUPPLY_LOW_MV = 8500,   /* 9 V may sag a little on the way */
    SUPPLY_GONE_MV = 5000,  /* nobody has a supply like that: the plug is out */
    SUPPLY_BACK_MV = 8800,  /* and has to be above this to start */
    SUPPLY_HIGH_MV = 14000, /* the servos bear no more */
    RAIL_MA = 13000,        /* the connector bears 15 A for good */
    RAIL_SHORT_MA = 20000,  /* six blocked servos take 17 A */
    SERVO_MA = 2000,        /* a blocked one takes 2.7 A */
    SERVO_HOT = 65,         /* degrees C; at 70 the servo lets go by itself, and the arm falls */
    SUPPLY_LOW_MS = 100,
    SUPPLY_HIGH_MS = 5,
    RAIL_MS = 500,
    RAIL_SHORT_MS = 3,
    SERVO_MS = 1000,
    SETTLE_MS = 200, /* the supply has to be good for so long before the servos get it */
    HOLD_MS = 3000,  /* a servo that is too hot or takes too much may cool down in rest for so long */
    SINK_MS = 3000,
    POLL_MS = 15,     /* from one question of the guard to the next */
    ANSWER_US = 3000, /* the slowest servo begins after 510 us, a computer's program waits longer */
    BROKEN = 5,       /* so many questions in a row without a good answer */
    GUARD_SERVOS = 32,
};

typedef struct {
    uint8_t id;
    uint8_t missed, damaged;
    bool torque, moving;
    bool to_hold;      /* has not been told yet to stay where it is */
    uint16_t position; /* as in the register */
    uint16_t ma;
    uint8_t temperature, faults;
    uint32_t strong_since; /* when the current rose above SERVO_MA; 0: it did not */
} guard_servo;

/* What comes from the computer until it goes out, as much as fits in 6 ms of the bus. */
#define GUARD_QUEUE 600

typedef struct {
    guard_state state;
    guard_why why;
    uint8_t who; /* number of the servo that `why` is about */
    guard_why last_why;
    uint8_t last_who;
    bool to_remember;

    guard_servo servos[GUARD_SERVOS];
    uint8_t known, next;

    uint16_t mv;
    int32_t ma; /* negative: braking servos feed the supply */
    bool measured, stop_ok, computer;
    uint32_t low_since, high_since, strong_since, short_since, good_since, gone_since; /* 0: not so now */
    uint32_t entered;                                                                  /* the state */
    uint32_t stepped;                                                                  /* the last step while sinking */
    uint32_t polled;

    uint8_t queue[GUARD_QUEUE];
    uint16_t queued;
    uint32_t queued_at;

    /* The question on the bus. */
    enum { NOBODY, COMPUTER, OURSELVES } asked;
    uint8_t asked_id, answers; /* still to come */
    uint32_t asked_at;         /* or when the last byte came */
    uint32_t patience;         /* for so long nothing may come */
    bool heard;                /* any byte at all */
    bool renames;              /* it gives a servo another number */
    servo_reader reader;
} guard;

/* What it says to the board. */
void board_to_bus(const uint8_t *bytes, size_t n); /* returns when the wire is free again */
void board_to_computer(const uint8_t *bytes, size_t n);
void board_servo_supply(bool on);
/* Called while the arm rests; may take long. */
void board_remember(guard_why why, uint8_t servo);

/* `last_*` are what board_remember() was told before the last start. */
void guard_start(guard *g, guard_why last_why, uint8_t last_who, uint32_t now);
/* Before every byte: is there room for it? */
bool guard_has_room(const guard *g);
void guard_from_computer(guard *g, uint8_t byte, uint32_t now);
void guard_from_bus(guard *g, uint8_t byte, uint32_t now);
/* Supply before the switch and what goes through it. */
void guard_supply(guard *g, uint32_t mv, int32_t ma, uint32_t now);
void guard_supply_unknown(guard *g, uint32_t now); /* the monitor does not answer */
void guard_button(guard *g, uint32_t now);
/* As often as possible. `stop_ok`: the chain of the emergency stop is closed. `computer`: USB is
 * alive. */
void guard_step(guard *g, bool stop_ok, bool computer, uint32_t now);

#endif
