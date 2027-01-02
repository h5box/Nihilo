/* core.h - what the files of the runtime share.
 *
 *   core.c   devices, the order of events, models and their services
 *   cpu.c    the processor core
 *   bus.c    I2C targets, bit by bit
 *   talk.c   transfers as one event, pulse trains
 *   shaft.c  things that turn
 *   body.c   the bodies that motors move, in machines only
 *   story.c  stimuli, steps of a scenario, expectations
 *   tape.c   what grows: consoles, log, pictures, curves
 *   serve.c  requests of src/session.rs, reports, snapshots
 *
 * Everything that changes during a run belongs to a device: one block of bytes
 * without pointers, laid out in the same way in every process of an image, and
 * the tapes beside it. Copies of both are a snapshot. Bytes in them depend on
 * what happened and when, never on how the run was cut into pieces. */
#ifndef NH_CORE_H
#define NH_CORE_H

#include <signal.h>

#include "board.h"
#include "eye.h"
#include "nh_acts.h"
#include "nh_circuit.h"
#include "nh_flash.h"

/* What can be due. Of things due at the same time the first in this list comes
 * first. */
typedef enum { NH_CLOSE, NH_STORY, NH_CIRCUIT, NH_SPIN, NH_TALK, NH_WAKE, NH_BODIES, NH_OPEN, NH_DUES } nh_due;

enum { NH_BITES_TOLD = 4 };

/* How long a core has gone without a rest, by classes of which each reaches to twice the length of the one before:
 * up to 2 us, .. up to 17 s, and longer. */
enum { NH_STRETCHES = 25, NH_STRETCH_BITS = 20 };
typedef struct nh_restless {
    nh_time from; /* when the longest of all began, which `most` of its class tells */
    struct {
        nh_time most;
        uint64_t count;
    } of[NH_STRETCHES];
} nh_restless;

/* A processor core. `awake`: it has something to execute and executes it. */
typedef struct nh_core {
    bool awake, held, stack_told;
    bool hung;  /* see nh_break() */
    bool wrote; /* its flash differs from the image */
    uint32_t sp_min;
    bool watched;                  /* a watchdog of the chip has run */
    uint32_t bites;                /* how often one has reset the chip in this scenario */
    nh_time bitten[NH_BITES_TOLD]; /* when, the first ones and the last */
    nh_time reach;                 /* it has come so far */
    nh_time awake_since, awake_for;
    bool rested;          /* it has slept since its start: what comes before that is the start-up */
    nh_time since_rest;   /* awake from then on, or asked for a rest then */
    nh_restless restless; /* in this scenario */
    uint64_t instructions;
} nh_core;

/* From one value to another in a straight line. */
typedef struct nh_ramp {
    double from, to;
    nh_time start, end;
} nh_ramp;

/* Of the pins that lead to the gates of bridges: a row of edges between which no GATES_REST has passed. */
typedef struct nh_gates {
    uint64_t high, risen;
    nh_time first, last;
    bool busy;   /* there is such a row */
    bool pulses; /* and a pin has risen in it more than once */
} nh_gates;

typedef struct nh_device {
    int32_t node;
    bool stale;    /* due[NH_CIRCUIT] has to be asked for again */
    bool exact;    /* the fidelity: messages are made of edges too */
    bool pulses;   /* so are trains of pulses */
    bool running;  /* inside translated code, whose clock counts then: */
    int32_t core;  /* that of this core */
    nh_time stop;  /* and it runs until then */
    nh_time now;   /* of the event being handled, else the end of the last run */
    nh_time acted; /* when something last happened */
    nh_time due[NH_DUES];
    nh_time others;   /* the first of them that is no event of the circuit */
    nh_time counting; /* events of circuit and models, since then */
    uint64_t events;

    /* Scenario. */
    nh_time origin, end;
    nh_time look_every, next_look; /* at displays, for the report */
    uint64_t points;               /* of all curves */
    nh_time curve_step;            /* that a pulse stands for where a curve was thinned out */
    uint64_t steps_done;
    nh_ramp ambient;

    nh_time counted_from; /* statistics */
    nh_time last_line;    /* of the log */
    uint64_t unread;      /* readings of converters beyond those that are kept */
    bool reads;           /* they are kept at all */
    int8_t beside;        /* 1 or -1: each of them is told a step higher or lower */
    nh_gates gates;
    uint64_t lines, lines_lost;

    uint64_t wiring; /* goes up when something changes that a message may meet on its way */
    int32_t trains;  /* pins with a pulse train */
} nh_device;

/* What is wrong with a part, see nh_break(). */
typedef enum { NH_SOUND, NH_IS_OFF, NH_HANGS, NH_STANDS_STILL } nh_ailment;

