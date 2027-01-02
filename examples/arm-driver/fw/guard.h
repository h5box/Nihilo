/* guard.h - stands between a computer and the servos of an arm.
 *
 * Every packet of the computer goes to the bus as it came and every answer goes back, so a program
 * that was written for a plain adapter notices nothing. In the gaps the guard reads what the
 * servos say about themselves and watches the supply. When something is wrong it stops the arm in the
 * mildest way that helps:
 *
 *     run      the computer leads
 *     hold     every servo that has its torque on holds where it is; the computer may read, but what
 *              it writes no longer reaches the servos. Has it told each of them to let go, the arm sinks
 *     sink     the torque goes down within SINK_MS, so that the arm sinks instead of falling
 *     off      the servos have no supply
 *
 * and stays there until somebody presses the button or a program writes COMMAND_CLEAR. The program may
 * be far ahead by then: the arm follows its goals at WALK_STEPS until it has caught up. A supply that
 * was gone is no exception: when it is back, the servos that had their torque on hold where they are.
 *
 * A gripper that presses on something does its work and is not blocked. Its torque goes down after
 * GRIP_MS, and further when it gets warm, until it has reached its goal; the arm goes on.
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
    WHY_LOW = 2,       /* supply too low, or it was gone */
    WHY_HIGH = 3,      /* supply too high */
    WHY_CURRENT = 4,   /* all servos together take too much */
    WHY_SHORT = 5,     /* far too much: the supply goes at once */
    WHY_BLOCKED = 6,   /* one servo pushes against something */
    WHY_HOT = 7,       /* one servo is too warm */
    WHY_LOST = 8,      /* one servo answers no more */
    WHY_GARBLED = 9,   /* answers arrive damaged: two servos with one number, or a bad cable */
    WHY_FAULT = 10,    /* one servo reports a fault of its own */
    WHY_COMPUTER = 11, /* USB was pulled while the arm moved */
    WHY_ASKED = 12,    /* the button, or a program */
    WHY_BUS = 13,      /* the monitor of the supply does not answer */
    WHY_RESTART = 14,  /* the board has started anew without losing its supply */
    WHY_GAVE_UP = 15,  /* the supply broke down under what the servos took */
    WHY_STUCK = 16,    /* the servos have a supply although the switch is open: nothing here can stop the arm.
                          Ends only with the supply of the board */
    WHY_RATING = 17,   /* one servo is made for less than this supply */
    WHY_WEAK = 18,     /* the supply is none of 9 V to 12.6 V; ends when it is */
    WHY_CONTACT = 19,  /* for too long more than the contacts of a socket bear */
    WHY_SECOND = 20,   /* only one of the two ways to stop did what the button said. Ends when it is pressed and
                          both open, or with the supply of the board */
} guard_why;

/* Registers of the board; words with the low byte first. Only the last three can be written. */
enum {
    GUARD_REG_MODEL = 3,     /* 2 */
    GUARD_REG_NUMBER = 5,    /* GUARD_ID */
    GUARD_REG_STATE = 16,    /* guard_state */
    GUARD_REG_WHY = 17,      /* guard_why: now */
    GUARD_REG_SERVO = 18,    /* the servo meant, or 0 */
    GUARD_REG_LAST_WHY = 19, /* of the last stop, 0 if there was none since the board has a supply */
    GUARD_REG_LAST_SERVO = 20,
    GUARD_REG_SERVOS = 21,     /* how many it knows */
    GUARD_REG_MILLIVOLTS = 22, /* 2 */
    GUARD_REG_CURRENT = 24,    /* 2; 10 mA */
    GUARD_REG_BEHIND = 26,     /* how many servos are still on their way to where the program is */
    GUARD_REG_COMMAND = 32,
    GUARD_REG_SOCKETS = 33, /* over so many sockets the servos are spread; 1 when the board starts */
    GUARD_REG_GRIPPER = 34, /* the servo that may press on something, 0: none; 6 when the board starts */
    GUARD_REGISTERS = 35,
};
enum { COMMAND_NOTHING = 0, COMMAND_CLEAR = 1, COMMAND_STOP = 2, COMMAND_SINK = 3 };

