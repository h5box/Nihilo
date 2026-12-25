/* gripper.h - what the files of the firmware know of each other.
 *
 * main.c   buttons, supplies, lamps, and who may move when: the only file that switches the servos' supply
 * bus.c    questions and answers on the servos' wire
 * grip.c   what finger and wrist do, step by step
 * teach.c  settings: numbers of the servos, where the fingers are open and closed
 * text.c   commands and answers over USB
 *
 * Angles inside are steps of the servo, 4096 for a turn, as it counts them itself. Times are ms.
 */
#ifndef GRIPPER_H
#define GRIPPER_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

enum { FINGER, WRIST, SERVOS }; /* on the bus they have the numbers 1 and 2 */
#define SERVO_NUMBER(which) ((uint8_t)((which) + 1))

/* ---- bus.c ---- */
typedef struct {
    int32_t position; /* steps */
    int32_t speed;    /* steps/s */
    int32_t effort;   /* what it gives its motor, 0.1 %, without sign */
    int32_t current;  /* 6.5 mA, without sign */
    int32_t celsius;
    uint8_t faults; /* the bits of servo_fault */
} servo_state;

void bus_init(void);
bool bus_ping(uint8_t number);
bool bus_ask(int which, servo_state *to);
bool bus_tell(uint8_t number, uint8_t at, const uint8_t *data, uint8_t n);
/* Goes to `goal` with at most `speed` (steps/s), and with at most `limit` (0.1 %) of what the motor can. */
void bus_move(int which, int32_t goal, int32_t speed, int32_t limit);
bool bus_unheard(int which); /* the servo has not confirmed the last movement it was told */
void bus_repeat(int which);  /* tells it once more */
bool bus_limp(int which);    /* no torque: the shaft can be turned by hand */

/* ---- teach.c ---- */
typedef struct {
    uint32_t magic;
    int16_t open, closed, middle; /* positions of the servos, steps */
    int16_t length_mm;            /* from the axis of the finger to its tip */
    uint8_t taught;               /* bit 0: open, bit 1: closed */
    uint8_t swapped;              /* left is where the angle of the wrist grows */
    uint8_t soft;                 /* force at which the soft grip stops, 0.1 N */
    uint8_t hard;                 /* force of the hard grip, N */
    uint32_t sum;
} settings;
extern settings set;

void settings_load(void);
bool settings_ready(void);
bool settings_save(void);

typedef enum { TEACH_OPEN, TEACH_CLOSED, TEACH_MIDDLE } teach_what;
void teach_begin(void);
void teach_step(void);
void teach_store(teach_what what);
bool teach_can_hold(int32_t position); /* a place where a servo can stand; its zero is none */
void teach_number(uint8_t number);     /* gives it to the only servo that is plugged in */
bool teach_alone(void);                /* only a servo with the number of the finger was found */

/* ---- grip.c ---- */
typedef enum { DO_NOTHING, DO_OPEN, DO_SOFT, DO_HARD, DO_WRIST, DO_LEFT, DO_RIGHT, DO_TEACH } action;

extern servo_state servos[SERVOS];

void grip_forget(void);                  /* no goals: called whenever the servos lose their supply */
bool grip_at_zero(int which, bool held); /* once a round: it cannot be held here. `held`: it was at the last round */
void grip_begin(void);                   /* supply has come: hold what is, where it is */
void grip_do(action what,
             int32_t value); /* DO_WRIST: steps from the middle. DO_LEFT, DO_RIGHT: so far, or 0: to the end */
void grip_stop_wrist(void);
void grip_step(void);      /* after every round of answers */
uint32_t grip_round(void); /* how long until the next round, ms */
float grip_newton(void);
const char *grip_word(void);
float finger_degrees(void);
float wrist_degrees(void);

/* ---- main.c ---- */
typedef enum { SUPPLY_OFF, SUPPLY_STARTING, SUPPLY_ON, SUPPLY_TEACHING } supply_state;
extern supply_state supply;
extern int32_t input_mv, stop_mv, servo_mv;

/* Somebody wants something. False, with the reason on USB, if it may not be. */
bool ask_for(action what, int32_t value, bool from_button);
void all_off(void);
bool stop_is_down(void);
bool input_is_good(void);
bool wants_button(void);
bool is_lost(int which);
void watchdog_kick(void);

/* ---- text.c ---- */
void text_init(void);
void text_step(void);
bool text_connected(void);
void say(const char *text);
void say_number(int32_t value);
void say_tenths(float value);
void say_status(void);

#endif