struct nh_part {
    int32_t index;
    bool on;                /* for its model */
    bool fed;               /* for the circuit; the same as long as the part is sound */
    uint8_t ails;           /* NH_IS_OFF or NH_STANDS_STILL; a core that hangs says so itself */
    bool missed;            /* it is off, and something was typed */
    bool rgb;               /* the display, once it was on */
    uint16_t width, height; /* 0: nothing is known about a picture */
    uint64_t picture;       /* place of the last one on its tape, counted from 1 */
    nh_time heard;          /* last byte of its console */
    uint64_t hushed;        /* faults that differ from those in the log only in what fills their text */
    uint64_t read;          /* which text of a display went to its console last; 0: none */
};

/* A stimulus: a base and at most one pulse on top. */
typedef struct nh_knob {
    nh_ramp base; /* unless it follows the ambient */
    double pulse;
    nh_time pulse_end; /* NH_NEVER: no pulse */
    nh_time tick;      /* when the model hears about a moving value again */
    bool follows;
    bool unheard; /* turned before its part was on, which hears of it then */
} nh_knob;

typedef enum { NH_BUS_IDLE, NH_BUS_ADDRESS, NH_BUS_WRITE, NH_BUS_READ } nh_bus_phase;

/* An I2C target. */
typedef struct nh_bus {
    nh_time rise;     /* last rising edge of SCL since START; 0: none */
    nh_time period;   /* that ended there; NH_NEVER: none */
    nh_time shortest; /* that two periods running did not exceed */
    uint8_t phase, bits, byte;
    bool scl, sda;
    bool addressed, agreed;
    bool general;       /* a call to all is under way, and it listens */
    bool low, next_low; /* it pulls SDA, and will after the hold time */
} nh_bus;

/* How a message comes from one port to another, see talk.c; how much later the edges to a mark
 * and to a space arrive there, ps. */
typedef struct nh_way {
    uint32_t how, mark, space;
    /* The second port has to say it with edges, see "edges" in talk.c: as CLEAN, FLIPPED or FOUGHT. */
    uint32_t aloud;
    bool through; /* what the second port hears goes on from there, see nh_pass() */
    bool alone;   /* no other port says anything on the wires on which it does */
} nh_way;

/* A port that carries messages. */
typedef struct nh_talker {
    uint8_t kind, queued;
    bool deaf, set; /* nh_listen() has switched it off, has said `as` */
    nh_time hears;  /* since then; what the line did before is not known to it */
    bool sending, damaged;
    bool meets, yields; /* another one talks on the same pair, and what is heard of both comes at its end */
    bool relays;        /* nh_pass() has been told of it, even if it is off now */
    bool cut;           /* its supply has gone on the way */
    bool selected;      /* target of SPI */
    int32_t edges;      /* 1 + a port that this one reaches and whose model reads edges only, or 0 */
    int32_t pins[4];
    nh_msg as;
    nh_msg queue[NH_QUEUE];   /* the first is on the wire if it is sending */
    nh_time begins;           /* the first of the queue, or tries to */
    nh_time begun, ends;      /* the one on the wire */
    nh_time free;             /* no other before that */
    int32_t to[2];            /* ports to which it passes on, or -1 */
    nh_time later[2];         /* by so much */
    uint64_t wiring;          /* the ways from here are those of this moment, */
    nh_time known;            /* and hold until then */
    int32_t fed, got;         /* target: bits of the word under way, bits of its own word */
    uint32_t in, out, answer; /* `answer` is that of the targets to a controller */
    nh_when word;             /* target: the last of its words */
    nh_time settles;          /* bits that begin before then read `before` instead of `out`, see nh_answer_from() */
    uint32_t before;
    /* Serial. A character that this port makes as edges: its bits from the start on, and what the
     * pin did before. */
    bool aloud;
    bool fought;        /* what is left of several that talk on one pair, see say_fought() */
    uint8_t said, says; /* bits so far, of so many */
    uint8_t rests;
    uint32_t levels, says_ps;
    nh_time says_from, says_next;
    int32_t speaker; /* the port whose character it is */
    /* SPI. The same for a word: `said` and `says` count edges of the clock, `samples` has the bits that MISO
     * had. `wire`: they are the answer, because no part gives one as a message. `clocked`: this controller
     * has made edges since it was attached. */
    bool wire, clocked;
    /* A character that comes as edges from somebody who does not send messages. */
    bool taking;
    uint8_t taken; /* samples */
    uint32_t samples;
    nh_time takes_from, takes_until;
} nh_talker;

/* What a model tells of itself, see nh_tell(). `told` is false until then. */
typedef struct nh_telling {
    bool told;
    double now, low, high;
} nh_telling;

/* A pin that firmware has taken away from the debugger. */
#define NH_DEBUG_PINS 8
typedef struct nh_debug {
    int32_t pin; /* of all parts */
    bool off;
    nh_time after; /* since the chip began */
} nh_debug;