/* Limits of the board and of an arm of STS3215 at 12 V. */
enum {
    SUPPLY_LOW_MV = 8500,   /* 9 V may sag a little on the way */
    SUPPLY_GONE_MV = 4000,  /* the plug is out */
    SUPPLY_BACK_MV = 8800,  /* and has to be above this to start */
    SUPPLY_HIGH_MV = 14000, /* the servos bear no more */
    RAIL_MA = 8000,         /* an arm that moves takes 3 A */
    CONTACT_MA = 3000,      /* one contact of a socket, and of each servo in a chain */
    BREAKS_DOWN_MA = 4000,  /* from here on a small supply may */
    LEAK_MA = 50,           /* two servos at rest take 60 mA; what the monitor is off by is 5 mA */
    RAIL_SHORT_MA = 20000,  /* six blocked servos take 16 A; the monitor opens the switch by itself */
    SERVO_MA = 2000,        /* a blocked one takes 2.7 A */
    SERVO_HOT = 65,         /* degrees C; at 70 the servo lets go by itself, and the arm falls */
    GRIPPER = 6,            /* of the SO-101 */
    GRIP_WARM = 55,         /* degrees C: from here on it presses with */
    GRIP_WARM_LIMIT = 200,  /* 0.1 % of its torque, 0.5 A */
    GRIP_MA = 1500,         /* less than the 1.6 A at which LeRobot lets the servo of a gripper give up after 2 s */
    GRIP_LIMIT = 400,       /* and with this after GRIP_MS above GRIP_MA: 1.1 A */
    GRIP_NEAR = 57,         /* steps, 5 degrees: it has got where it should */
    SUPPLY_LOW_MS = 100,
    SUPPLY_HIGH_MS = 5,
    RAIL_MS = 500,
    CONTACT_MS = 10000, /* time constant of the mean square */
    LEAK_MS = 100,
    BREAKS_DOWN_MS = 5,
    CLOSED_MS = 500, /* a supply that breaks down so soon after the switch has closed did so because of that */
    /* A goal that swings to and fro within 2 s asks a blocked servo for all its torque for 1.1 s: seen in time only
     * with room for the 0.2 s between two questions. */
    SERVO_MS = 700,
    GRIP_MS = 1000,
    SECOND_MS = 500,       /* the contacts of a button that is pressed slowly open one after the other */
    PARTED_MS = 20,        /* no spark */
    SETTLE_MS = 200,       /* the supply has to be good for so long before the servos get it */
    HOLD_MS = 3000,        /* a servo that is too hot or takes too much may cool down in rest for so long */
    HOLD_MOST_MS = 600000, /* nobody comes */
    SINK_MS = 3000,
    SETTLED = 100,       /* steps/s, 9 degrees/s */
    RUNS_LEAST_MS = 200, /* the ramp of a servo may be ahead of a joint that stands */
    RUNS_MOST_MS = 1000, /* an arm that falls does not end it */
    WALK_MS = 20,
    WALK_STEPS = 7,   /* each time: 31 degrees/s, 0.2 m/s at the end of an arm of 0.4 m */
    WALK_NEAR = 28,   /* so close it has caught up */
    POLL_MS = 15,     /* from one question of the guard to the next */
    ANSWER_US = 3000, /* the slowest servo begins after 510 us, a computer's program waits longer */
    FIND_MS = 300,    /* after the servos got their supply it looks for the numbers up to FIND_LAST */
    FIND_LAST = 9,
    BROKEN = 5,        /* so many questions in a row without a good answer, or answers that nobody asked for */
    UNASKED_MS = 1000, /* of which one after so long has nothing to do with the next */
    GUARD_SERVOS = 32,
};

typedef struct {
    uint8_t id;
    uint8_t missed, damaged;
    uint8_t unasked; /* whole answers beside the one to a question: there are two with this number */
    uint32_t unasked_at;
    bool seen;   /* has answered; before that nobody misses it */
    bool polled; /* what follows is known */
    bool rated;  /* it was asked what supply it bears */
    uint8_t mode;
    bool torque, moving;
    bool to_hold;      /* has not been told yet to stay where it is */
    bool let_go;       /* a program wanted to switch its torque off since it holds */
    uint16_t position; /* as in the register */
    uint16_t ma;
    uint8_t temperature, faults;
    int8_t runs;           /* +1, -1: it still does in GUARD_HOLD, and that way */
    int32_t place;         /* where it is to come to rest, steps */
    bool grips;            /* held before the supply was gone */
    uint16_t goal;         /* as in the register */
    uint16_t limit;        /* of its torque, 0.1 % */
    uint16_t strength;     /* that, when the arm began to sink */
    uint16_t before;       /* that, before the gripper was made to press less; 0: it was not */
    bool behind;           /* goes slowly to where the program is */
    bool wanted;           /* which is known: */
    int32_t target, sent;  /* steps */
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

    guard_servo servos[GUARD_SERVOS];
    uint8_t known, next;

    uint16_t mv;
    int32_t ma; /* negative: braking servos feed the supply */
    bool measured, stop_ok, computer;
    bool stopped; /* once: whoever is met has to catch up with the program */
    uint8_t sockets, gripper;
    bool two;     /* there is a second switch, and somebody looks whether it is open */
    bool trusted; /* it has been seen open, and may be closed */
    uint32_t through_since, parted_since, chain_since;
    bool lost;             /* off only because the supply was gone */
    bool regrips;          /* it is back, and these are to hold again: */
    uint8_t held[256 / 8]; /* a bit for each number */
    uint32_t measured_at;
    int64_t square; /* mean of the current's square, mA2 */
    uint32_t supplied_at, drew_at, leaks_since, weak_since;
    uint8_t find; /* the next number to look for, 0: none */
    uint32_t walked;
    uint32_t low_since, high_since, strong_since, good_since, gone_since; /* 0: not so now */
    uint32_t entered;                                                     /* the state */
    uint32_t stepped;                                                     /* the last step while sinking */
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
/* The second switch in front of it: false opens it, true leaves it to its contact in the button. */
void board_second_switch(bool may_close);

/* `again`: a start that was no first one. Nobody knows what the arm was doing. */
void guard_start(guard *g, bool again, uint32_t now);
/* Before every byte: is there room for it? */
bool guard_has_room(const guard *g);
void guard_from_computer(guard *g, uint8_t byte, uint32_t now);
void guard_from_bus(guard *g, uint8_t byte, uint32_t now);
/* Supply before the switch and what goes through it. */
void guard_supply(guard *g, uint32_t mv, int32_t ma, uint32_t now);
void guard_supply_unknown(guard *g, uint32_t now); /* the monitor does not answer */
void guard_short(guard *g, uint32_t now);          /* it has taken the supply away by itself */
void guard_button(guard *g, uint32_t now);
/* For a board with a second switch, before each step: does it let the supply through? */
void guard_second(guard *g, bool through, uint32_t now);
/* As often as possible. `stop_ok`: the chain of the emergency stop is closed. `computer`: USB is
 * alive. */
void guard_step(guard *g, bool stop_ok, bool computer, uint32_t now);

#endif