/* Memory that is written again and again, one of these for each piece on the tape NH_WORN. */
#define NH_WEAR_TIMES 4
typedef struct nh_wear {
    int32_t part;
    uint32_t at, bytes;
    uint64_t times;
    double cycles;
    nh_time last[NH_WEAR_TIMES]; /* the latest at the end */
} nh_wear;

/* A net that somebody holds from outside. */
typedef struct nh_touch {
    double volts, siemens;
    int64_t there; /* of any kind; as wide as the others, so that no byte is left to chance */
} nh_touch;

/* Pulses at a pin. */
#define NH_TRAINS 64
typedef struct nh_train {
    int32_t pin;
    bool told;  /* as a message; no edges */
    bool ask;   /* those who hear it, when the next period begins */
    bool shows; /* it was told, and from now on there are edges, in the middle of a period */
    bool around, next_around;
    bool rewired;                            /* somebody may have been cut off from it */
    nh_time period, start, rise, fall, next; /* period 0: ended */
    double duty;
    nh_time next_period; /* from the next period on */
    double next_duty;
} nh_train;

/* What turns: one for each net. The state is that of the moment `at`. */
typedef struct nh_shaft {
    nh_time at;
    double angle, speed;
    double torque, inertia, dry, viscous; /* sums */
    double lowest, highest;
    double rotor;   /* what the parts say of the inertia */
    double fastest; /* rad/s either way, since the statistics began */
    /* rad that it went either way, and the integral of the squared speed where something is viscous. */
    double path, square;
    /* It belongs to bodies: then all that hangs on it has this inertia, with the rotor, and this torque. */
    bool lent;
    double lent_inertia, lent_torque;
    double load_inertia, load; /* the same without the stops of the link */
} nh_shaft;
/* What one pin adds to its shaft. */
typedef struct nh_turner {
    double torque, inertia, dry, viscous, lowest, highest;
    /* Torque of the motor among the elements of the part until it is asked again, and what it was at that moment. */
    double drive, seen;
    bool stops;
    /* J that the part has given to the shaft, without that motor and less its own friction, up to the moment at
     * which the shaft was at `angle` after `path` and `square`. */
    double work, angle, path, square;
} nh_turner;

typedef enum { NH_SET, NH_PULSE, NH_AMBIENT, NH_SEND, NH_PARAM, NH_HANG } nh_deed_kind;

typedef struct nh_step {
    nh_time at;
    int32_t act;
    int32_t index; /* stimulus, part or element parameter */
    double value;
    nh_time span;          /* length of the ramp or of the pulse */
    uint32_t text, length; /* bytes to send, on the tape of texts */
} nh_step;

typedef enum {
    NH_RECEIVED,
    NH_NEVER_RECEIVED,
    NH_VOLTS,
    NH_AMPS,
    NH_EDGES,
    NH_LIT,
    NH_LIT_THROUGHOUT,
    NH_COLOR,
    NH_COLOR_THROUGHOUT,
    NH_WARMTH,
    NH_BUSY,
    NH_STAYS,
    NH_BLINKS,
    NH_SHOWS,
    NH_SHOWS_THROUGHOUT
} nh_check_kind;
typedef enum { NH_WAITING, NH_WATCHING, NH_DECIDED } nh_check_state;

typedef struct nh_check {
    int32_t kind, state;
    int32_t source; /* number of the expectation in the scenario */
    int32_t index;  /* net or part */
    int32_t slot;   /* window of the circuit */
    int32_t held;   /* the pixels were right; the text was there; the light shone */
    uint32_t text, length;
    nh_time from, to; /* window; for pixels the next look and the last */
    nh_time at;       /* when it was decided */
    double low, high; /* numbers of lit pixels that will do, or colours as 0xrrggbb; of a temperature the
                         ambient and the K/W to it, negative if nobody knows them */
    double joules;    /* heat of the part, as far as counted */
    double a, b;      /* seen: volts; coulombs; rises and falls; how often it lit up, and in b whether
                         somebody looked; pixels; colours; degrees; in a the
                         last time that a text came before its window; points that differ from a
                         picture, and the box around them, see `look_at_picture` */
} nh_check;

static inline bool nh_of_colors(const nh_check *k) {
    return k->kind == NH_COLOR || k->kind == NH_COLOR_THROUGHOUT;
}

static inline bool nh_of_picture(const nh_check *k) {
    return k->kind == NH_SHOWS || k->kind == NH_SHOWS_THROUGHOUT;
}

static inline bool nh_of_pixels(const nh_check *k) {
    return k->kind == NH_LIT || k->kind == NH_LIT_THROUGHOUT || k->kind == NH_BLINKS || nh_of_colors(k) ||
           nh_of_picture(k);
}

/* ------------------------------------------------------------------ core.c */

/* Where the pieces of a block lie, in bytes. */
typedef struct nh_layout {
    size_t size, parts, knobs, buses, alarms, values, outs, circuit;
    size_t talkers, stirs, eyed, ways, chatty, touches, trains, told, shafts, turners, bodies;
    size_t cores, turns, soonest, tellings, begins, debugs, levels;
    size_t *states; /* by part; that of a chip begins with an nh_cpu */
    size_t *cpus;   /* the same by core */
    size_t *pages;  /* of the flash, by core; see nh_flash.h */
    int *alarm_of;  /* wake-up of a part */
    int alarm_count;
} nh_layout;
extern nh_layout nh_at;

extern int nh_nodes;
extern int nh_chain;      /* terminal through which devices talk, or -1 */
extern bool nh_backwards; /* the last device goes first, for tests */
extern size_t nh_tight;   /* recordings have only this part of their room, for tests */

typedef struct nh_setup {
    nh_fidelity fidelity;
    double ambient;
    const double *params, *knobs, *values;
} nh_setup;

void nh_lay_out(void);
void nh_make_devices(int nodes);
void nh_start(nh_device *d, const nh_setup *s);

nh_device *nh_device_at(int node);
static inline nh_part *nh_part_at(nh_device *d, int part) {
    return (nh_part *)((uint8_t *)d + nh_at.parts) + part;
}
static inline nh_knob *nh_knob_at(nh_device *d, int knob) {
    return (nh_knob *)((uint8_t *)d + nh_at.knobs) + knob;
}
static inline nh_bus *nh_bus_at(nh_device *d, int port) {
    return (nh_bus *)((uint8_t *)d + nh_at.buses) + port;
}
static inline void *nh_state_at(nh_device *d, int part) {
    return (uint8_t *)d + nh_at.states[part];
}
static inline nh_circuit *nh_circuit_at(nh_device *d) {
    return (nh_circuit *)((uint8_t *)d + nh_at.circuit);
}
static inline double *nh_values_at(nh_device *d) {
    return (double *)((uint8_t *)d + nh_at.values);
}
static inline nh_core *nh_core_at(const nh_device *d, int core) {
    return (nh_core *)((uint8_t *)(uintptr_t)d + nh_at.cores) + core;
}
/* To be called after a change of `awake`, `hung` or `reach`: which core is next is asked at every step, and is known
 * without a look at each. */
void nh_core_turn(nh_device *d, int core);
static inline nh_cpu *nh_cpu_at(const nh_device *d, int core) {
    return (nh_cpu *)((uint8_t *)(uintptr_t)d + nh_at.cpus[core]);
}

/* Everything that is due no later than `until`, in all devices. False when
 * the simulation cannot go on; nh_trouble() says why. */
bool nh_run(nh_time until);
/* Whether this core has come to the event being handled. If not, that comes again. */
bool nh_core_is_here(int core);

/* At the present time of the device. */
void nh_type(nh_device *d, int part, const uint8_t *bytes, size_t count);
void nh_radio_comes(nh_device *d, int part, const uint8_t *bytes, size_t length);
void nh_turn(nh_device *d, int knob, double value);
void nh_hold(nh_device *d, bool hold);

/* From now on something is wrong with a part, or nothing any more.
 *
 * NH_IS_OFF        as without a supply, whatever its supply does and whatever comes in at its pins
 * NH_HANGS         the program of a chip stands and no interrupt gets through; its timers and its watchdogs
 *                  go on, and any reset ends it
 * NH_STANDS_STILL  nothing goes on in a chip, no watchdog either, and each pin stays as it is, in the middle
 *                  of a pulse and of a character too; until it has no supply
 *
 * Sound again, a program that hung goes on where it stood; what was off or stood still begins anew.
 * False if there is nobody to whom that can happen: the text says why. */
bool nh_break(nh_device *d, int part, nh_ailment how, const char **why);
static inline nh_telling *nh_telling_at(const nh_device *d, int part) {
    return (nh_telling *)((uint8_t *)(uintptr_t)d + nh_at.tellings) + part;
}
static inline nh_debug *nh_debug_at(const nh_device *d, int i) {
    return (nh_debug *)((uint8_t *)(uintptr_t)d + nh_at.debugs) + i;
}
/* By pin: 0, or 1 ps more than the time from the start of the chip to a level that nobody saw, or NH_NEVER once the pin
 * shows what it is given; see nh_level_set() */
static inline nh_time *nh_unseen_at(const nh_device *d, int pin) {
    return (nh_time *)((uint8_t *)(uintptr_t)d + nh_at.levels) + pin;
}
/* A chip begins anew: after a reset the debugger has its pins again. */
void nh_chip_begins(nh_device *d, int part);
/* The least and the most that parts have told begins with what they told last. */
void nh_reset_tellings(nh_device *d);

/* SDA of an I2C target changes at t; NH_NEVER: not. */
void nh_bus_alarm(nh_device *d, int port, nh_time t);
void nh_put(nh_device *d, int pin, nh_out out);
/* It has ever driven or pulled its net. */
bool nh_has_held(nh_device *d, int pin);
/* It has ever driven its net high, by itself or in a train of pulses. */
bool nh_has_raised(nh_device *d, int pin);
bool nh_has_hung(nh_device *d, int pin);
/* A train of pulses does so. */
void nh_raises(nh_device *d, int pin);
/* A change that the circuit heard of. */
void nh_disturbed(nh_device *d);

/* due[] has changed, that of the circuit left aside. */
static inline void nh_others_next(nh_device *d) {
    const nh_time *due = d->due;
    nh_time test = due[NH_CLOSE] < due[NH_OPEN] ? due[NH_CLOSE] : due[NH_OPEN];
    nh_time act = due[NH_STORY] < due[NH_WAKE] ? due[NH_STORY] : due[NH_WAKE];
    act = due[NH_TALK] < act ? due[NH_TALK] : act;
    act = due[NH_SPIN] < act ? due[NH_SPIN] : act;
    act = due[NH_BODIES] < act ? due[NH_BODIES] : act;
    d->others = test < act ? test : act;
}

/* The device of a part that calls a service, unless it may only look. */
nh_device *nh_acting(const nh_part *p, const char *service);

/* The picture on a display, black while it is off. False: it was never on. */
bool nh_picture(nh_device *d, int part, nh_frame *out);
int nh_lit(const nh_frame *f);
typedef struct nh_box {
    int left, top, right, bottom; /* right and bottom are the first column and row behind it */
} nh_box;
/* Points that are not as in the picture `wanted`, which has as many and 3 bytes for each, and the box around them. How
 * they are compared says `Picture` in nihilo-ir. */
int nh_differ(const nh_frame *f, const uint8_t *wanted, nh_box *box);

/* From the least to the most red, green and blue, each for itself, as 0xrrggbb. */
typedef struct nh_colors {
    uint32_t least, most;
} nh_colors;
nh_colors nh_both(nh_colors a, nh_colors b);
nh_colors nh_colors_of(const nh_frame *f);

/* A mistake in a model or in the runtime: the process ends with these words. */
_Noreturn void nh_die(const char *format, ...) __attribute__((format(printf, 1, 2)));
/* The simulation cannot go on because of this device, but the process answers. */
void nh_give_up(const nh_device *d, const char *format, ...) __attribute__((format(printf, 2, 3)));
const char *nh_trouble(void);
void nh_recover(void);  /* the state is another one now */
bool nh_unsolved(void); /* because the circuit has no solution */

/* How much was done since a moment, in the unit of nh_circuit_work(), and how much may be done
 * before the simulation gives up: some at once, and more as time goes on. */
typedef struct nh_work {
    uint64_t events, before; /* `before`: what the circuits had done at that moment */
    nh_time since;
    double at_once, per_second;
} nh_work;
extern nh_work nh_done;
uint64_t nh_worked(void);
void nh_count_anew(void); /* from the present moment on */

/* What the process is doing, for the message when it does not come back. */
typedef struct nh_place {
    const char *path, *what;
    volatile uint64_t count;
} nh_place;
extern nh_place nh_here;
#ifdef NH_PAGE
/* A page asks now and then which part takes its time; see web/page.c. */
extern bool nh_clocked;
void nh_passed(const char *path);
#endif
static inline void nh_is_at(const char *path, const char *what) {
    nh_here.path = path;
    nh_here.what = what;
    nh_here.count++;
#ifdef NH_PAGE
    if (nh_clocked) {
        nh_passed(path);
    }
#endif
}
static inline void nh_enter(int part, const char *what) {
    nh_is_at(part < 0 ? NULL : nh_parts[part].path, what);
}
/* Between events: tells whoever waits, now and then, that it takes long. */
extern volatile sig_atomic_t nh_beat;
void nh_say_busy(void);
static inline void nh_breathe(void) {
    if (nh_beat) {
        nh_say_busy();
    }
}

/* Every event as it is handled, for tests of the order. */
typedef struct nh_seen {
    nh_time at;
    int32_t node;
    uint8_t due, what;
    uint16_t part;
    int32_t detail;
    int32_t pad;
} nh_seen;
typedef enum {
    NH_SAW_CLOSE,
    NH_SAW_TURN,
    NH_SAW_STEP,
    NH_SAW_TYPE,
    NH_SAW_OFF,
    NH_SAW_ON,
    NH_SAW_EDGE,
    NH_SAW_START,
    NH_SAW_WRITE,
    NH_SAW_READ,
    NH_SAW_STOP,
    NH_SAW_SDA,
    NH_SAW_WAKE,
    NH_SAW_OPEN,
    NH_SAW_LOOK,
    NH_SAW_GENERAL,
    NH_SAW_HEARD,
    NH_SAW_SENT,
    NH_SAW_SPI,
    NH_SAW_SOUND,
    NH_SAW_PWM,
    NH_SAW_RADIO
} nh_saw;
extern bool nh_witness;
void nh_testify(nh_device *d, nh_due due, nh_saw what, int part, int detail);
static inline void nh_saw_it(nh_device *d, nh_due due, nh_saw what, int part, int detail) {
    if (nh_witness) {
        nh_testify(d, due, what, part, detail);
    }
}

/* ------------------------------------------------------------------- cpu.c */

/* Runs one of them until `stop`. */
void nh_core_run(nh_device *d, int core, nh_time stop);
/* Whether something else has its turn before this core, or at the same moment. */
bool nh_core_lets_by(nh_device *d, int core);
/* Its chip has lost its supply or got it back: the core stands still. */
void nh_core_power(nh_device *d, int core);
/* A core that hung goes on. */
void nh_core_goes_on(nh_device *d, int core);
void nh_core_slept(nh_device *d, int core);
/* Since when it has not rested, or NH_NEVER while it sleeps or has not rested since its start. */
nh_time nh_core_restless(const nh_device *d, int core);
/* Whether it has rested since its start. */
bool nh_core_rested(const nh_device *d, int core);
/* A watchdog has reset the chip. */
void nh_core_bitten(nh_device *d, int core);
/* After a callback of any part: that of a chip may have put its core to
 * sleep. */
static inline void nh_core_settle(nh_device *d, int part) {
    int core = nh_parts[part].core;
    if (core >= 0) {
        nh_cpu *c = nh_cpu_at(d, core);
        nh_core *k = nh_core_at(d, core);
        c->steady = 0;
        if (c->bitten) {
            nh_core_bitten(d, core);
        }
        if (k->awake && c->asleep) {
            nh_core_slept(d, core);
        }
    }
}

/* The cycle that the core has come to, and when one begins. */
static inline int64_t nh_cycle_of(const nh_cpu *c) {
    return c->target - c->budget;
}
static inline nh_time nh_time_at(const nh_cpu *c, int64_t cycle) {
    uint64_t fs;
    if (!__builtin_mul_overflow((uint64_t)cycle, c->period_fs, &fs)) {
        return c->epoch + fs / 1000;
    }
    return c->epoch + (nh_time)((unsigned __int128)cycle * c->period_fs / 1000);
}
/* The first one that does not begin before t. */
static inline int64_t nh_cycle_at(const nh_cpu *c, nh_time t) {
    if (t <= c->epoch) {
        return 0;
    }
    uint64_t length = t - c->epoch, fs;
    if (!__builtin_mul_overflow(length, 1000, &fs)) {
        return (int64_t)(fs / c->period_fs + (fs % c->period_fs != 0));
    }
    unsigned __int128 cycle = ((unsigned __int128)length * 1000 + c->period_fs - 1) / c->period_fs;
    return cycle > INT64_MAX ? INT64_MAX : (int64_t)cycle;
}

/* Cycles in one go: few enough for `retired`, and for an answer now and then. */
#define NH_STRETCH ((int64_t)1 << 24)
/* Something is due at t: the core that runs has to stop there. */
static inline void nh_core_stop(nh_device *d, nh_time t) {
    nh_cpu *c = nh_cpu_at(d, d->core);
    int64_t now = nh_cycle_of(c), stop = nh_cycle_at(c, t);
    d->stop = t;
    stop = stop > now + NH_STRETCH ? now + NH_STRETCH : stop;
    c->target = stop > now ? stop : now;
    c->budget = c->target - now;
}
static inline void nh_core_due(nh_device *d, nh_time t) {
    if (d->running && t < d->stop) {
        nh_core_stop(d, t);
    }
}
/* It has to stop at once. */
static inline void nh_core_halt(nh_device *d) {
    if (!d->running) {
        return;
    }
    nh_cpu *c = nh_cpu_at(d, d->core);
    if (c->budget > 0) {
        d->stop = 0;
        c->target -= c->budget;
        c->budget = 0;
    }
}

/* What the core has done since the last time. The stack is found too deep when the core comes
 * back, which depends on how the run is cut; the last event before does not. Instructions may be
 * counted ahead and taken back later. */
void nh_core_stack(nh_device *d, int core, uint32_t sp);
static inline void nh_core_stock(nh_device *d, int core) {
    nh_cpu *c = nh_cpu_at(d, core);
    nh_core *k = nh_core_at(d, core);
    if (c->sp_min < k->sp_min) {
        nh_core_stack(d, core, c->sp_min);
    }
    k->instructions += (uint64_t)(int32_t)c->retired;
    k->watched |= c->watched;
    c->sp_min = UINT32_MAX;
    c->retired = 0;
}
static inline nh_time nh_core_now(const nh_cpu *c) {
    return nh_time_at(c, nh_cycle_of(c));
}
static inline nh_time nh_time_of(const nh_device *d) {
    return d->running ? nh_core_now(nh_cpu_at(d, d->core)) : d->now;
}
nh_time nh_core_busy(const nh_device *d, int core);
/* The longest time without a rest, what goes on now counted in, and from when; how many there were of more than half
 * that length, itself among them, and the longest of the others. */
typedef struct nh_stretch {
    nh_time longest, from, other;
    uint64_t times;
} nh_stretch;
nh_stretch nh_core_stretch(const nh_device *d, int core);
void nh_core_reset_stats(nh_device *d);

/* ------------------------------------------------------------------- bus.c */

void nh_bus_edge(nh_device *d, int port, int pin, bool high);
/* If the target only has to keep a level in mind: that of SDA while SCL is low, and that of
 * SCL (`clock`) as long as nobody has addressed it. Of all on a bus one decodes what goes
 * over it. False if there is more to do. */
static inline bool nh_bus_notes(nh_bus *b, bool clock, bool high) {
    if (clock ? b->phase != NH_BUS_IDLE || b->low || b->next_low : b->scl) {
        return false;
    }
    *(clock ? &b->scl : &b->sda) = high;
    return true;
}
/* Does that. */
void nh_bus_hears(nh_device *d, nh_bus *b, int port, bool clock, bool high);
void nh_bus_hold_over(nh_device *d, int port);

/* ---------------------------------------------------------------- talk.c */

void nh_talk_number(void);
void nh_talk_start(nh_device *d);
void nh_eye(nh_device *d, int net); /* somebody looks at this net; -1: from now on nobody at any */
void nh_talk_due(nh_device *d);
void nh_talk_power(nh_device *d, int part);
/* It is on, and its power() has returned. */
void nh_talk_ready(nh_device *d, int part);
/* The target of SPI that takes words at this clock or data pin, or the serial port that takes characters, or -1;
 * and whether the edges there are those of a message, which it gets as such. */
int nh_talk_words(int part, int pin);
bool nh_talk_twice(const nh_device *d, int target);
void nh_talk_edge(nh_device *d, int part, int pin, bool high);
/* Something has changed: what a pin is told, a parameter, a net held from outside. */
void nh_talk_pin(nh_device *d, int pin);
void nh_talk_param(nh_device *d, int param);
bool nh_talk_rests(nh_device *d, int pin, nh_out out);
void nh_talk_touch(nh_device *d, int net, const nh_injection *what);
/* See nh_hangs(). */
bool nh_talk_hangs(const nh_device *d, int pin);
/* The pin is told something else. */
void nh_train_ends(nh_device *d, int pin);
/* Whether pulses or a character are under way at an output, and the level that it has at this moment. */
bool nh_talk_level(nh_device *d, int pin, nh_out *now);

/* ---------------------------------------------------------------- body.c */

/* What moves the bodies of a machine. An image of a single device has none, and none of the code. */
typedef struct nh_mover {
    size_t (*size)(void); /* of its state in the block of a device */
    void (*start)(nh_device *d);
    void (*begin)(nh_device *d); /* a scenario: what acts is on its tape */
    void (*due)(nh_device *d);
    /* Puts a joint somewhere, at rest, before begin(). False: there is no such joint. */
    bool (*place)(nh_device *d, int link, double angle);
    /* The same of something that nothing holds: seven numbers, x y z and the turn w x y z. */
    bool (*put)(nh_device *d, int link, const double pose[7]);
    bool (*has)(int link);
    void (*act)(nh_device *d, const nh_act *a); /* from now on, whatever the scenario says */
    void (*forget)(nh_device *d);               /* all recorded moments but the last */
    uint32_t (*unsolved)(nh_device *d);         /* steps that were not solved to the end */
} nh_mover;
extern const nh_mover *const nh_moves; /* or NULL */
extern const nh_mover nh_body;

/* --------------------------------------------------------------- shaft.c */

void nh_shaft_start(nh_device *d);
nh_shaft nh_shaft_look(const nh_device *d, int net); /* as it is now */
void nh_shaft_reset_stats(nh_device *d);
/* From now on it goes on from here, with this inertia, and with this torque besides that of the parts. */
void nh_shaft_lend(nh_device *d, int net, const nh_lent *lent);
/* What a part has said about its shafts is gone with its supply. */
void nh_shaft_power(nh_device *d, int part);
/* J that has left this part through its shafts since the statistics began; less than 0 if they have brought it some. */
double nh_shaft_work(const nh_device *d, int part);
/* Motors and shafts tell each other what they do. */
void nh_shaft_due(nh_device *d);

/* ----------------------------------------------------------------- story.c */

double nh_ramp_at(const nh_ramp *r, nh_time t);
double nh_knob_now(nh_device *d, int knob);
void nh_do(nh_device *d, const nh_step *s, const uint8_t *text);
void nh_story_next(nh_device *d);
void nh_story_due(nh_device *d);
void nh_check_next(nh_device *d);
void nh_check_close(nh_device *d);
void nh_check_open(nh_device *d);
/* A model has told how warm its part is. */
void nh_check_warmth(nh_device *d, int part, double celsius);
/* A chip has worked without a rest from `since` to `end`, where it `rests` or stops for another reason. */
void nh_check_busy(nh_device *d, int part, nh_time since, nh_time end, bool rests);
void nh_check_text(nh_device *d, int part);
void nh_forget_words(nh_device *d);
/* Statistics begin anew. */
void nh_forget(nh_device *d);
/* A new scenario: clears the tapes, takes what is put on them, begins. */
void nh_clear_story(nh_device *d);
void nh_begin(nh_device *d, nh_time length, double ambient, nh_time look_every, bool reads, int beside);
/* How a check stands now, without touching the device. */
nh_check nh_check_so_far(nh_device *d, size_t index);

/* ------------------------------------------------------------------ tape.c */

typedef struct nh_tape {
    uint8_t *bytes;
    size_t length, room;
} nh_tape;

/* One tape of each kind per device; then for every part a console and the times at
 * which its lines ended, and a curve for every net. */
enum {
    NH_LOG,
    NH_TOLD,
    NH_PICTURES,
    NH_LINK,
    NH_AIR,
    NH_STEPS,
    NH_TEXTS,
    NH_CHECKS,
    NH_TRACED,
    NH_SEEN,
    NH_ACTS,
    NH_MOTION,
    NH_READINGS,
    NH_EVENTS,
    NH_WORN,
    NH_CONSOLES
};

int nh_tape_count(void);
nh_tape *nh_tape_at(const nh_device *d, int tape);
nh_tape *nh_console_at(const nh_device *d, int part);
nh_tape *nh_lines_at(const nh_device *d, int part);
nh_tape *nh_curve_at(const nh_device *d, int net);
void nh_make_tapes(int nodes);

void nh_add(nh_tape *t, const void *bytes, size_t count);
void nh_insert(nh_tape *t, size_t at, const void *bytes, size_t count);
void nh_cut(nh_tape *t, size_t at, size_t count);

typedef struct nh_line {
    nh_time at;
    int32_t part;
    uint32_t fault;
    uint64_t length; /* of the text behind it */
} nh_line;
void nh_write_line(nh_device *d, nh_time at, int part, bool fault, const char *text, size_t length);
/* False: this part has said the same before. */
bool nh_first_time(nh_device *d, int part, const char *text);
/* The same for a fault, `text` made of `format`. False as well where that has made enough others: then it is counted.
 */
bool nh_new_fault(nh_device *d, int part, const char *format, const char *text);

/* A byte on its way to a terminal. */
typedef struct nh_letter {
    nh_time at;
    int32_t part;
    uint32_t byte;
} nh_letter;
void nh_post(nh_device *d, nh_time at, int part, uint8_t byte);
void nh_hear(nh_device *d, int part, uint8_t byte);

/* A packet on its way through the air. The tape is in order of time. */
typedef struct nh_wave {
    nh_time at;
    int32_t from;
    uint32_t length; /* of the bytes behind it */
} nh_wave;

/* From where the readings of converters are counted, see `readings` in src/small.rs. */
typedef enum {
    NH_ASKED,   /* the scenario does something */
    NH_JOLTED,  /* and that at once and outside: a wire, a load */
    NH_BRIDGED, /* the program begins to let a bridge pulse, or sets its gates to a level and leaves them there */
} nh_mark_kind;
typedef struct nh_mark {
    nh_time at;
    uint64_t what; /* kind and number of the deed; or the gates that are high, NH_PULSING while they pulse */
    uint32_t kind, spare;
} nh_mark;
#define NH_PULSING UINT64_MAX
void nh_note_event(nh_device *d, nh_time at, nh_mark_kind kind, uint64_t what);
/* A pin that leads to the gate of a bridge has another level. */
void nh_gate(nh_device *d, int pin, bool high);
/* A pulse train without edges begins or ends there. */
void nh_gate_train(nh_device *d);
/* Whether one of those runs. */
bool nh_gates_run(const nh_device *d);
/* The event that nothing has ended yet, onto the tape. */
void nh_last_gates(nh_device *d);

/* What a converter has told. */
typedef struct nh_reading {
    nh_time at;
    int32_t pin; /* of the board */
    uint32_t code;
} nh_reading;

typedef struct nh_shot {
    nh_time at;
    int32_t part;
    uint16_t width, height;
    uint64_t channels;
} nh_shot;
/* Takes a picture of every display and settles when to look again. */
void nh_look(nh_device *d);
/* What somebody saw between two of those looks, also if nobody else looks at all. */
void nh_keep_picture(nh_device *d, int part, const nh_frame *f);
/* Whether `f` is what was last recorded of this display, and when that was. */
bool nh_still_shown(nh_device *d, int part, const nh_frame *f, nh_time *since);

/* Of a curve. A pair of points without a voltage (not a number) encloses a stretch that
 * was thinned out. */
typedef struct nh_point {
    nh_time at;
    double volts;
} nh_point;

#endif
