/* circuit.c - every voltage and current of one simulated device.
 *
 * The equations and rules are those of analog.md, the tables and solvers those
 * of circuit_tables.h. The unknowns are taken apart into clusters that share
 * none, and every cluster has a time of its own: its last point lies in the past,
 * and what comes next is computed ahead, either in closed form or as one step of
 * the solver. nh_circuit_next() is the earliest moment at which something
 * computed ahead comes true.
 *
 * The first clusters hold the supply nodes, one for each unit of a machine. The
 * others see copies of them, the taps, as fixed voltages. How much each of them
 * is about to draw is known as soon as its
 * step is solved; the supply cluster reckons with that, and when what was really
 * drawn is off by more than a tolerance the two exchange charge and voltages, see
 * supply_to(). A cluster that answers its supply too strongly for this joins it for
 * a while: the two find each step together, see ask_members().
 *
 * A change only marks clusters as stale. They are computed again when somebody
 * asks for the next moment.
 */
#include "nh_cards.h"

#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

/* To ground from every node, so that one without any path has a solution. */
#define STRAY_SIEMENS 1e-12
/* A net to which nothing is connected keeps its voltage for a while, too. */
#define LEAST_FARADS 1e-15
/* So often a step is solved again because a protection has started or a load has changed its piece. */
#define TRIES 20
/* V: by so much a step may be off at the open end of a coil, except in `exact`. What it rings with there are the few
 * picofarads of a net, and next to nothing goes back and forth between them. The steps become so long that the formula
 * itself makes an end of it after some swings; else there would be tens of thousands of them, for nothing in the
 * circuit but the resistance of the coil takes anything from it. */
#define RING_VOLTS 1
/* A supply behind a coil jumps, as that of a motor's model does: the steps go on with one in which the
 * current of the coil changes by no more than this, and that is no longer than this. */
#define STAIR_AMPS 0.01
#define STAIR_SECONDS 5e-7
/* s: the charge of a track that a closing switch takes from a supply is gone after less. What it does there
 * to the voltage across the resistance of the capacitors is no low of the supply: they are coils by then. */
#define SPIKE 10e-12
/* What may come back of an error in the voltage at the other end of a cable. */
#define ECHO 0.3
#define GUARD_VOLTS 0.65
#define GUARD_SIEMENS 0.5
#define LOAD_VOLTS 1.0
/* A net that turns twice within this share of the way between the levels of an input goes on. */
#define SMALL_SWING 0.25
/* A line has come to rest when it switches no input for so many times the longest of the swings before. Each is smaller
 * than the one before, so the last that reaches both levels is among the shortest. */
#define CALM 4
/* Share of that way by which an input that has just switched may fall back, and is in no doubt. */
#define HAIR 0.01
/* The least way between the two levels of an input, V. Many datasheets give an enable one voltage for both. What its
 * part changes when it switches is solved anew from there, and that comes out some 0.5 mV beside where it was. */
#define LEAST_WAY 5e-3
/* Time constants of the low-passes before peaks are taken, s. */
#define LAG 1e-6
#define SLOW_LAG 1e-3
/* How many times that far a net goes at most. What seems to go further follows something that moves steadily. */
#define FORESIGHT 10
/* Nor was it on its way if what is changed at once makes it so many times as fast. */
#define SPED_UP 10
/* A cluster rests when it would move by less than NH_STILL within this time. */
#define REST_SECONDS 1.0
/* If not it is asked again after 1, 3, 7 and then every so many steps, or when the steps have
 * become twice as long. */
#define MOST_PATIENCE 15
/* One that conducted blocks again as soon as its voltage is so far within those limits, V. */
#define AWAKE 5e-3
/* So many plans of supplies that never stand still are watched before they are asked whether they
 * may rest, and at most so many. */
#define WATCHED 15
#define MOST_WATCHED 1000
#define TICK 1e-12
/* A peak is worth a closer look when it may exceed the present one by this. */
#define NOTABLE 1.002
/* Nets on their way may shift one by this share of it unseen. */
#define UNNOTABLE 0.001
/* What has died away becomes zero when this is added and taken away again. */
#define NOTHING 1e-30
#define LOG_STILL -11.512925464970229
/* The tolerance of steps shrinks where a cluster has to stand still by less than this, V. */
#define FINE 0.15e-3
/* A cluster that is hardly finer than NH_STILL has a capacitor that is filled until an input turns, see LATE_STILL in
 * plan.rs. It takes some ms, and the errors of all steps add up: with NH_FAST and what its `still` alone asks for 0.7
 * mV, 3 us by which a reset ended sooner. */
#define HARDLY_FINER 0.8
#define FILLED_SHARE 0.013
/* What a pin tells apart, in units of `still` of its cluster, see UNTOLD in plan.rs. */
#define FINER 10
/* Nobody is told of a supply that moves more often than whenever it is off by this, V. */
#define LEAST_BAND 50e-6
/* Ticks, as a power of two, in which the low-pass before the peaks falls to FADED. */
#define ERA 25
#define FADED 2.6760568726815754e-15
/* Amperes and watts of nets in closed form are rounded to 2^-44, so that nothing is left of
 * many of them when all are gone. */
#define EXACTLY 0x1.8p8
/* So many forms of a net in closed form are kept. */
#define FORMS 4
/* So many pins of a net have six bits each in cluster_state.wiring. */
#define WIRED 10
/* So many terms make a current or a power in a cluster with modes: one for each of these and
 * one for each product of two. */
#define TERMS (NH_STATES * (NH_STATES + 3) / 2)
/* Shortest time constant of a mode, s. */
#define LEAST_TAU 1e-15
/* Errors of many steps can add up. So each uses only this share of what is tolerated. */
#define FAST_SHARE 0.3
#define EXACT_SHARE 0.1
/* A regulator that fills its capacitor stops when it is full, and the current of a whole board
 * ends at once: what is late by a tenth of a microsecond after two hundred is off by 50 mV. */
#define EXACT_SUPPLY_SHARE 0.03
/* Less than this through two transistors one above the other is nobody's concern, A. */
#define CROSSES 10e-3
/* More is no connection, as in src/circuit/plan.rs, ohm. */
#define LEAKS 100e6
/* What a step without a solution is off, as such a share. */
#define UNSOLVED 1e30
/* What the parts of the work take, in the unit of nh_circuit_work(): a net planned in closed
 * form, another cluster planned, a step on top of that, and a call of a solver. */
#define CLOSED_WORK 20
#define PLAN_WORK 20
#define STEP_WORK 20
#define SOLVE_WORK 10
/* The mean of a current that runs away with a voltage may differ from that of a straight
 * line by this share of the current, and by GLIMMER, A. In steps shorter than BRIEF, s,
 * it is good enough anyway. */
#define FAST_CURVE 0.04
#define EXACT_CURVE 0.02
#define GLIMMER 1e-6
#define BRIEF 10e-9
/* Share of what the last step missed that counts for the next one. */
#define REMEMBERED 0.5
/* Second step after a jump as long as nothing better is known, s. */
#define FIRST_STEP 10e-12
/* So much the voltage of a battery may fall while its cluster rests, V. */
#define NAP_VOLTS 100e-6
/* Longest step of the supplies, s. */
#define SUPPLY_SECONDS 1e-3
/* Shorter steps, s, draw their mean current. */
#define LEAST_SLOPE 100e-9
/* How the current of a cluster answers the voltage of its supply is known for this
 * many times as long as the step that showed it, */
#define FARTHER 3
/* and what may be wrong about it later stays below this share of the capacitance. */
#define TRUST 1
/* A supply net counts with at least this capacitance, F. */
#define LEAST_TAP 10e-12
/* S: a closed contact like that is a wire, such as the one that `cuts.rs` puts before a pin which may come off: 1 A
 * leaves less than the band across it, and both ends live on the capacitors of either. */
#define WIRE 1e3
/* F that ground counts with there. */
#define OF_GROUND 1e-3
/* A cluster joins the supplies when it answers a volt with this share of the charge
 * that a tap itself takes up, or more, */
#define JOINS 0.1
/* and leaves them when it was less than this in so many steps in a row. */
#define LEAVES 0.02
#define LOOSE_STEPS 30
/* V by which a supply may be elsewhere than those who joined it thought. */
#define TOGETHER 1e-9
/* Most plans of the supplies for which a cluster that could not join stays away. */
#define LONGEST_WAIT 1000
/* With so many sudden changes between two exchanges only the mean of a current
 * matters. */
#define MANY_KICKS 3
/* After a jump a supply begins with steps of a picosecond, and it is no matter there whether it reckons with the mean.
 * But of three clusters that go on that way two or three change their current from one step to the next: every other
 * step goes by the mean and every other one does not, up and down, and none gets longer. After so many in a row whose
 * `span` is below KICKED, s, the mean no longer counts. */
#define STUCK 100
#define KICKED 1e-11
/* A step of the supplies that was solved ahead is solved again when more than this
 * share of the charge that may be missing was wrong in it. */
#define WRONG 0.25
/* How many times what is tolerated a step of a picosecond may be off as it is. */
#define GROSS 10
/* Share of the charge that may be missing for which no supply gets up. */
#define NEGLIGIBLE 1e-3
/* Share of the charge that may be missing which supplies at rest may still owe. */
#define SOON 0.125
/* The rest of the supplies does not end while their loads change by so little that no
 * supply can be off by more than the band. Such a window is tested at both ends, for
 * so many seconds, */
#define PRESSED 1e4
/* and made this much wider than needed, as a share of what is needed. */
#define HEADROOM 0.25
/* A current that the meters of the supplies have not seen is shown to them when it has
 * lasted so many ticks and differs by this share of itself and so many A. */
#define NOTICED ((nh_time)3000000)
#define UNSEEN 0.01
#define FAINT 1e-7
/* What rounding makes of a sum of currents, A. */
#define TRACE 1e-12
/* ps by which a part may hear late that a pin has moved. */
#define NEARLY 1000
/* ps: a net that would go as far within that is on its way, and its curve may lead past where it ends by more than the
 * millivolts that somebody asks for. */
#define UNDER_WAY 10000
/* A supply whose loads answer it with this share of what holds it needs to be asked
 * again and again. */
#define TOUCHY 0.1
/* How far a supply gives way is found out again when something around it has moved by this much, V:
 * a transistor in front of it may have switched, and a diode halves its resistance within 18 mV. */
#define ELSEWHERE 10e-3
/* The others hear of a supply on the move a little before it is this share of the band behind
 * what they are told next. */
#define LEAD 0.9
/* A supply that is this close to a level, V, has reached it. */
#define CLOSE_ENOUGH 20e-6
/* Below that a supply, V, gives an input nothing to compare with. */
#define DEAD_VOLTS 0.1
/* Ticks for which a part stays off at least when it has lost its supply. If it was on for less
 * than LASTING since the last time it stays off for twice as long as then, and up to that. Real
 * ones keep themselves in reset for a millisecond or so. */
#define PAUSE ((nh_time)10000000)
#define LASTING ((nh_time)1000000000)
/* A regulator that goes on and off so many times within so many ticks finds no rest. */
#define RESTLESS 1000
#define RESTLESS_TIME ((nh_time)100000)

/* Loops over rows of numbers, which are short. */
#ifdef __clang__
#define IN_PAIRS _Pragma("clang loop vectorize_width(2) interleave_count(1)")
#else
#define IN_PAIRS
#endif

typedef struct nh_ramp {
    double from, to;
    nh_time start, end;
} nh_ramp;

typedef struct param_state {
    nh_ramp given, tuned;
    bool covered; /* what the part's own model asked for counts */
} param_state;

typedef struct cluster_state {
    nh_time at;      /* last point */
    nh_time counted; /* measured up to here */
    nh_time end;     /* of the step solved ahead, or NH_NEVER */
    nh_time corner;  /* where a ramp or a spark ends */
    nh_time nap;     /* until then it may rest although a battery in it runs down */
    double slip;     /* V by which that has fallen unseen since the last step */
    /* Closed form: v = goal + off exp(-(t - at) / tau), and goal from `arrives` on. */
    double goal, off, tau, per_tau;
    double left; /* of `off` when it was measured the last time, as a share */
    nh_time arrives;
    bool shown;              /* its gauges show its form */
    bool cells;              /* nothing but cells watches it */
    nh_time bend;            /* protection starts or stops to conduct */
    nh_time piece;           /* what the supply cluster knows about the current ends */
    int form, forms, oldest; /* number of its form, how many are kept, which goes next */
    uint64_t wiring;         /* of all its pins, see rewire() */
    /* Steps */
    double span1, span2;    /* lengths of the last two, s */
    double missed;          /* error of the last one, as a share of what is tolerated */
    double step;            /* proposed for the next, s */
    double start;           /* that worked for the first real one after a jump, s */
    double rate, back;      /* of the step solved ahead */
    double turn;            /* share of it after which protection starts or stops to conduct */
    int patience, skipped;  /* steps to wait before it is asked again whether it rests, */
    double asked;           /* unless they get longer than twice this, s */
    int order;              /* how many points before the last one belong to the same curve */
    int fresh;              /* steps since the last jump */
    int row, low_row;       /* 0 or nh_circuit.meters: where its present readings are */
    int paths;              /* ways through its pins that conduct, or -1 when they have changed */
    int guards;             /* protections that conduct */
    double lowest, highest; /* closed form: V between which none has to start */
    bool closed, rest, stale;
    bool several;    /* closed form with several modes, see modal_state */
    bool fenced;     /* these are those for the present voltages of the supplies */
    bool doubtful;   /* one of its inputs may be in doubt */
    bool even;       /* the step solved ahead goes over a rest: its end shows the mean of it */
    bool joined;     /* takes its steps together with the supply cluster */
    int loose;       /* steps since it answered the supplies strongly */
    int shy, wait;   /* joining failed: plans of the supplies until it tries again */
    bool jumped;     /* something in it was changed at once */
    nh_time changed; /* when that was the last time */
    double swing;    /* s: shorter steps may leave out what its coils do with nets that nothing holds */
    double glide;    /* s of the first steps when that was only a mean over periods, else 0 */
    int glides;      /* such steps to come */
    int arcs;        /* contacts between which one burns */
    bool moving;     /* parameters are ramping */
    bool busy;       /* it changes without being told: it moves, switches or turns */
    bool turning;    /* what its motors induce changes by itself */
    double hertz;    /* of the fastest motor in it, electrically */
    bool driven;     /* a sine or a discharge acts on it */
    bool fed;        /* something is injected into it, or its meters still feel that */
    bool ideal;      /* no capacitor has series resistance or loses capacitance, */
    bool constant;   /* or at least the latter holds */
    bool still;      /* hardly moved in the last step */
    bool clamped;    /* protection conducts, or did at the last point */
    int eyed;        /* so many pins whose part wants to hear when they move */
    uint64_t work;   /* its part of nh_circuit.work since the measurement began */
} cluster_state;

/* The two halves of a pin's protection. Both conduct when the supply is far below
 * ground. */
enum { BELOW = 1, ABOVE = 2 };

/* The state of a pin has an output stage, a pull and both halves of its protection. */
#define PATHS 4

/* What is stored as a whole has no holes, in which would lie whatever was on the stack: the
 * same input leaves the same bytes. So a field may be wider than it needs to be. */
#define NO_HOLES(type, ints, wide)                                                                                     \
    _Static_assert(sizeof(type) == (ints) * sizeof(int) + (wide) * sizeof(double), "a hole in " #type)

/* A way on which current flows into the net of a pin: g (v(to) + volts - v(at)). */
typedef struct path {
    double g;
    double volts;                /* of an ideal source, or across the diodes of the protection */
    int at, to;                  /* positions of the net and of the far end */
    int tie;                     /* if that is a free node of the same cluster, or -1 */
    int heat, amps, draw, stage; /* meters: of the part, of its supply pin, of the supply node, or -1 */
    int guard;                   /* pin whose protection this is, or -1 */
    double forward;              /* the way its diode lets through: 1 into the net, -1 out of it */
} path;
NO_HOLES(path, 8, 3);

/* What a net in closed form does as long as nothing around it changes: a meter
 * shows shape0 + shape1 u + shape2 u^2 when the net is u above `goal`. The pins of a
 * bus go to and fro between a few of these, so some are kept. */
typedef struct form_state {
    uint64_t wiring; /* cluster_state.wiring */
    double goal, tau, per_tau;
    double lag1, lag2;           /* the low-pass keeps lag (e - ef) of u, and of u^2, see lagged(), */
    double top1, top2;           /* which is at most so much of what they start from */
    double below, above;         /* no current through a part turns around while u is between these */
    bool sided;                  /* but one may at the goal */
    bool fresh;                  /* all that holds for the present voltages of the supplies */
    bool bends;                  /* protection will start or stop to conduct on the way */
    bool clean;                  /* no input is in doubt at the goal */
    bool plain;                  /* the whole way there was counted before, and nothing else was to be done */
    int gains;                   /* how many gauges it adds to */
    uint64_t stamp;              /* changes with its gain_states */
    int shifts, was;             /* how many shift_states it has, which lead here from form `was`, */
    uint64_t listed, was_listed; /* and the stamps of the two when these were made */
    /* What its meters have not been told yet: */
    double spent, once, twice; /* integrals of 1, u and u^2 */
    double least, most;        /* u */
    /* A bus starts from the same voltage again and again: */
    double start, log_start;                      /* V above the goal, and its logarithm */
    double all_once, all_twice;                   /* the integrals until nothing is left of it, */
    nh_time takes;                                /* and ticks until then */
    enum { NOT_SEEN, NO_EDGE, WHOLE_EDGE } sweep; /* what follow_edge() saw on the way */
} form_state;

/* What a net in one of its forms adds to the gauge of one of its meters: `steady` at the
 * goal. On its way there from form_state.start its input is steady + in1 e + in2 e^2 when e
 * is left, and the low-pass shows steady + fast1 e + fast2 e^2 and what it kept from before. */
typedef struct gain_state {
    int gauge, meter;
    double steady;
    double in1, in2, fast1, fast2;
    uint64_t pure;     /* or 0: the input comes to `steady` from one side, and without a turn */
    double rise, drop; /* the low-pass goes up and down by no more than this through it, */
    double up, down;   /* and keeps no more than this of it while it forgets the rest. */
    double beyond;     /* Whatever is slower than the low-pass moves it by no more than this. */
    double stir;       /* most of all this together */
    /* How the low-pass turned the last time, all above `steady` and what others add: */
    double from, height; /* where it started, and where it turned, */
    double wait;         /* s from the start until then, */
    double change;       /* and by how much this may be wrong as the start has changed since then */
} gain_state;
NO_HOLES(gain_state, 2, 16);

/* How a gauge changes when a net goes from one of its forms to another. */
typedef struct shift_state {
    int gauge, meter;
    int64_t own;                         /* its gain_state in the new form, or -1 */
    double steady;                       /* the same without what is made up for */
    double slow, left1, left2;           /* and in the low-pass, when that was left of the way before */
    double fast, up, down, beyond, stir; /* of its own gain_state */
} shift_state;
NO_HOLES(shift_state, 2, 10);

/* What such a net takes from the supply behind one of its copies. */
/* What the copy of a supply has made of its integral, for whoever reads that of a net which follows it. */
typedef struct hearsay {
    double whole; /* V s of what the copy stood at, until */
    nh_time at;
    double share;  /* V of the net for each of the supply, when that was known last */
    double gap;    /* V s that the supply itself had more when somebody asked last, */
    double passed; /* and how much of all that the net would have seen */
} hearsay;

typedef struct rail_state {
    double steady, swing;  /* A at the goal, and A for each volt above it */
    double volts;          /* of the supply when that was found out */
    double at_once, later; /* as in piece_state */
    double delay;          /* and this too, for a cluster with modes */
} rail_state;

/* The levels of a watch for a net in closed form. */
typedef struct level_state {
    double up, down;
    double log_left; /* of the way from the one that the net reaches to its goal */
    int8_t way;      /* the goal is above them, 1, or below, -1, or not clear of them */
    nh_time wait;    /* ticks from form_state.start to the one that the net reaches first */
} level_state;

/* A few nets with nothing but resistors and capacitors between them. Their states are the
 * voltages of the nets and, behind these, those inside some of the capacitors. Each state is a
 * constant and a sum of modes: patterns of voltages that die away as a whole, each with a time
 * constant of its own. */
typedef struct modal_state {
    bool formed; /* all down to `top` belongs to the pins and elements as they are */
    int states, terms;
    int from[NH_STATES], to[NH_STATES]; /* nets between which each state lies, -1 for ground */
    int slot[NH_STATES];                /* number of the capacitor that a state behind the nets belongs to */
    double ohms[NH_STATES][NH_STATES];  /* V of net i for 1 A into net j */
    double shape[NH_STATES][NH_STATES]; /* V of state i in mode j, */
    double share[NH_STATES][NH_STATES]; /* and how much of mode i is in 1 V of state j */
    double rate[TERMS];                 /* 1/s at which each term dies away, the slowest mode first */
    double lag[TERMS], top[TERMS];      /* as lag1 and top1 in form_state */
    int order[TERMS];                   /* the terms from the slowest to the fastest, */
    int slow;                           /* so many of which are slower than the low-pass. */
    double fall[TERMS];                 /* From each of the others to the next, -lag falls by so much */
    double goal[NH_STATES];             /* V in the end */
    double part[NH_STATES][NH_STATES];  /* V of state i that mode j makes at the last point */
    nh_time gone[NH_STATES];            /* when nothing is left of a mode */
    double left[NH_STATES];             /* of each mode when it was measured the last time, as a share */
    nh_time turn;                       /* when the first of its nets turns around, or NH_NEVER */
} modal_state;

/* What several meters show together. Those of nets in closed form and of loads are taken
 * together: they show steady + slow E(t), where E falls with the time constant of the
 * low-pass, and nets that are on their way add their gain_state. */
typedef struct gauge_state {
    double peak;
    double tops; /* sum of what each of those that are solved in steps can show at most */
    double steady, slow;
    uint64_t era;              /* at whose beginning E is 1, see set_clock() */
    int mover;                 /* the meter of the net that set out last, */
    double stir, more;         /* which shows at most so much on its way, and all others together, */
    nh_time until, more_until; /* and nothing from then on */
    nh_time since;             /* when one of them changed the last time */
    double bound;              /* most that all of these show until one of them changes, */
    bool rises;                /* but it was not looked whether they do: the end shows that */
    nh_time crest;             /* when they turn on their way, if that may make a peak, */
    bool again;                /* and they may once more after that */
    nh_time looked;            /* when the peak was compared with their sum the last time */
} gauge_state;

/* What the supply cluster was told about the current into one copy of a tap. */
typedef struct piece_state {
    nh_time at;
    double amps, slope, lump; /* A, A/s, and a charge at once, C */
    double steady, swing;     /* closed form: A in the end, and C on top of these until then */
    uint32_t owes;            /* nh_circuit.rests, if `lump` was told as a charge on its way */
    /* How the current grows with the voltage of the tap, S: at once, later, and the
     * time constant in between. */
    double at_once, later, delay;
    double until; /* s for which that holds; beyond it is `later` at most */
    /* What the supply reckons with in the step that is computed, A and A/s from its last point on. */
    double heard, heard_slope;
} piece_state;

/* Charge on its way out of a supply node. A small amount that a net takes over its
 * time constant is announced at once, and then owed until it has flowed. What should
 * have left already is late. */
typedef struct tap_state {
    double seen;                     /* voltage the others reckon with */
    double farads, limit;            /* capacitance, and the charge that may be missing */
    double gentle;                   /* s: nothing flows faster */
    double siemens;                  /* of the sources that hold it, */
    double per_henry;                /* and of the cables through which other units draw from it */
    nh_time at;                      /* moment of the next five */
    double drawn;                    /* C: announced and not yet lost at the last point of the supply cluster */
    double amps, slope;              /* what is drawn */
    double owed, delay;              /* C that still has to flow, and its time constant */
    double known, known_delay;       /* what was owed at the last point, */
    double late, late_delay;         /* and what was late there; it leaves as slowly as it came up */
    double assumed, assumed_slope;   /* A, A/s, what the supply cluster reckons with from there on */
    double steady;                   /* the same without what is made up for */
    double step, answer;             /* C and F: it loses step + answer v in the step that ends at v, */
    double joint;                    /* C that those who take the step with it draw in it, */
    double joint_step, joint_answer; /* and what they would draw at another voltage, in the same way */
    double last;                     /* C: and that in the one before */
    double lost;                     /* C that left with the steps accepted since the last exchange */
    double begun, begun_volts;       /* C: what of `drawn` had flowed there, and the voltage */
    double taken, span;              /* C and s of the last exchanges, for the mean current: */
    bool mean;                       /* it is what counts. Answers to the supply come on top. */
    int kicks;                       /* sudden changes since the last exchange */
    int short_steps;                 /* so many exchanges in a row have a `span` below KICKED */
    nh_time drift;                   /* when `seen` will be off by the band */
    double fine;                     /* V: how well pins know it that tell small voltages apart, or 0, */
    double told;                     /* the voltage that they reckon with, */
    nh_time stray;                   /* and when that will be off by this */
    /* While the supplies rest: */
    double low, high;   /* A: they stay where they are as long as each tap draws between these. Before
                         * that it drew so much since they were asked whether they may rest. */
    double leak;        /* A by which charges that leave at once may add to that in the long run, */
    double heap;        /* C: and what of them has come faster */
    nh_time heaped;     /* when `heap` was brought up to date, */
    nh_time empty;      /* and when it was empty the last time */
    double give;        /* V by which a supply moves at most for each A here */
    double drew;        /* A: mean up to the last point of the supply cluster */
    double least, most; /* A between which their meters have seen everything since the last reset, */
    nh_time beyond;     /* since when it draws more or less, or will, or NH_NEVER */
} tap_state;

/* A supply cluster has these besides. */
typedef struct supply_state {
    int joined;     /* clusters that take their steps with it */
    bool calm;      /* it rests until a tap leaves its window */
    bool eased;     /* it did up to its last point, and the windows still hold */
    bool probed;    /* tap_state.give and the sags are known */
    double swing;   /* V by which a supply can move within the windows */
    int watched;    /* plans of supplies that are not at rest since they were asked, */
    int enough;     /* and how many it takes until they are asked again */
    uint32_t rests; /* how often they came to rest */
} supply_state;

typedef struct pin_state {
    uint8_t out, pull;        /* nh_out */
    uint8_t guard;            /* the halves of its protection that conduct */
    double clamp, clamp_next; /* A through them now and at the end of the step, */
    double clamp_slope;       /* and in closed form with modes for each V of the net */
    double over;              /* V above supply */
    double clamp_amps, clamp_low, clamp_sustained, clamp_coulombs;
    nh_time clamp_at; /* time of clamp_low */
    double doubtful;
    double apart; /* see nh_pin_stats */
    int apart_from;
    double from,
        by; /* V: its part wants to hear when it is so far from there; `by` is 0 if not, `from` NAN until known */
} pin_state;

/* Slices of a window. */
#define SLICES 64
/* The heat of a transistor in windows of several widths: what it has got since the start at the edges of the last
 * slices of each width. */
typedef struct strain_state {
    double joules, weighed; /* J, and J V from drain to source */
    struct {
        double joules[SLICES], weighed[SLICES]; /* at the edges by their number, modulo SLICES */
        uint64_t edge;                          /* the last one that is in there */
        double most, volts;                     /* the worst window since the last reset, J and V */
        nh_time from;
    } width[NH_WIDTHS];
} strain_state;

typedef struct watch_state {
    double up, down; /* levels, V */
    nh_time since;   /* a regulator: it went on `times` times since then */
    int times;
    bool high, doubt;
    /* A doubt: it went further than a HAIR beyond the level, and that far back from where it was sure. */
    bool deep, back;
    double sure;    /* V it had when its level was beyond doubt the last time and its supply was there, or NAN */
    double entered; /* V it had when the doubt began */
} watch_state;

typedef struct net_state {
    double min, max, integral, integral_ever;
    double held_min, held_max;        /* what lasted for nh_net_def.hold */
    double short_for, floor, ceiling; /* s of the short steps up to now, and the voltages between which they were */
    nh_time inside;                   /* since when a supply net is close to its nominal voltage */
    nh_time settled_at;
    double settled_min, settled_max;
    double level;                               /* voltage at which it left the last level, NAN: it says nothing */
    int8_t way;                                 /* it falls, rises, or 0 */
    double turned, level_before, turned_before; /* V where it last turned; what held until then */
    double ahead;                               /* V that it still had to go at the last point, as things were */
    int8_t swing;                 /* it goes up or down as a whole, whatever small steps it takes; 0 at first */
    double from, far;             /* V where that began, and how far it has come */
    double level_from, level_far; /* the same, NAN where it says nothing */
    double lowest_high, highest_low;
    nh_time after, flipped;       /* the change that its last edges came after, and the last of them */
    int flips;                    /* so many came after it */
    nh_time pause;                /* the longest between two of them */
    double swung_high, swung_low; /* as lowest_high and highest_low, between them: levels unless it swung */
    double swings;
    int8_t edge; /* between 30 and 70 %: 1 from below, -1 from above */
    nh_time edge_at;
    double edge_more; /* s after edge_at */
    double rise, fall, rises, falls, rises_ever, falls_ever;
    int windows;
    bool traced;
    nh_time traced_until;
} net_state;

typedef struct part_state {
    bool on;
    nh_time since; /* it came on */
    nh_time pause; /* for so long it stayed off at least, 0 when it never went off */
    nh_time ready; /* it does not come on before, whatever its supply does */
} part_state;

/* What a part has read at one moment. More pins than these are not compared. */
typedef struct read_state {
    nh_time at;
    int count;
    int pin[8], other[8]; /* and the closest one, or -1 for ground */
    double volts[8], apart[8];
} read_state;

typedef struct load_state {
    double asked, amps; /* A, what the model wants and what flows */
    nh_time counted;
    int zone;
} load_state;

typedef struct regulator_state {
    bool on;
    nh_time since;
} regulator_state;

/* A bridge that switches. It takes new values of its parameters when a period begins. */
typedef struct leg_state {
    double duty;
    nh_time period, dead; /* 0: it is off, or has not begun */
    int closed;           /* LOW_SIDE, HIGH_SIDE or NEITHER */
    nh_time next;         /* when that changes, or NH_NEVER */
} leg_state;
enum { NEITHER, LOW_SIDE, HIGH_SIDE };

typedef struct battery_state {
    double amps; /* out of it, while its cluster rests */
} battery_state;

typedef struct injection_state {
    nh_injection what;
    nh_time start, end;
    double siemens;
    double inner, took, inner_next, took_next; /* of the capacitor of a discharge */
} injection_state;

/* Events are sorted by their key. */
typedef struct queued {
    uint64_t key;
    nh_event event;
} queued;

typedef struct window_state {
    bool open;
    int net;
    nh_time since;
    double min, max;
} window_state;

/* The clusters that hold supplies come first, one for each part of a machine that has its own. */
static inline bool is_supply(int k) {
    return k < nh_design.supplies;
}
/* The taps of a supply cluster; none of another one. */
static inline int first_tap(int k) {
    return nh_design.cluster[k].tap;
}
static inline int past_tap(int k) {
    return nh_design.cluster[k].tap + nh_design.cluster[k].taps;
}

/* Where a cluster keeps the first of the supplies of others from which it draws. */
static inline int first_rail(int k) {
    return nh_design.cluster[k].at + nh_design.cluster[k].nodes + nh_design.cluster[k].coils;
}

static int sags(void) {
    int n = 0;
    for (int i = 0; i < nh_design.taps; i++)
        n += nh_design.cluster[nh_design.tap[i].cluster].nodes;
    return n;
}

/* Positions of what the supply clusters know of, copies of others included. */
static int supply_positions(void) {
    const nh_cluster_def *d = &nh_design.cluster[nh_design.supplies - 1];
    return d->at + d->nodes + d->coils + d->rails;
}

/* Leaves of the tree of due times: the supply clusters, the taps, and then all others. */
static int leaves(void) {
    int n = 1;
    while (n < nh_design.clusters + nh_design.taps)
        n *= 2;
    return n;
}
static inline int cluster_leaf(int k) {
    return is_supply(k) ? k : nh_design.taps + k;
}
static inline int tap_leaf(int i) {
    return nh_design.supplies + i;
}
/* Behind the meters of the tables stand two for each net: current and power of a
 * source injected there. */
static int meter_count(void) {
    return nh_design.meters + 2 * nh_design.nets;
}
static int form_meters(void) {
    return FORMS * nh_design.meters;
}

/* Twice what can happen at one time. */
static int queue_length(void) {
    return 3 * nh_design.parts + 2 * nh_design.pins;
}

/* Everything whose size depends on the design lies behind the struct. */
#define ARRAYS(X)                                                                                                      \
    X(cluster_state, cluster, nh_design.clusters)                                                                      \
    X(nh_time, due, 2 * leaves())                                                                                      \
    X(int, stale, nh_design.clusters)                                                                                  \
    X(int, member, nh_design.clusters)   /* those that joined */                                                       \
    X(double, x, nh_design.positions)    /* values at the last point, */                                               \
    X(double, x1, nh_design.positions)   /* at the one before, */                                                      \
    X(double, x2, nh_design.positions)   /* and before that */                                                         \
    X(double, y, nh_design.positions)    /* at the end of the step solved ahead */                                     \
    X(double, over, nh_design.positions) /* most V of a net above the copy of a supply */                              \
    X(double, farads, nh_design.positions)                                                                             \
    X(double, leeway, 2 * nh_design.positions) /* V, see set_leeway() */                                               \
    X(double, leak, nh_design.positions)                                                                               \
    X(double, inner, nh_design.stores) /* as in nh_step */                                                             \
    X(double, took, nh_design.stores)                                                                                  \
    X(double, inner_next, nh_design.stores)                                                                            \
    X(double, took_next, nh_design.stores)                                                                             \
    X(double, card, nh_design.cards)                                                                                   \
    X(nh_line, tie, nh_design.ties)                                                                                    \
    X(double, reading, 2 * meter_count()) /* of the meters, see now_of() */                                            \
    X(double, low, 2 * meter_count())     /* what the low-pass makes of them */                                        \
    X(double, last, meter_count())        /* integral over the last step, */                                           \
    X(double, ever, meter_count())        /* since the start, */                                                       \
    X(double, before, meter_count())      /* and from there to the last reset */                                       \
    X(double, peak, meter_count())        /* unless it shares its gauge */                                             \
    X(double, top, meter_count())         /* if it does: the low-pass stays below this for now */                      \
    X(gauge_state, gauge, nh_design.gauges)                                                                            \
    X(form_state, form, FORMS *nh_design.clusters)                                                                     \
    X(double, shape0, form_meters())                                                                                   \
    X(double, shape1, form_meters())                                                                                   \
    X(double, shape2, form_meters())                                                                                   \
    X(gain_state, gain, form_meters())                                                                                 \
    X(shift_state, shift, form_meters())                                                                               \
    X(rail_state, rail, FORMS *nh_design.positions)                                                                    \
    X(double, pull, NH_STATES *nh_design.positions) /* A that each mode takes at a copy of a supply */                 \
    X(modal_state, modal, nh_design.modals)                                                                            \
    X(double, term, nh_design.terms) /* see terms_of() */                                                              \
    X(level_state, level, FORMS *nh_design.watches)                                                                    \
    X(uint8_t, wiring, (FORMS + 1) * nh_design.pins) /* of the pins now, and in each form */                           \
    X(path, path, PATHS *nh_design.pins)                                                                               \
    X(piece_state, piece, nh_design.positions)                                                                         \
    X(double, sag, sags()) /* V by which each node of the supply cluster falls for each A more at a tap */             \
    X(double, probed_at, supply_positions()) /* V where all of this cluster was when that was found out */             \
    X(double, lie, supply_positions())       /* V where these would come to rest with tap_state.assumed */             \
    X(supply_state, supply, nh_design.supplies)                                                                        \
    X(tap_state, tap, nh_design.taps)                                                                                  \
    X(pin_state, pin, nh_design.pins)                                                                                  \
    X(watch_state, watch, nh_design.watches)                                                                           \
    X(nh_time, cross, nh_design.watches) /* when each will switch, or NH_NEVER */                                      \
    X(net_state, net, nh_design.nets)                                                                                  \
    X(hearsay, hearsay, nh_design.positions) /* of each copy of a supply */                                            \
    X(fight_state, fight, nh_design.nets)                                                                              \
    X(read_state, looked, nh_design.parts)                                                                             \
    X(part_state, part, nh_design.parts)                                                                               \
    X(load_state, load, nh_design.loads)                                                                               \
    X(regulator_state, regulator, nh_design.regulators)                                                                \
    X(leg_state, leg, nh_design.legs)                                                                                  \
    X(nh_half, pair, nh_design.pairs) /* hertz 0: its gates say what conducts */                                       \
    X(stack_state, stack, nh_design.stacks)                                                                            \
    X(gate_state, gate, nh_design.gates)                                                                               \
    X(battery_state, battery, nh_design.batteries)                                                                     \
    X(motor_state, motor, nh_design.motors)                                                                            \
    X(injection_state, injection, nh_design.nets)                                                                      \
    X(param_state, param, nh_design.params)                                                                            \
    X(int, switched, nh_design.parts)                                                                                  \
    X(int, eyed, nh_design.pins) /* pins with pin_state.by, see nh_circuit_eye() */                                    \
    X(queued, queue, queue_length())                                                                                   \
    X(strain_state, strain, nh_design.strains) /* the last, see looks_ahead() */

/* A gate that nothing may hold, since the last reset. */
typedef struct gate_state {
    nh_time changed; /* something about it, for the last time */
    nh_time from;    /* since then nothing holds it, or NH_NEVER, */
    nh_time open;    /* and since then the transistor conducts all the same, or NH_NEVER */
    double seconds, began, volts, across;
    bool on;
} gate_state;

/* A net that outputs drive against each other, since the last reset. */
typedef struct fight_state {
    int highs, lows; /* outputs that drive it so now */
    nh_time since;   /* there are both */
    double count, seconds, longest, began, volts, amps;
    int high, low; /* pins, of the longest time */
} fight_state;

/* What went through two transistors one above the other, since the last reset. */
typedef struct stack_state {
    double amps;     /* at the last point */
    nh_time lone;    /* until then no more than CROSSES went through both */
    double coulombs; /* since then */
    double count, longest, amps_then, joules;
} stack_state;

/* By how much a step may miss its forecast: V, and a share of where it ends. */
typedef struct tolerance {
    double volts, share;
} tolerance;

struct nh_circuit {
    nh_time now;  /* last moment that anybody named */
    double *hunt; /* see swing of nh_step, while somebody asks why there is no solution; else NULL */
    double band;  /* V, see "Clusters" in analog.md */
    tolerance signals, supplies;
    double steep; /* share of a steep current by which its curve may differ from a line */
    nh_ramp ambient;
    int leaves, meters, stale_count;
    nh_time first;  /* when the one in front of the tree of due times is due, */
    int front;      /* its leaf, which is not due as far as the tree knows, */
    int injections; /* that act now */
    int queued, polled, eyes;
    /* The low-pass before the peaks at the time `clock`, see set_clock(). */
    nh_time clock;
    uint64_t era;
    double fade, per_fade;
    double drawn;     /* highest current out of all supplies, A, */
    nh_time drawn_at; /* and when it was noticed */
    int crests;       /* gauges that will be looked at when they turn */
    uint64_t stamps;  /* given out */
    uint64_t solves;  /* calls of a solver */
    uint64_t work;    /* see nh_circuit_work() */
    bool calls;       /* says when a pin has moved, see nh_circuit_eye() */
    bool averaged;    /* bridges with a coil behind them do not switch, see analog.md */
    bool failed;
    bool silent; /* a copy that is only measured: no curves */
    bool ahead;  /* a copy by looks_ahead(): it has no strains */
    bool wired;  /* some contact is a wire, see WIRE */
    char error[400];
    window_state window[NH_WINDOWS];
    struct {
#define X(type, name, count) uint32_t name;
        ARRAYS(X)
#undef X
    } offset;
};

#define X(type, name, count)                                                                                           \
    static inline type *name##_of(const nh_circuit *c) {                                                               \
        return (type *)((char *)c + c->offset.name);                                                                   \
    }
ARRAYS(X)
#undef X

static size_t aligned(size_t n) {
    return (n + 15) & ~(size_t)15;
}

/* Those that joined a supply cluster. */
static inline int *members_of(const nh_circuit *c, int u) {
    return member_of(c) + nh_design.cluster[u].members;
}

static inline int supply_behind(const nh_circuit *c, const tap_state *q) {
    return nh_design.tap[q - tap_of(c)].cluster;
}

size_t nh_circuit_size(void) {
    size_t size = aligned(sizeof(nh_circuit));
#define X(type, name, count) size += aligned(sizeof(type) * (size_t)(count));
    ARRAYS(X)
#undef X
    return size;
}

/* ------------------------------------------------------------------- time */

static inline double seconds(nh_time from, nh_time to) {
    return (double)(to - from) * TICK;
}
/* First whole picosecond that lies `s` seconds or more after `from`. */
static nh_time after(nh_time from, double s) {
    double ticks = s * (1 / TICK);
    if (!(ticks < 9e18))
        return NH_NEVER;
    if (ticks <= 0)
        return from;
    nh_time whole = (nh_time)ticks;
    whole += (double)whole < ticks;
    return whole < NH_NEVER - from ? from + whole : NH_NEVER;
}
/* Whole picoseconds that fit into `s` seconds after `from`, but at least one. */
static nh_time within(nh_time from, double s) {
    double ticks = s * (1 / TICK);
    if (!(ticks < 9e18))
        return NH_NEVER;
    return from + (ticks < 1 ? 1 : (nh_time)ticks);
}
static inline nh_time earlier(nh_time a, nh_time b) {
    return a < b ? a : b;
}
static inline nh_time later_by(nh_time t, nh_time ticks) {
    return ticks < NH_NEVER - t ? t + ticks : NH_NEVER;
}
/* e^-u for u >= 0 */
static inline double decay(double u) {
    return u < 45 ? nh_exp(-u) : 0;
}

/* A net in closed form has arrived when no more than `still` is left. */
static double log_still(const nh_cluster_def *d) {
    return d->still == NH_STILL ? LOG_STILL : nh_log(d->still);
}

static double ramp_at(const nh_ramp *r, nh_time t) {
    if (t >= r->end)
        return r->to;
    if (t <= r->start)
        return r->from;
    return r->from + (r->to - r->from) * (seconds(r->start, t) / seconds(r->start, r->end));
}

static nh_time due_at(const nh_circuit *c, int leaf) {
    return leaf == c->front ? c->first : due_of(c)[c->leaves + leaf];
}

/* When something happens next. */
static inline nh_time first_due(const nh_circuit *c) {
    return earlier(c->first, due_of(c)[1]);
}

static void set_leaf(nh_circuit *c, int leaf, nh_time t) {
    nh_time *due = due_of(c);
    int i = c->leaves + leaf;
    if (due[i] == t)
        return;
    due[i] = t;
    while (i > 1) {
        t = earlier(due[i], due[i ^ 1]);
        i >>= 1;
        if (due[i] == t)
            return;
        due[i] = t;
    }
}

/* A net that has set out crosses its levels one after the other before anything else happens. As
 * long as it stands in front of the tree, the tree need not know. */
static void set_due(nh_circuit *c, int leaf, nh_time t) {
    if (leaf == c->front) {
        c->first = t;
    } else if (t < c->first && leaf >= nh_design.taps + nh_design.supplies && due_of(c)[c->leaves + leaf] == NH_NEVER) {
        if (c->first != NH_NEVER)
            set_leaf(c, c->front, c->first);
        c->front = leaf;
        c->first = t;
    } else {
        set_leaf(c, leaf, t);
    }
}

/* ----------------------------------------------------------------- errors */

/* The first reason counts. From then on every call returns at once. */
static void __attribute__((format(printf, 2, 3))) fail(nh_circuit *c, const char *format, ...) {
    if (c->failed)
        return;
    c->failed = true;
    va_list args;
    va_start(args, format);
    vsnprintf(c->error, sizeof c->error, format, args);
    va_end(args);
}

/* "VBUS, V3V3 and 3 more" */
static void name_nets(int k, char *out, size_t size) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    int nets = 0, shown = 0;
    for (int p = d->at; p < d->at + d->nodes; p++)
        nets += nh_design.net_of[p] >= 0;
    size_t used = 0;
    out[0] = 0;
    for (int p = d->at; p < d->at + d->nodes && shown < 4; p++) {
        if (nets && nh_design.net_of[p] < 0)
            continue;
        used += (size_t)snprintf(out + used, size - used, "%s%s", shown ? ", " : "", nh_design.node[p]);
        shown++;
        if (used >= size)
            return;
    }
    int more = (nets ? nets : d->nodes) - shown;
    if (more > 0)
        snprintf(out + used, size - used, " and %d more", more);
}

static void no_solution(nh_circuit *c, int k);

/* ------------------------------------------------------ constants of elements */

static const nh_ramp *param_ramp(const nh_circuit *c, int i) {
    const param_state *p = &param_of(c)[i];
    return p->covered ? &p->tuned : &p->given;
}
static double param_at(const nh_circuit *c, int i, nh_time t) {
    return ramp_at(param_ramp(c, i), t);
}

/* A spark meets an open connector: what belongs to the harness is not there. */
static bool sparked(const nh_circuit *c, int net) {
    return net >= 0 && injection_of(c)[net].what.kind == NH_INJ_DISCHARGE;
}
static int net_at(int position) {
    if (nh_design.net_of[position] >= 0)
        return nh_design.net_of[position];
    int tap = nh_design.tap_of[position];
    return tap < 0 ? -1 : nh_design.net_of[nh_design.tap[tap].at];
}
static bool disconnected(const nh_circuit *c, const nh_element_def *e) {
    if (!e->harness)
        return false;
    for (int i = 0; i < TERMINALS; i++)
        if (sparked(c, net_at(e->at[i])))
            return true;
    return false;
}

/* Fraction of its voltage a starting regulator aims at. */
static double soft_start(const nh_circuit *c, const nh_element_def *e, nh_time t) {
    const regulator_state *r = &regulator_of(c)[e->slot];
    double length = param_at(c, e->param + 9, t);
    if (!r->on)
        return 0;
    double since = t > r->since ? seconds(r->since, t) : 0;
    return since < length ? since / length : 1;
}

/* ------------------------------------------------------ bridges and motors */

#include "nh_bridges.h"

static nh_time ramp_end(const nh_circuit *c, int element, nh_time t);

static bool is_switching(const nh_circuit *c, const nh_element_def *e) {
    return e->kind == NH_BRIDGE && e->pair < 0 && !(c->averaged && e->choke >= 0);
}

/* The high side is closed in the middle of each period, and all periods of one length begin
 * together, so that the legs of a motor are in step whenever their models set them. */
static nh_time leg_period(const nh_circuit *c, const nh_element_def *e, nh_time t) {
    return after(0, 1 / smaller(at_least(param_at(c, e->param + LEG_HERTZ, t), 1e-3), 1e11));
}
static void turn_leg(nh_circuit *c, int element, nh_time t) {
    const nh_element_def *e = &nh_design.element[element];
    leg_state *q = &leg_of(c)[e->slot];
    if (param_at(c, e->param + LEG_ON, t) < 0.5) {
        *q = (leg_state){.closed = NEITHER, .next = NH_NEVER};
        return;
    }
    bool begins = q->period == 0 || t % q->period == 0 || q->next == NH_NEVER;
    if (begins) {
        q->duty = leg_duty(c, e, t);
        q->period = leg_period(c, e, t);
        q->dead = after(0, param_at(c, e->param + LEG_DEAD, t));
    }
    nh_time in = t % q->period, start = t - in;
    if (q->duty == 0 || q->duty == 1) {
        q->closed = q->duty == 0 ? LOW_SIDE : HIGH_SIDE;
        q->next = NH_NEVER;
        return;
    }
    nh_time off = (nh_time)((1 - q->duty) / 2 * (double)q->period), end = q->period - off;
    /* The low side of the period before may still wait for its turn when this one begins. */
    nh_time late = end + q->dead > q->period ? end + q->dead - q->period : 0;
    nh_time edge[] = {earlier(late, off), off, earlier(off + q->dead, end), end, earlier(end + q->dead, q->period),
                      q->period};
    static const uint8_t closed[] = {NEITHER, LOW_SIDE, NEITHER, HIGH_SIDE, NEITHER, LOW_SIDE};
    int i = 0;
    while (edge[i] <= in)
        i++;
    q->closed = closed[i];
    q->next = start + edge[i];
    /* Nothing happens at the end of a period unless new values wait for it. */
    bool waits = ramp_end(c, element, t) != NH_NEVER || q->duty != leg_duty(c, e, t) ||
                 q->period != leg_period(c, e, t) || q->dead != after(0, param_at(c, e->param + LEG_DEAD, t));
    if (i == 5 && late == 0 && !waits)
        q->next += off;
}

static bool lies_open(const nh_circuit *c, const nh_pair_def *d) {
    return disconnected(c, &nh_design.element[d->fet[0]]) || disconnected(c, &nh_design.element[d->fet[1]]);
}

static nh_leg make_leg(const nh_circuit *c, const nh_element_def *e, nh_time t, const double *p, bool open) {
    nh_leg l = {0};
    if (!open && !is_switching(c, e) && p[LEG_ON] >= 0.5) {
        l = even_leg(c, e, t, p);
    } else if (!open && is_switching(c, e)) {
        l.per_high = leg_of(c)[e->slot].closed == HIGH_SIDE ? 1 / at_least(p[LEG_OHMS_HIGH], LEAST_OHMS) : 0;
        l.per_low = leg_of(c)[e->slot].closed == LOW_SIDE ? 1 / at_least(p[LEG_OHMS_LOW], LEAST_OHMS) : 0;
    }
    leg_bodies(p, open, &l);
    return l;
}

static void refresh(nh_circuit *c, int element, nh_time t) {
    const nh_element_def *e = &nh_design.element[element];
    if (e->cluster < 0)
        return;
    double *card = card_of(c) + e->card, p[PARAMS] = {0};
    int owner = owner_of(element);
    for (int i = e->param; i < nh_design.params && nh_design.param_element[i] == owner; i++)
        p[i - e->param] = param_at(c, i, t);
    bool open = disconnected(c, e);
    if (e->kind == NH_BRIDGE && e->stands >= 0)
        p[LEG_OHMS_LOW] = FOOT_OHMS;
    if (e->kind == NH_BRIDGE) {
        if (e->pair < 0)
            *(nh_leg *)card = make_leg(c, e, t, p, open);
        else if (pair_of(c)[e->pair].hertz == 0 || lies_open(c, &nh_design.pair[e->pair]))
            *(nh_duo *)card = (nh_duo){0};
        else if (!make_duo(c, e, t, &pair_of(c)[e->pair], (nh_duo *)card))
            fail(c, "both transistors at %s would conduct at the same time since one of them is not what it was",
                 nh_design.pin[nh_design.pair[e->pair].pin[0]].name);
        return;
    }
    if (e->kind == NH_SWITCH && p[4] > 0 && !e->limited)
        fail(c, "the contact of %s gets an arc while it runs, and its package says none", nh_design.part[e->part].name);
    if (e->kind == NH_SWITCH && p[3] > 0 && !e->limited)
        fail(c, "the switch of %s gets a limit while it runs, and its package says none", nh_design.part[e->part].name);
    nh_about how = {.open = open,
                    .on = e->kind == NH_LDO && regulator_of(c)[e->slot].on,
                    .ramp = e->kind == NH_LDO ? soft_start(c, e, t) : 0,
                    .even = e->pair >= 0 && pair_of(c)[e->pair].hertz > 0,
                    .warmer = ramp_at(&c->ambient, t) - 25};
    if (!how.open && nh_leads_both_ways((nh_element_kind)e->kind, p, how.warmer))
        say_leads_both_ways(c, e, how.warmer);
    if (e->kind == NH_DIODE && e->stands >= 0)
        stand_below(c, e, t, c->averaged, p);
    nh_make_card((nh_element_kind)e->kind, p, &how, card);
    c->wired |= e->kind == NH_SWITCH && !e->limited && *card >= WIRE;
    if (e->kind == NH_PMSM)
        induce(c, e, t, ((nh_star *)card)->volts);
    if (e->kind == NH_DCMOTOR)
        induce(c, e, t, &((nh_rotor *)card)->volts);
}

/* Whether temperature matters to it. */
static bool is_warm(const nh_circuit *c, const nh_element_def *e, nh_time t) {
    return (e->kind == NH_RESISTOR && param_at(c, e->param + 1, t) != 0) ||
           (e->kind == NH_DIODE && param_at(c, e->param + 6, t) != 0);
}

/* When the next ramp ends that an element follows; NH_NEVER if it follows none. */
static nh_time ramp_end(const nh_circuit *c, int element, nh_time t) {
    const nh_element_def *e = &nh_design.element[element];
    nh_time end = NH_NEVER;
    int owner = owner_of(element);
    for (int i = e->param; i < nh_design.params && nh_design.param_element[i] == owner; i++) {
        if (param_ramp(c, i)->end > t)
            end = earlier(end, param_ramp(c, i)->end);
    }
    if (c->ambient.end > t && is_warm(c, e, t))
        end = earlier(end, c->ambient.end);
    if (e->kind == NH_LDO && regulator_of(c)[e->slot].on) {
        nh_time full = after(regulator_of(c)[e->slot].since, param_at(c, e->param + 9, t));
        if (full > t)
            end = earlier(end, full);
    }
    return end;
}

static void drop_forms(nh_circuit *c, int k);

/* Whether something in a cluster changes without being told, and hertz of the field of its fastest motor. */
static void look_busy(nh_circuit *c, int k) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    cluster_state *s = &cluster_of(c)[k];
    s->hertz = 0;
    s->turning = false;
    for (int i = d->elements; i < d->elements + d->element_count; i++) {
        const nh_element_def *e = &nh_design.element[i];
        if (e->kind != NH_PMSM && e->kind != NH_DCMOTOR)
            continue;
        const motor_state *q = &motor_of(c)[e->slot];
        s->hertz = larger(s->hertz, fabs(q->speed) * pairs_of(c, e, s->at) / TURN);
        s->turning |= s->hertz > 0 || q->acceleration != 0;
    }
    s->busy = s->corner != NH_NEVER || s->turning;
}

/* Looks at a cluster after something in it has changed. */
static void examine(nh_circuit *c, int k) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    cluster_state *s = &cluster_of(c)[k];
    drop_forms(c, k);
    s->paths = -1;
    s->corner = NH_NEVER;
    s->ideal = s->constant = true;
    if (is_supply(k))
        supply_of(c)[k].probed = false;
    for (int i = d->elements; i < d->elements + d->element_count; i++) {
        const nh_element_def *e = &nh_design.element[i];
        s->corner = earlier(s->corner, ramp_end(c, i, s->at));
        if (e->kind == NH_CAPACITOR) {
            const nh_store *store = (const nh_store *)(card_of(c) + e->card);
            s->constant &= store->per_half == 0;
            s->ideal &= store->esr == 0 && store->per_half == 0;
        }
    }
    s->arcs = 0;
    for (int i = d->elements; i < d->elements + d->element_count; i++) {
        const nh_element_def *e = &nh_design.element[i];
        s->arcs += has_arc(c, e);
    }
    s->moving = s->corner != NH_NEVER;
    for (int i = d->elements; i < d->elements + d->element_count; i++) {
        const nh_element_def *e = &nh_design.element[i];
        if (is_switching(c, e))
            s->corner = earlier(s->corner, leg_of(c)[e->slot].next);
    }
    look_busy(c, k);
    s->driven = false;
    for (int p = d->at; p < d->at + d->nodes; p++) {
        int net = nh_design.net_of[p];
        const nh_injection *what = &injection_of(c)[net < 0 ? 0 : net].what;
        if (net < 0 || what->kind == NH_INJ_NONE)
            continue;
        s->fed = true;
        s->driven |= what->kind != NH_INJ_SOURCE;
        if (what->kind == NH_INJ_DISCHARGE)
            s->corner = earlier(s->corner, injection_of(c)[net].end);
    }
}

/* Moves everything that ramps to time t. */
static void follow_ramps(nh_circuit *c, int k, nh_time t) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    for (int i = d->elements; i < d->elements + d->element_count; i++)
        refresh(c, i, t);
}

/* Pins, traces and leakage on every net. */
static void weigh_nets(nh_circuit *c) {
    double *farads = farads_of(c), *leak = leak_of(c);
    for (int p = 0; p < nh_design.positions; p++) {
        farads[p] = 0;
        leak[p] = STRAY_SIEMENS;
    }
    for (int i = 0; i < nh_design.pins; i++) {
        const nh_pin_def *d = &nh_design.pin[i];
        if (d->at == 0 || (d->harness && sparked(c, d->net)))
            continue;
        farads[d->at] += d->farads;
        leak[d->at] += d->leak;
    }
    for (int p = 1; p < nh_design.positions; p++)
        if (nh_design.net_of[p] >= 0)
            farads[p] = at_least(farads[p], LEAST_FARADS);
}

/* ------------------------------------------------------ sums of exponentials */

/* a[0] e^(-r[0] t) + .. + a[n - 1] e^(-r[n - 1] t), with r from small to large. Something
 * constant has r = 0. */
static double sum_at(int n, const double *a, const double *r, double t) {
    double sum = 0;
    for (int i = 0; i < n; i++)
        sum += a[i] * decay(r[i] * t);
    return sum;
}

/* Such a sum goes from one sign to the other between `lo` and `hi`, in one direction. Finds
 * out when. */
static double find_zero(int n, const double *a, const double *r, double lo, double hi) {
    bool above = sum_at(n, a, r, lo) > 0;
    /* What is fast is over when what is slow has hardly begun, so first find out between
     * which of them it happens. */
    for (int i = n - 1; i >= 0 && r[i] > 0; i--) {
        double t = 30 / r[i];
        if (t <= lo)
            continue;
        if (t >= hi)
            break;
        if ((sum_at(n, a, r, t) > 0) != above) {
            hi = t;
            break;
        }
        lo = t;
    }
    double t = lo;
    for (int i = 0; i < 100; i++) {
        double f = 0, slope = 0, bend = 0;
        for (int j = 0; j < n; j++) {
            double now = a[j] * decay(r[j] * t);
            f += now;
            slope -= r[j] * now;
            bend += r[j] * r[j] * now;
        }
        if (f == 0)
            return t;
        if ((f > 0) == above)
            lo = t;
        else
            hi = t;
        /* Where a single exponential with this slope and curvature is zero, or, on the first
         * way down from a turn, a parabola. */
        double z = f * bend / (slope * slope), next;
        if (f * bend < 0 && (f > 0) == above)
            next = t + 2 * fabs(f) / (fabs(slope) + sqrt(slope * slope - 2 * f * bend));
        else
            next = t + (fabs(z) < 1e-6 ? -f / slope * (1 + z / 2) : nh_log(1 - z) * slope / bend);
        if (!(next > lo && next < hi))
            next = lo > 0 ? sqrt(lo) * sqrt(hi) : hi / 2;
        if (fabs(next - t) <= 1e-3 * TICK + 1e-15 * t)
            return next;
        t = next;
    }
    return t;
}

/* The moments between 0 and h at which such a sum passes zero, n - 1 at most. When its slowest
 * part is divided out, it turns around between two of them, and its slope is a sum of one part
 * less. */
static int zeros_of(int n, const double *a, const double *r, double h, double *zero) {
    while (n > 0 && a[0] == 0) {
        a++;
        r++;
        n--;
    }
    if (n < 2)
        return 0;
    double rate[n], slope[n], turn[n], from = 0;
    for (int i = 0; i < n; i++) {
        rate[i] = r[i] - r[0];
        slope[i] = a[i] * rate[i];
    }
    int turns = n > 2 ? zeros_of(n - 1, slope + 1, rate + 1, h, turn) : 0, found = 0;
    turn[turns] = h;
    bool above = sum_at(n, a, rate, 0) > 0;
    for (int i = 0; i <= turns; i++) {
        bool next = sum_at(n, a, rate, turn[i]) > 0;
        if (next != above)
            zero[found++] = n == 2 ? nh_log(-a[1] / a[0]) / rate[1] : find_zero(n, a, rate, from, turn[i]);
        from = turn[i];
        above = next;
    }
    return found;
}

/* -------------------------------------------------- voltages between points */

static modal_state *modal_now(const nh_circuit *c, int k) {
    return &modal_of(c)[nh_design.cluster[k].modal];
}

/* What is left of each mode of a cluster at time t, as a share of what there was at its last
 * point. */
static void find_shares(const cluster_state *s, const modal_state *m, nh_time t, double *share) {
    double h = t > s->at ? seconds(s->at, t) : 0;
    for (int i = 0; i < m->states; i++)
        share[i] = t >= m->gone[i] ? 0 : decay(h * m->rate[i]);
}

/* State i of a cluster when so much of its modes is left. */
static double state_at(const modal_state *m, int i, const double *share) {
    double v = m->goal[i];
    for (int j = 0; j < m->states; j++)
        v += m->part[i][j] * share[j];
    return v;
}

/* The way of net i from the last point on, in V above `level`, as a sum of exponentials. */
static int way_of(const cluster_state *s, const modal_state *m, int i, double level, double *a, double *r) {
    int n = 1;
    a[0] = m->goal[i] - level;
    r[0] = 0;
    for (int j = 0; j < m->states; j++) {
        if (m->gone[j] <= s->at)
            continue;
        a[n] = m->part[i][j];
        r[n++] = m->rate[j];
    }
    return n;
}

/* Seconds from the last point until all nets of a cluster with modes go on in the same
 * direction. */
static double before_turn(const cluster_state *s, const modal_state *m) {
    return m->turn == NH_NEVER ? ALWAYS : seconds(s->at, m->turn);
}

/* Seconds from the last point, but at least `from`, until net i is at a level that lies on its
 * way to the next turn. */
static double reach_level(const cluster_state *s, const modal_state *m, int i, double level, double from) {
    double a[NH_STATES + 1], r[NH_STATES + 1], zero[NH_STATES], h = before_turn(s, m);
    int n = way_of(s, m, i, level, a, r), found = zeros_of(n, a, r, h, zero);
    for (int j = 0; j < found; j++)
        if (zero[j] >= from)
            return zero[j];
    return fabs(sum_at(n, a, r, from)) < fabs(sum_at(n, a, r, h)) ? from : h;
}

static void weigh_points(const cluster_state *s, double h, double *w);
static double error_part(const cluster_state *s, double h);
static tolerance allowed(const nh_circuit *c, int k);

/* Whether a step went elsewhere with a net than its curve did before, further than one may that no coil rings with:
 * there that is tolerated, for the end of the step is right, but between its ends no curve tells what the net does. */
static bool jumps(const nh_circuit *c, const cluster_state *s, int p, double h) {
    double x = x_of(c)[p], w[2];
    weigh_points(s, h, w);
    double guess = x + w[0] * (x1_of(c)[p] - x) + w[1] * (x2_of(c)[p] - x);
    double share = allowed(c, nh_design.cluster_of[p]).share;
    return nh_miss(y_of(c)[p], guess, 1, leeway_of(c)[p], share) * error_part(s, h) > 1;
}

/* Half the curvature of the parabola through the last two points and the end of
 * the step solved ahead, which is h long. Of a net that jumps it is a line: one that fell by 17 uV
 * within the last picosecond, and stays there, would be 0.2 V lower in the middle of the 50 ns that come. */
static inline double bow(const nh_circuit *c, const cluster_state *s, int p, double h) {
    if (!s->order || (nh_design.rings[p] && jumps(c, s, p, h)))
        return 0;
    double x = x_of(c)[p];
    return ((y_of(c)[p] - x) / h - (x - x1_of(c)[p]) / s->span1) / (h + s->span1);
}

/* How far a net in closed form is from its goal at time t, V. */
static double swing_at(const cluster_state *s, nh_time t) {
    return t >= s->arrives ? 0 : t <= s->at ? s->off : s->off * decay(seconds(s->at, t) * s->per_tau);
}

/* Voltage, or current of a coil, at position p of cluster k. */
static double value_at(const nh_circuit *c, int k, int p, nh_time t) {
    const cluster_state *s = &cluster_of(c)[k];
    double x = x_of(c)[p];
    if (t <= s->at)
        return x;
    if (s->several && p < nh_design.cluster[k].at + nh_design.cluster[k].nodes) {
        double share[NH_STATES];
        find_shares(s, modal_now(c, k), t, share);
        return state_at(modal_now(c, k), p - nh_design.cluster[k].at, share);
    }
    if (s->closed)
        return p == nh_design.cluster[k].at ? s->goal + swing_at(s, t) : x;
    if (s->end == NH_NEVER)
        return x;
    double y = y_of(c)[p];
    if (t >= s->end)
        return y;
    double h = seconds(s->at, s->end), dt = seconds(s->at, t);
    const nh_cluster_def *d = &nh_design.cluster[k];
    /* The copy of a supply was moved to where that is known to be by now, so its last point is
     * no part of a curve. */
    bool given = p >= d->at + d->nodes + d->coils;
    return x + dt * ((y - x) / h + (given ? 0 : (dt - h) * bow(c, s, p, h)));
}

/* Where f0 + .. of the given curvature, which is f1 after h, passes 0. */
static double root(double f0, double f1, double h, double curve) {
    double straight = f0 == f1 ? h : f0 / (f0 - f1) * h;
    double b = (f1 - f0) / h - curve * h, inside = b * b - 4 * curve * f0;
    if (!(inside > 0))
        return straight;
    double q = -0.5 * (b + (b < 0 ? -sqrt(inside) : sqrt(inside)));
    if (q != 0 && f0 / q >= 0 && f0 / q <= h)
        return f0 / q;
    if (curve != 0 && q / curve >= 0 && q / curve <= h)
        return q / curve;
    return straight;
}

/* First s in [from, to] at which a + b s + c s^2 is no longer negative, or -1. */
static double first_rise(double a, double b, double c, double from, double to) {
    if (a + from * (b + c * from) >= 0)
        return from;
    double top = c < 0 ? -b / (2 * c) : to;
    if (!(top > from && top < to))
        top = to;
    if (a + top * (b + c * top) < 0)
        return -1;
    double inside = b * b - 4 * a * c, q = -0.5 * (b + (b < 0 ? -1 : 1) * sqrt(inside > 0 ? inside : 0));
    double s1 = c != 0 ? q / c : -1, s2 = q != 0 ? a / q : -1, low = smaller(s1, s2), high = larger(s1, s2);
    double s = low >= from ? low : high;
    return s >= from && s <= top ? s : top;
}

/* Seconds from the last point of cluster k until position p reaches a level that
 * itself moves from l0 to l1 during the step. The caller knows that it does. */
static double reach(const nh_circuit *c, int k, int p, double l0, double l1) {
    const cluster_state *s = &cluster_of(c)[k];
    if (s->several)
        return reach_level(s, modal_now(c, k), p - nh_design.cluster[k].at, l1, 0);
    if (s->closed) {
        double ratio = s->off / (l1 - s->goal);
        return ratio > 1 ? s->tau * nh_log(ratio) : 0;
    }
    double h = seconds(s->at, s->end);
    return root(x_of(c)[p] - l0, y_of(c)[p] - l1, h, bow(c, s, p, h));
}

/* -------------------------------------------------------------------- pins */

static path way(const nh_pin_def *d, bool high, double g) {
    return (path){.g = g,
                  .volts = high ? d->high_volts : 0,
                  .at = d->at,
                  .to = high ? d->high : d->low,
                  .tie = high ? d->tie_high : d->tie_low,
                  .heat = d->heat,
                  .amps = high ? d->enters : -1,
                  .draw = high ? d->draw_high : d->draw_low,
                  .stage = -1,
                  .guard = -1};
}

/* One half of the protection of a pin. */
static path guard_way(int pin, int half) {
    const nh_pin_def *d = &nh_design.pin[pin];
    path w = way(d, half == ABOVE && d->guard_supply, GUARD_SIEMENS);
    w.volts = half == ABOVE ? d->ceiling : -GUARD_VOLTS;
    w.guard = pin;
    w.forward = half == ABOVE ? -1 : 1;
    return w;
}

/* Lists the output stages, pulls and protections of a cluster that conduct. Nothing
 * flows from a net to itself. */
static void find_paths(nh_circuit *c, int k) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    path *list = path_of(c) + PATHS * d->pins;
    int n = 0;
    for (int i = d->pins; i < d->pins + d->pin_count; i++) {
        int pin = nh_design.cluster_pins[i];
        const nh_pin_def *q = &nh_design.pin[pin];
        const pin_state *p = &pin_of(c)[pin];
        if (q->harness && sparked(c, q->net))
            continue;
        if (p->out != NH_Z && !(q->open_drain && p->out == NH_HIGH)) {
            list[n] = way(q, p->out == NH_HIGH, q->drive);
            list[n].stage = q->stage;
            n += list[n].to != q->at;
        }
        if (p->pull != NH_Z) {
            list[n] = way(q, p->pull == NH_HIGH, q->pull);
            n += list[n].to != q->at;
        }
        for (int half = BELOW; half <= ABOVE; half++) {
            if (!(p->guard & half))
                continue;
            list[n] = guard_way(pin, half);
            n += list[n].to != q->at;
        }
    }
    cluster_of(c)[k].paths = n;
}

static const path *paths_of(nh_circuit *c, int k) {
    if (cluster_of(c)[k].paths < 0)
        find_paths(c, k);
    return path_of(c) + PATHS * nh_design.cluster[k].pins;
}

/* Voltage of a net at which one half of the protection of a pin starts to conduct. */
static double corner_of(const nh_pin_def *d, int half, const double *v) {
    if (half == BELOW)
        return v[d->low] - GUARD_VOLTS;
    return d->guard_supply ? v[d->high] + d->ceiling : d->guard_fixed ? v[d->low] + d->ceiling : ALWAYS;
}

/* The halves of the protection that conduct. One starts a microvolt after its corner
 * and ends `late` after it, so that rounding cannot keep it undecided. */
static int guard_at(const nh_pin_def *d, int now, const double *v, double late) {
    const double early = 1e-6;
    double under = corner_of(d, BELOW, v) - v[d->at], over = v[d->at] - corner_of(d, ABOVE, v);
    return (under > (now & BELOW ? -late : early) ? BELOW : 0) | (over > (now & ABOVE ? -late : early) ? ABOVE : 0);
}

/* The state of a pin has changed: everything derived from it has to be found anew. */
static void rewire(nh_circuit *c, int pin) {
    const nh_pin_def *d = &nh_design.pin[pin];
    const pin_state *p = &pin_of(c)[pin];
    if (d->place < 0)
        return;
    cluster_state *s = &cluster_of(c)[d->cluster];
    uint8_t *wiring = &wiring_of(c)[d->place], now = (uint8_t)(p->out | p->pull << 2 | p->guard << 4);
    s->wiring ^= (uint64_t)(*wiring ^ now) << 6 * ((d->place - nh_design.cluster[d->cluster].pins) % WIRED);
    *wiring = now;
    s->paths = -1;
}

static void set_guard(nh_circuit *c, int pin, int guard) {
    pin_state *p = &pin_of(c)[pin];
    cluster_of(c)[nh_design.pin[pin].cluster].guards += (guard != 0) - (p->guard != 0);
    p->guard = (uint8_t)guard;
    rewire(c, pin);
}

/* Share of the way from the voltages x to y after which one half of the protection of a
 * pin starts or stops to conduct, or 1 when it does not. */
static double turn_of_guard(const nh_circuit *c, const nh_pin_def *d) {
    const double *x = x_of(c), *y = y_of(c);
    for (int half = BELOW; half <= ABOVE; half++) {
        double sign = half == BELOW ? -1 : 1;
        double first = sign * (x[d->at] - corner_of(d, half, x)), last = sign * (y[d->at] - corner_of(d, half, y));
        if ((first > 0) != (last > 0))
            return first / (first - last);
    }
    return 1;
}

/* The first of the pins of a cluster. */
static double first_turn(const nh_circuit *c, int k) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    double first = 1;
    for (int i = d->pins; i < d->pins + d->guarded; i++)
        first = smaller(first, turn_of_guard(c, &nh_design.pin[nh_design.cluster_pins[i]]));
    return first;
}

/* Protection that has to conduct, or not, at the present voltages. `late` as in
 * guard_at(): what it passes in the wrong direction is half of that in amperes,
 * and must be less than any leakage. */
#define LATE 1e-12
static bool settle_guards(nh_circuit *c, int k, const double *v, double late) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    bool moved = false;
    for (int i = d->pins; i < d->pins + d->guarded; i++) {
        int pin = nh_design.cluster_pins[i];
        const nh_pin_def *q = &nh_design.pin[pin];
        int now = pin_of(c)[pin].guard, guard = guard_at(q, now, v, late);
        if (guard == now)
            continue;
        set_guard(c, pin, guard);
        moved = true;
    }
    return moved;
}

/* ------------------------------------------------------------ measurements */

/* A meter takes the current or power of something, or a voltage. Its readings lie
 * in two rows, one for the last point of its cluster and one for the end of the
 * step solved ahead, and what the low-pass makes of them in two more. Everything
 * that happens in every step is a plain loop over a piece of such a row. */

static inline double *now_of(const nh_circuit *c, const cluster_state *s) {
    return reading_of(c) + s->row;
}
static inline double *next_of(const nh_circuit *c, const cluster_state *s) {
    return reading_of(c) + (c->meters - s->row);
}

/* The current of all supplies. */
static int supply_gauge(void) {
    return 2 * nh_design.parts;
}
static bool is_shared(int m) {
    return m >= nh_design.meters || nh_design.meter[m].shared;
}
static int gauge_index(int m) {
    if (m < nh_design.meters)
        return nh_design.meter[m].gauge;
    return (m - nh_design.meters) % 2 ? -1 : supply_gauge();
}
static int meter_cluster(int m) {
    return m < nh_design.meters ? nh_design.meter[m].cluster : nh_design.net[(m - nh_design.meters) / 2].cluster;
}
/* What the low-pass makes of a meter whose cluster is solved in steps. */
static double *low_now(const nh_circuit *c, int m) {
    return low_of(c) + cluster_of(c)[meter_cluster(m)].low_row + m;
}
/* To a multiple of 2^-44. */
static inline double exactly(double x) {
    return (x + EXACTLY) - EXACTLY;
}
/* The meter stays below `top` until its cluster is planned again. */
static void set_top(nh_circuit *c, int m, double top) {
    top = top > 0 ? exactly(top) + 0x1p-44 : 0;
    if (top == top_of(c)[m])
        return;
    gauge_of(c)[gauge_index(m)].tops += top - top_of(c)[m];
    top_of(c)[m] = top;
}

/* What a meter shows on its way through some time: a parabola from a to b with a
 * known mean. */
typedef struct course {
    double a, b, mean;
} course;

/* What the low-pass makes of that within h seconds when it stood at y before:
 * from a + to b + mean mean + old y. */
typedef struct passage {
    double h, from, to, mean, old;
} passage;

static passage passage_of(double h) {
    double z = h * (1 / LAG);
    if (z < 0.1) {
        /* Differences of almost the same numbers, by their series. */
        double from = z * z * (-1. / 12 + z * (1. / 20 + z * (-1. / 60 + z / 252)));
        double to = z * z * (1. / 12 + z * (-1. / 30 + z * (1. / 120 - z / 630)));
        double mean = z * (1 + z * (-1. / 2 + z * (3. / 20 + z * (-1. / 30 + z / 168))));
        return (passage){h, from, to, mean, 1 - from - to - mean};
    }
    double old = decay(z), level = (1 - old) / z, mean = 6 / z * (1 + old - 2 * level);
    return (passage){h, level - old - mean / 2, 1 - level - mean / 2, mean, old};
}

static inline double passed(const passage *w, course p, double y) {
    return w->from * p.a + w->to * p.b + w->mean * p.mean + w->old * y;
}

/* The piece of it between two shares of the time. */
static course cut_out(course p, double from, double to) {
    double bulge = 6 * (p.mean - (p.a + p.b) / 2), rise = p.b - p.a + bulge, mid = (from + to) / 2;
    double a = p.a + (rise - bulge * from) * from, b = p.a + (rise - bulge * to) * to;
    return (course){a, b, (a + 4 * (p.a + (rise - bulge * mid) * mid) + b) / 6};
}

/* What the low-pass makes of e^(-t/tau) that has fallen to e, its own response
 * having fallen to ef. */
static double lagged(double tau, double e, double ef, double h, double lag) {
    double d = tau - lag;
    return fabs(d) < 1e-7 * lag ? h / lag * ef : tau * (e - ef) / d;
}

/* Some time in closed form, in which what is left of the whole swing goes from one share to
 * another and u0 V above the goal become u1: the integrals of u and of its square. */
typedef struct stretch {
    double h, from, to;
    double u0, u1;
    double once, twice;
} stretch;

/* From where the net was measured the last time. */
static stretch stretch_of(const cluster_state *s, const form_state *f, nh_time to) {
    double from = s->left, left = to >= s->arrives ? 0 : decay(seconds(s->at, to) * s->per_tau);
    return (stretch){.h = seconds(s->counted, to),
                     .from = from,
                     .to = left,
                     .u0 = s->off * from,
                     .u1 = s->off * left,
                     .once = f->all_once * (from - left),
                     .twice = f->all_twice * (from * from - left * left)};
}

/* What a cluster does while everything around it stays as it is. */
static form_state *form_now(const nh_circuit *c, int k) {
    return &form_of(c)[FORMS * k + cluster_of(c)[k].form];
}
/* The gauges that form number `form` of cluster k adds to. */
static gain_state *gains_of(const nh_circuit *c, int k, int form) {
    return gain_of(c) + form * nh_design.meters + nh_design.cluster[k].meters;
}
static shift_state *shifts_of(const nh_circuit *c, int k, int form) {
    return shift_of(c) + form * nh_design.meters + nh_design.cluster[k].meters;
}
/* A row for one of the kept forms, with an entry for each meter. */
static inline double *row_of(double *rows, int form) {
    return rows + form * nh_design.meters;
}

/* What meter m of a cluster with modes shows from its last point on: a constant, one entry for
 * what each mode adds to it, and one for each product of two modes. */
static double *terms_of(const nh_circuit *c, int k, int m) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    return term_of(c) + d->terms + (m - d->meters) * (1 + modal_now(c, k)->terms);
}
/* What is left of all these terms at time t. */
static void find_term_shares(const nh_circuit *c, int k, nh_time t, double *share) {
    const modal_state *m = modal_now(c, k);
    find_shares(&cluster_of(c)[k], m, t, share);
    for (int i = 0, at = m->states; i < m->states; i++)
        for (int j = i; j < m->states; j++)
            share[at++] = share[i] * share[j];
}

/* The integral of a current over the step solved ahead, by the same formula as the
 * voltages, so that charge is conserved to the last digit. */
static inline double step_charge(const nh_circuit *c, const cluster_state *s, int m) {
    return (next_of(c, s)[m] + s->back * last_of(c)[m]) / s->rate;
}

/* Power has no charge. Its mean over the step is that of a parabola through the point
 * before as well: (a + b) / 2 - before (last - a) - after (b - a). */
typedef struct curve {
    double before, after;
} curve;

static curve curve_of(const cluster_state *s, double h) {
    /* A jump comes right at the beginning of the first step, so that b counts, and the
     * power before it is no part of the curve. */
    if (s->order < 2 || s->even)
        return (curve){0, s->order && !s->even ? 0 : -0.5};
    double both = 6 * (s->span1 + h);
    return (curve){h * h / (s->span1 * both), h / both};
}

/* In a step that is long for what happens in it the parabola bends too much. The mean
 * over the crest of a wave is a little above both ends. */
static inline double mean_power(curve w, double last, double a, double b) {
    double mean = (a + b) / 2 - w.before * (last - a) - w.after * (b - a);
    return larger(0, smaller(1.125 * larger(a, b), mean));
}

/* The same for a current of either sign that runs away with a voltage. What the
 * formula of the voltages makes of an exponential is no measure of it. */
static inline double mean_current(curve w, double last, double a, double b) {
    double mean = (a + b) / 2 - w.before * (last - a) - w.after * (b - a);
    double lowest = smaller(0, 1.125 * smaller(a, b)), highest = larger(0, 1.125 * larger(a, b));
    return larger(lowest, smaller(highest, mean));
}

/* Of a voltage only the highest counts, and nothing is added up over time. */
static inline bool is_height(int kind) {
    return kind == NH_VOLTS || kind == NH_GATE;
}

/* How a meter of a cluster that is solved in steps, or rests, goes on between two
 * moments. */
static course course_of(const nh_circuit *c, const cluster_state *s, int m, nh_time from, nh_time to) {
    double a = now_of(c, s)[m], b = next_of(c, s)[m];
    if (s->end == NH_NEVER)
        return (course){a, a, a};
    double h = seconds(s->at, s->end), mean = (a + b) / 2;
    int kind = m < nh_design.meters ? nh_design.meter[m].kind : NH_SOURCE;
    if (kind == NH_HEAT || kind == NH_IDLE)
        mean = mean_power(curve_of(s, h), last_of(c)[m], a, b);
    else if (kind == NH_STEEP)
        mean = mean_current(curve_of(s, h), last_of(c)[m], a, b);
    else if (!is_height(kind))
        mean = step_charge(c, s, m) / h;
    course whole = {a, b, mean};
    return from == s->at && to == s->end ? whole : cut_out(whole, seconds(s->at, from) / h, seconds(s->at, to) / h);
}

/* The low-passed value of a meter that is solved in steps, now or a little later. */
static double low_at(const nh_circuit *c, int m, nh_time t) {
    const cluster_state *s = &cluster_of(c)[meter_cluster(m)];
    double low = *low_now(c, m);
    t = earlier(t, s->end);
    if (t <= s->counted)
        return low;
    passage w = passage_of(seconds(s->counted, t));
    return passed(&w, course_of(c, s, m, s->counted, t), low);
}

/* What the meters of gauge g that are solved in steps show at time t, without m. */
static double stepped_at(const nh_circuit *c, int g, int m, nh_time t) {
    const nh_gauge_def *d = &nh_design.gauge[g];
    double sum = 0;
    for (int i = d->meters; i < d->meters + d->meter_count; i++) {
        int other = nh_design.gauge_meters[i];
        if (other != m && top_of(c)[other] != 0)
            sum += low_at(c, other, t);
    }
    for (int i = nh_design.meters; g == supply_gauge() && i < c->meters; i += 2)
        if (i != m && top_of(c)[i] != 0)
            sum += low_at(c, i, t);
    return sum;
}

/* Whether cluster k is a net in closed form on its way. */
static bool is_moving(const nh_circuit *c, int k, nh_time t) {
    return k >= 0 && cluster_of(c)[k].closed && cluster_of(c)[k].arrives > t;
}

/* The low-pass before the peaks is shown in1 e + in2 e^2 by a net on its way. It goes up by no
 * more than this, and down by no more than what comes out when both signs are changed. */
static inline double most_of(const form_state *f, double in1, double in2) {
    return in1 >= 0 ? in1 * f->top1 + larger(in2, 0) * f->top2 : larger(in1 + in2, 0) * f->top2;
}

/* What nets in closed form that are on their way at a time add to a gauge, and by how much they
 * can still move it up and down, besides what the low-pass kept from before. */
typedef struct outlook {
    double low, rise, drop;
} outlook;

/* What the low-pass makes of the modes of a cluster in one of its meters when so much of each is
 * left. Those that are faster than the low-pass are taken from the slowest to the fastest: as
 * long as their sums have the same sign, so has the input. */
static gain_state weigh_modes(const modal_state *q, const double *in, const double *share) {
    gain_state g = {.gauge = -1};
    double sum = 0, over = 0, under = 0;
    for (int i = 0; i < q->terms; i++) {
        int j = q->order[i];
        double now = in[j] * share[j], low = now * q->lag[j];
        g.fast1 += low;
        g.stir += fabs(low);
        if (i < q->slow) {
            over += larger(now, 0) * q->top[j];
            under += larger(-now, 0) * q->top[j];
        } else {
            sum += now;
            g.up += larger(sum, 0) * q->fall[i];
            g.down += larger(-sum, 0) * q->fall[i];
        }
    }
    g.beyond = larger(over, under);
    g.rise = g.up + over;
    g.drop = g.down + under;
    return g;
}

static outlook outlook_at(const nh_circuit *c, int g, nh_time t) {
    const nh_gauge_def *d = &nh_design.gauge[g];
    outlook sum = {0, 0, 0};
    for (int i = d->meters; i < d->meters + d->meter_count; i++) {
        int m = nh_design.gauge_meters[i], k = nh_design.meter[m].cluster;
        if (!is_moving(c, k, t))
            continue;
        const cluster_state *s = &cluster_of(c)[k];
        if (s->several) {
            double share[TERMS];
            find_term_shares(c, k, t, share);
            gain_state all = weigh_modes(modal_now(c, k), terms_of(c, k, m) + 1, share);
            sum.low += all.fast1;
            sum.rise += all.rise;
            sum.drop += all.drop;
            continue;
        }
        const form_state *f = form_now(c, k);
        double u = swing_at(s, t);
        double in1 = row_of(shape1_of(c), s->form)[m] * u, in2 = row_of(shape2_of(c), s->form)[m] * u * u;
        sum.low += in1 * f->lag1 + in2 * f->lag2;
        sum.rise += most_of(f, in1, in2);
        sum.drop += most_of(f, -in1, -in2);
    }
    return sum;
}

/* Whether one of them is on its way at time t. */
static inline bool is_stirred(const gauge_state *q, nh_time t) {
    return q->until > t || q->more_until > t;
}

/* What the low-pass has at time t of what came before. */
static double kept_at(const nh_circuit *c, const gauge_state *q, nh_time t) {
    bool same = t == c->clock && q->era == c->era;
    return q->slow * (same ? c->fade : decay(seconds(q->era << ERA, t) * (1 / LAG)));
}

/* What all nets in closed form and all loads show on a gauge at time t, or when one of them
 * changed the last time. */
static double closed_at(const nh_circuit *c, int g, nh_time t) {
    const gauge_state *q = &gauge_of(c)[g];
    t = t < q->since ? q->since : t;
    double sum = q->steady + kept_at(c, q, t);
    return is_stirred(q, t) ? sum + outlook_at(c, g, t).low : sum;
}

/* The sum of all meters of a gauge. */
static double shown_at(const nh_circuit *c, int g, nh_time t) {
    double sum = closed_at(c, g, t);
    return gauge_of(c)[g].tops > 0 ? sum + stepped_at(c, g, -1, t) : sum;
}

/* Whether a shared gauge can have a new peak while meter m, which is solved in steps, shows
 * `own`. */
static bool may_peak(const nh_circuit *c, int m, double own) {
    const gauge_state *q = &gauge_of(c)[gauge_index(m)];
    return own + q->tops - top_of(c)[m] + q->bound > q->peak * NOTABLE;
}

static double gauge_peak(const nh_circuit *c, int gauge) {
    const nh_gauge_def *d = &nh_design.gauge[gauge];
    int m = d->meter_count == 1 ? nh_design.gauge_meters[d->meters] : -1;
    double peak = gauge_of(c)[gauge].peak;
    return m < 0 || is_shared(m) ? peak : larger(peak, peak_of(c)[m]);
}

/* Remembers when most was drawn from the supplies, if that is known up to t. */
static inline void note_draw(nh_circuit *c, nh_time t) {
    double peak = gauge_peak(c, supply_gauge());
    /* The same peak once more is no other one. */
    if (peak > c->drawn * 1.001) {
        c->drawn = peak;
        c->drawn_at = t;
    }
}

/* A meter that is solved in steps stood at `own` at time t, which may make a new peak. What
 * several show together is the same for each of them, and is looked at once. */
static void notice(nh_circuit *c, int m, double own, nh_time t) {
    if (!is_shared(m)) {
        peak_of(c)[m] = larger(peak_of(c)[m], fabs(own));
        return;
    }
    int g = gauge_index(m);
    gauge_state *q = &gauge_of(c)[g];
    if (q->looked == t || !may_peak(c, m, fabs(own)))
        return;
    q->looked = t;
    q->peak = larger(q->peak, fabs(own + stepped_at(c, g, m, t) + closed_at(c, g, t)));
}

/* When a gauge has to be looked at because it turns, or NH_NEVER. */
static void set_crest(nh_circuit *c, gauge_state *q, nh_time t) {
    c->crests += (t != NH_NEVER) - (q->crest != NH_NEVER);
    q->crest = t;
}

/* What a gauge shows at time t above where it ends, as a sum of terms that die away: what the
 * low-pass keeps, and two for each net on its way, or one for each term of its cluster.
 * Returns how many there are. */
static int fading_at(const nh_circuit *c, int g, nh_time t, double *a, double *r) {
    const nh_gauge_def *d = &nh_design.gauge[g];
    int n = 1, last = -1, first = 0;
    double share[TERMS];
    a[0] = kept_at(c, &gauge_of(c)[g], t);
    r[0] = 1 / LAG;
    for (int i = d->meters; i < d->meters + d->meter_count; i++) {
        int m = nh_design.gauge_meters[i], k = nh_design.meter[m].cluster;
        if (!is_moving(c, k, t))
            continue;
        const cluster_state *s = &cluster_of(c)[k];
        const modal_state *q = s->several ? modal_now(c, k) : 0;
        const form_state *f = form_now(c, k);
        int terms = q ? q->terms : 2;
        if (k != last) {
            last = k;
            first = n;
            n += terms;
            for (int j = 0; j < terms; j++) {
                a[first + j] = 0;
                r[first + j] = q ? q->rate[j] : (1 + j) * f->per_tau;
            }
            if (q)
                find_term_shares(c, k, t, share);
            else
                share[0] = swing_at(s, t), share[1] = share[0] * share[0];
        }
        if (q) {
            const double *in = terms_of(c, k, m) + 1;
            for (int j = 0; j < terms; j++)
                a[first + j] += in[j] * share[j] * q->lag[j];
        } else {
            a[first] += row_of(shape1_of(c), s->form)[m] * share[0] * f->lag1;
            a[first + 1] += row_of(shape2_of(c), s->form)[m] * share[1] * f->lag2;
        }
    }
    return n;
}

/* When a sum of n terms b e^(-r t) that has another sign at `lo` than at `hi` passes zero. This
 * is where something else turns, so it need not be precise. */
static double pass_between(int n, const double *b, const double *r, double lo, double hi) {
    double f0 = sum_at(n, b, r, lo), f1 = sum_at(n, b, r, hi), t = hi;
    for (int i = 0; i < 20 && hi - lo > 0.01 * hi; i++) {
        t = (lo * f1 - hi * f0) / (f1 - f0);
        double margin = 0.1 * (hi - lo), f = 0;
        t = t < lo + margin ? lo + margin : t > hi - margin ? hi - margin : t;
        f = sum_at(n, b, r, t);
        if (f * f0 > 0) {
            lo = t;
            f0 = f;
        } else {
            hi = t;
            f1 = f;
        }
    }
    return t;
}

/* Finds when a gauge turns the next time, seen from time `from`, and shows more than ever.
 * It is looked at after times that grow by the root of two each, for which every other
 * exponential is a square. */
static void find_crest(nh_circuit *c, int g, nh_time from) {
    int most = nh_design.gauge[g].meter_count * TERMS + 1;
    double a[most], r[most], b[most], e[2][most], fastest = 0, slope = 0;
    gauge_state *q = &gauge_of(c)[g];
    int n = fading_at(c, g, from, a, r);
    double enough = q->peak * NOTABLE - q->tops, late = 0;
    int last = 0;
    for (int i = 0; i < n; i++) {
        b[i] = a[i] * r[i];
        slope -= b[i];
        fastest = larger(fastest, r[i]);
        last = b[last] == 0 || (b[i] != 0 && r[i] < r[last]) ? i : last;
    }
    set_crest(c, q, NH_NEVER);
    q->again = false;
    double h[2] = {1 / (16 * fastest), 1.4142135623730951 / (16 * fastest)};
    for (int i = 0; i < 200; i++) {
        double *now = e[i % 2], before = slope, t = h[i % 2], left = 0, steep = 0;
        slope = 0;
        for (int j = 0; j < n; j++) {
            now[j] = i < 2 ? decay(r[j] * t) : now[j] * now[j];
            slope -= b[j] * now[j];
            left += fabs(a[j]) * now[j];
            steep += fabs(b[j]) * now[j];
        }
        if (slope * before < 0) {
            double turn = pass_between(n, b, r, late, t), height = fabs(q->steady + sum_at(n, a, r, turn));
            if (height > enough) {
                q->again = q->crest != NH_NEVER;
                if (q->again)
                    return;
                set_crest(c, q, after(from, turn));
                enough = height * NOTABLE;
            }
        }
        /* Once the slowest term outweighs all others together, it does so for good. */
        if (fabs(q->steady) + left <= enough || 2 * fabs(b[last]) * now[last] >= steep)
            return;
        late = t;
        h[i % 2] = 2 * t;
    }
}

/* Nets in closed form turn between the moments at which something changes. What they show
 * together with others is looked at there before any of these is counted further. */
static inline void catch_crest(nh_circuit *c, int g, nh_time to) {
    gauge_state *q = &gauge_of(c)[g];
    while (q->crest <= to) {
        nh_time t = q->crest;
        q->peak = larger(q->peak, fabs(shown_at(c, g, t)));
        if (g == supply_gauge())
            note_draw(c, t);
        if (q->again)
            find_crest(c, g, t);
        else
            set_crest(c, q, NH_NEVER);
    }
}

/* The low-pass before the peaks forgets with E(t) = exp(-(t - t0) / LAG). t0 is the beginning
 * of the present era, so that sums which are kept in units of E do not grow. Comes before
 * anything on a gauge changes at time t. */
static void set_clock(nh_circuit *c, nh_time t) {
    if (t == c->clock)
        return;
    c->clock = t;
    c->era = t >> ERA;
    c->fade = nh_exp(seconds(c->era << ERA, t) * (-1 / LAG));
    c->per_fade = 1 / c->fade;
}

/* What a net in closed form or a load adds to a gauge is about to change, at the time of the
 * clock. close_gauge() has to follow. */
static inline gauge_state *open_gauge(nh_circuit *c, int g) {
    gauge_state *q = &gauge_of(c)[g];
    catch_crest(c, g, c->clock);
    if (q->era != c->era) {
        q->slow = c->era == q->era + 1 ? q->slow * FADED : 0;
        q->era = c->era;
    }
    q->since = c->clock;
    return q;
}

/* The net of this meter shows a gauge no more than `stir` from now on, and only until `until`,
 * besides where it ends and what the low-pass keeps of the time before. */
static inline void set_stir(gauge_state *q, int meter, double stir, nh_time until) {
    nh_time t = q->since;
    if (q->mover != meter && q->until > t) {
        q->more = (q->more_until > t ? q->more : 0) + q->stir;
        q->more_until = q->more_until > q->until ? q->more_until : q->until;
    }
    q->mover = meter;
    q->stir = stir;
    q->until = until;
}

/* What adds these to their gauges is about to do something else than before. Gauges that turned
 * until then are looked at while it is still known what it did. */
static void look_back(nh_circuit *c, const gain_state *g, int n) {
    for (int i = 0; c->crests && i < n; i++)
        if (g[i].gauge >= 0)
            catch_crest(c, g[i].gauge, c->clock);
}

typedef struct meeting {
    double wait, low;
} meeting;

/* A net on its way, whose input only falls, and the low-pass starts y0 above what is left in the
 * end. It turns where it meets its input, s after the start and at most h. The moment need not
 * be found precisely. */
static meeting meeting_of(const form_state *f, const gain_state *g, double y0, double h) {
    double lo = 0, hi = h, slow = y0 - (g->fast1 + g->fast2), side = g->in1 + g->in2 - y0;
    meeting found = {h, y0};
    for (int i = 0; i < 60 && hi - lo > 0.03 * hi; i++) {
        double s = lo > 0 ? sqrt(lo * hi) : hi / 16, e = decay(s * f->per_tau);
        double y = slow * decay(s * (1 / LAG)) + (g->fast1 + g->fast2 * e) * e;
        if (((g->in1 + g->in2 * e) * e - y) * side > 0) {
            lo = s;
        } else {
            hi = s;
            found = (meeting){s, y};
        }
    }
    return found;
}

/* Net `own` in form f has just set out, and the low-pass starts y above where everything ends.
 * Others move the gauge by no more than `more`. Whether it stays below `enough` where it turns.
 * If not, own->wait tells when that is. */
static bool turns_below(const gauge_state *q, const form_state *f, gain_state *own, double y, double more,
                        double enough) {
    double push = own->in1 + own->in2, sign = push < 0 ? -1 : 1;
    if ((push - y) * push <= 0)
        return more == 0 || larger(fabs(q->steady + y), fabs(q->steady)) + more <= enough;
    /* A net that goes to and fro does the same again and again. The higher the low-pass starts
     * the higher it turns, but the rise is no larger. */
    double doubt = larger(0, sign * (y - own->from)) + own->change + more;
    if (fabs(q->steady + own->height + sign * doubt) <= enough)
        return true;
    if (fabs(y - own->from) + own->change <= 1e-3 * fabs(push))
        return false;
    meeting turn = meeting_of(f, own, y, 10 * (LAG + f->tau));
    own->from = y;
    own->height = turn.low;
    own->wait = turn.wait;
    own->change = 0;
    return fabs(q->steady + own->height + sign * more) <= enough;
}

/* What a gauge shows from the time of the clock on has changed. When a new peak cannot be ruled
 * out at once, this decides whether there may be one, and when it has to be looked at. */
static void look_ahead(nh_circuit *c, int g, const form_state *f, gain_state *own, double others) {
    gauge_state *q = &gauge_of(c)[g];
    double enough = q->peak * NOTABLE - q->tops, low = q->steady + q->slow * c->fade;
    double rise = 0, drop = 0, up = 0, down = 0, against = 0;
    if (own) {
        low += own->fast1 + own->fast2;
        rise = own->rise;
        drop = own->drop;
        up = own->up;
        down = own->down;
        against = own->pure ? 0 : q->steady > 0 ? down : up;
    }
    if (larger(low + up, down - low) + others <= enough && larger(others, against) <= UNNOTABLE * q->peak) {
        /* It goes to where it ends without a turn. So it is highest when something changes. */
        q->rises = true;
        return;
    }
    if (others > 0) {
        outlook all = outlook_at(c, g, c->clock);
        low = q->steady + q->slow * c->fade + all.low;
        others = larger(0, larger(all.rise - rise, all.drop - drop));
        rise = all.rise;
        drop = all.drop;
    }
    double high = larger(low, q->steady), deep = smaller(low, q->steady);
    q->bound = smaller(q->bound, larger(high + rise, drop - deep));
    if (q->bound <= enough)
        return;
    if (fabs(low) + q->tops > q->peak) {
        q->peak = larger(q->peak, q->tops > 0 ? fabs(low + stepped_at(c, g, -1, c->clock)) : fabs(low));
        enough = q->peak * NOTABLE - q->tops;
        if (g == supply_gauge())
            note_draw(c, c->clock);
    }
    q->rises = fabs(q->steady) > enough;
    if (!(rise > 0 && high + rise > enough) && !(drop > 0 && drop - deep > enough))
        return;
    bool single = own && f && own->pure;
    if (single && turns_below(q, f, own, low - q->steady, others, enough))
        return;
    if (single && others == 0)
        set_crest(c, q, after(c->clock, own->wait));
    else
        find_crest(c, g, c->clock);
}

/* The low-pass starts `fast` above what the gauge has kept, and then goes to where it ends. On
 * the way there it keeps no more than `up` and `down` of its input, and the rest shifts it by no
 * more than `others`. If a net has just set out that adds to it, this is `own`, and in form f if
 * it is on its own. */
static inline void weigh_gauge(nh_circuit *c, int g, double fast, double up, double down, double others,
                               const form_state *f, gain_state *own) {
    gauge_state *q = &gauge_of(c)[g];
    double low = q->steady + q->slow * c->fade + fast;
    q->bound = larger(larger(low + up, down - low), fabs(q->steady)) + others;
    q->rises = q->again = false;
    if (q->crest != NH_NEVER)
        set_crest(c, q, NH_NEVER);
    if (q->bound > q->peak * NOTABLE - q->tops)
        look_ahead(c, g, f, own, others);
}

/* The same when no net in closed form has just set out. */
static void close_gauge(nh_circuit *c, int g) {
    const gauge_state *q = &gauge_of(c)[g];
    double others = (q->until > c->clock ? q->stir : 0) + (q->more_until > c->clock ? q->more : 0);
    weigh_gauge(c, g, 0, 0, 0, others, 0, 0);
}

/* The low-pass turns where it meets its input, which starts above it and ends below
 * it. */
static void notice_crest(nh_circuit *c, int m, course p, double y0, double h, nh_time from) {
    double lo = 0, hi = 1, low = y0;
    for (int i = 0; i < 10; i++) {
        double mid = (lo + hi) / 2;
        course first = cut_out(p, 0, mid);
        passage w = passage_of(mid * h);
        low = passed(&w, first, y0);
        if ((first.b - low) * (p.a < 0 ? -1 : 1) > 0)
            lo = mid;
        else
            hi = mid;
    }
    notice(c, m, low, after(from, lo * h));
}

/* Charge that counts for a magnitude when the current goes from a to b. */
static double magnitude(double a, double b, double charge, double h) {
    return a * b < 0 ? (a * a + b * b) / (2 * fabs(a - b)) * h : fabs(charge);
}

static bool is_magnitude(int m) {
    return m < nh_design.meters && (nh_design.meter[m].kind == NH_THROUGH || nh_design.meter[m].kind == NH_STEEP);
}

/* Its mean over a step is that of a curve, not a charge. */
static bool is_curved(int m) {
    return m < nh_design.meters && nh_design.meter[m].kind >= NH_HEAT && nh_design.meter[m].kind <= NH_STEEP;
}

/* Meter m follows a course between two moments. */
static void count_course(nh_circuit *c, int m, course p, const passage *w, nh_time from, nh_time to) {
    double *low = low_now(c, m), y0 = *low, y1 = passed(w, p, y0), charge = p.mean * w->h;
    if (p.a == 0 && p.b == 0 && y0 == 0 && charge == 0)
        return;
    ever_of(c)[m] += is_magnitude(m) ? magnitude(p.a, p.b, charge, w->h) : charge;
    *low = (y1 + NOTHING) - NOTHING;
    if (gauge_index(m) < 0)
        return;
    if (fabs(p.a) > fabs(y0) && fabs(p.b) <= fabs(y1))
        notice_crest(c, m, p, y0, w->h, from);
    notice(c, m, y1, to);
}

/* Whether the low-pass may have been higher in between: it turned, and that matters. In
 * the end both may be zero. */
static inline int64_t is_crest(double a, double b, double y0, double y1, double peak) {
    return (fabs(a) > NOTABLE * peak) & (fabs(a) > fabs(y0)) & (fabs(b) <= fabs(y1));
}

/* n currents that stand in a row go through a whole step, from a to b. Returns whether
 * one of them needs a closer look, because it changed its sign or may have been higher
 * in between. */
static inline int64_t count_currents(int n, bool through, const passage *w, double back, double per_rate,
                                     const double *restrict a, const double *restrict b, const double *restrict last,
                                     const double *restrict y0, double *restrict y1, double *restrict ever,
                                     double *restrict peak) {
    double from = w->from, to = w->to, mean = w->mean / w->h, old = w->old;
    int64_t odd = 0;
    IN_PAIRS
    for (int i = 0; i < n; i++) {
        double charge = (b[i] + back * last[i]) * per_rate;
        double y = (from * a[i] + to * b[i] + mean * charge + old * y0[i] + NOTHING) - NOTHING;
        odd |= is_crest(a[i], b[i], y0[i], y, peak[i]);
        if (through)
            odd |= a[i] * b[i] < 0;
        ever[i] += through ? fabs(charge) : charge;
        y1[i] = y;
        peak[i] = larger(peak[i], fabs(y));
    }
    return odd;
}

/* The same for n powers. */
static inline int64_t count_powers(int n, const passage *w, curve v, const double *restrict a, const double *restrict b,
                                   const double *restrict last, const double *restrict y0, double *restrict y1,
                                   double *restrict ever, double *restrict peak) {
    double from = w->from, to = w->to, mean = w->mean, old = w->old, h = w->h;
    int64_t odd = 0;
    IN_PAIRS
    for (int i = 0; i < n; i++) {
        double watts = mean_power(v, last[i], a[i], b[i]);
        double y = (from * a[i] + to * b[i] + mean * watts + old * y0[i] + NOTHING) - NOTHING;
        odd |= is_crest(a[i], b[i], y0[i], y, peak[i]);
        ever[i] += watts * h;
        y1[i] = y;
        peak[i] = larger(peak[i], fabs(y));
    }
    return odd;
}

/* And for n currents that run away with a voltage. */
static inline int64_t count_steep(int n, const passage *w, curve v, const double *restrict a, const double *restrict b,
                                  const double *restrict last, const double *restrict y0, double *restrict y1,
                                  double *restrict ever, double *restrict peak) {
    int64_t odd = 0;
    for (int i = 0; i < n; i++) {
        course p = {a[i], b[i], mean_current(v, last[i], a[i], b[i])};
        double y = (passed(w, p, y0[i]) + NOTHING) - NOTHING;
        odd |= is_crest(a[i], b[i], y0[i], y, peak[i]) | (a[i] * b[i] < 0);
        ever[i] += fabs(p.mean) * w->h;
        y1[i] = y;
        peak[i] = larger(peak[i], fabs(y));
    }
    return odd;
}

static inline void highest_of(int n, const double *restrict a, const double *restrict b, double *restrict peak) {
    IN_PAIRS
    for (int i = 0; i < n; i++)
        peak[i] = larger(peak[i], larger(fabs(a[i]), fabs(b[i])));
}

/* What the rows could not tell. */
static void look_closer(nh_circuit *c, const cluster_state *s, int first, int n, const double *a, const double *b,
                        const double *y0, const double *y1, double h) {
    for (int m = first; m < first + n; m++) {
        if (is_magnitude(m) && a[m] * b[m] < 0) {
            bool steep = nh_design.meter[m].kind == NH_STEEP;
            double counted = steep ? course_of(c, s, m, s->at, s->end).mean * h : step_charge(c, s, m);
            ever_of(c)[m] += magnitude(a[m], b[m], 0, h) - fabs(counted);
        }
        if (is_crest(a[m], b[m], y0[m], y1[m], peak_of(c)[m]))
            notice_crest(c, m, course_of(c, s, m, s->at, s->end), y0[m], h, s->at);
    }
}

/* The meters of a cluster go through the whole step solved ahead. */
static void count_step(nh_circuit *c, int k, const passage *w) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    cluster_state *s = &cluster_of(c)[k];
    double back = s->back, per_rate = 1 / s->rate, *ever = ever_of(c), *peak = peak_of(c);
    const double *a = now_of(c, s), *b = next_of(c, s), *last = last_of(c), *y0 = low_of(c) + s->low_row;
    double *y1 = low_of(c) + (c->meters - s->low_row);
    curve v = curve_of(s, w->h);
    int m = d->meters, n = d->magnitudes, volts = m + d->summed;
    int64_t odd =
        count_currents(n, true, w, back, per_rate, a + m, b + m, last + m, y0 + m, y1 + m, ever + m, peak + m);
    m += n;
    n = d->currents - n;
    odd |= count_currents(n, false, w, back, per_rate, a + m, b + m, last + m, y0 + m, y1 + m, ever + m, peak + m);
    m += n;
    n = d->powers - d->currents;
    odd |= count_powers(n, w, v, a + m, b + m, last + m, y0 + m, y1 + m, ever + m, peak + m);
    m += n;
    odd |= count_steep(volts - m, w, v, a + m, b + m, last + m, y0 + m, y1 + m, ever + m, peak + m);
    s->low_row = c->meters - s->low_row;
    if (odd)
        look_closer(c, s, d->meters, d->summed, a, b, y0, y1, w->h);
    for (int i = d->shared; i < d->shared + d->shared_count; i++) {
        m = nh_design.shared_meters[i];
        if (!may_peak(c, m, top_of(c)[m]))
            continue;
        if (fabs(a[m]) > fabs(y0[m]) && fabs(b[m]) <= fabs(y1[m]))
            notice_crest(c, m, course_of(c, s, m, s->at, s->end), y0[m], w->h, s->at);
        notice(c, m, y1[m], s->end);
    }
    highest_of(d->meter_count - d->rails - d->summed, a + volts, b + volts, peak + volts);
}

/* Meters first .. first + n go through a piece of a step, or stand still. */
static void count_piece(nh_circuit *c, int k, int first, int n, const passage *w, nh_time from, nh_time to) {
    const cluster_state *s = &cluster_of(c)[k];
    for (int m = first; m < first + n; m++) {
        course p = course_of(c, s, m, from, to);
        if (m < nh_design.meters && is_height(nh_design.meter[m].kind))
            peak_of(c)[m] = larger(peak_of(c)[m], larger(fabs(p.a), fabs(p.b)));
        else
            count_course(c, m, p, w, from, to);
    }
}

/* ---------------------------------------------------- measurements of nets */

static bool is_active(const nh_circuit *c, int w) {
    const nh_watch_def *d = &nh_design.watch[w];
    return d->kind != NH_CELL || part_of(c)[nh_design.pin[d->index].part].on;
}

/* On its way up or down a supply takes its signals along. What they do meanwhile
 * says nothing about their drivers. */
static bool is_steady(const nh_circuit *c, int w) {
    const nh_watch_def *d = &nh_design.watch[w];
    return x_of(c)[d->supply] - x_of(c)[d->ground] >= d->steady;
}

/* The slowest way between 30 and 70 % of the supply of the first input. Tells whether that was
 * crossed as a whole, not at all, or what else. */
static int follow_edge(nh_circuit *c, int k, int p, int net, double from, double to) {
    const nh_net_def *d = &nh_design.net[net];
    double lo = 0.3 * d->swing, hi = 0.7 * d->swing;
    if ((from < lo) == (to < lo) && (from < hi) == (to < hi))
        return NO_EDGE;
    if (!is_active(c, d->cell) || !is_steady(c, d->cell))
        return NOT_SEEN;
    net_state *n = &net_of(c)[net];
    const cluster_state *s = &cluster_of(c)[k];
    bool up = to > from;
    double near = up ? lo : hi, far = up ? hi : lo, *slowest = up ? &n->rise : &n->fall;
    bool enters = (from < near) != (to < near), leaves = (from < far) != (to < far);
    if (enters && leaves && s->closed) {
        double wait = s->several ? reach(c, k, p, far, far) - reach(c, k, p, near, near)
                                 : s->tau * nh_log((s->goal - near) / (s->goal - far));
        *slowest = larger(*slowest, wait);
        n->edge = 0;
        return WHOLE_EDGE;
    }
    if (enters) {
        n->edge = up ? 1 : -1;
        n->edge_at = s->at;
        n->edge_more = reach(c, k, p, near, near);
    }
    if (leaves) {
        if (n->edge == (up ? 1 : -1))
            *slowest = larger(*slowest, seconds(n->edge_at, s->at) + (reach(c, k, p, far, far) - n->edge_more));
        n->edge = 0;
    }
    return NOT_SEEN;
}

static bool is_near(double v, double nominal) {
    return fabs(v - nominal) <= 0.05 * fabs(nominal);
}

/* A supply net has settled when it stayed within 5 % for 1 ms. */
static void follow_supply(nh_circuit *c, int k, int p, int net, nh_time from, nh_time to, double v0, double v1) {
    double nominal = nh_design.net[net].volts;
    net_state *n = &net_of(c)[net];
    if (n->settled_at == NH_NEVER) {
        if (!is_near(v1, nominal)) {
            n->inside = NH_NEVER;
            return;
        }
        if (n->inside == NH_NEVER) {
            double edge = nominal + (v0 < v1 ? -0.05 : 0.05) * fabs(nominal);
            n->inside = is_near(v0, nominal) ? from : after(cluster_of(c)[k].at, reach(c, k, p, edge, edge));
        }
        if (to < n->inside || to - n->inside < NH_MS)
            return;
        n->settled_at = n->inside + NH_MS;
        n->settled_min = n->settled_max = value_at(c, k, p, n->settled_at);
    }
    n->settled_min = smaller(n->settled_min, v1);
    n->settled_max = larger(n->settled_max, v1);
}

/* Who asks for the rest of a curve, see nh_circuit_rest(). */
static struct {
    int net;
    void (*point)(void *to, nh_time t, double volts);
    void *to;
} rest;

static void send_point(nh_circuit *c, int net, nh_time t, double v) {
    net_state *n = &net_of(c)[net];
    if (t > n->traced_until || n->traced_until == NH_NEVER) {
        n->traced_until = t;
        if (!c->silent)
            nh_trace(c, net, t, v);
        else if (rest.point && rest.net == net)
            rest.point(rest.to, t, v);
    }
}

/* Points close enough for straight lines between them. */
static void trace_to(nh_circuit *c, int k, int p, int net, nh_time to) {
    const cluster_state *s = &cluster_of(c)[k];
    net_state *n = &net_of(c)[net];
    double rough = larger(1e-3, 0.005 * (n->max - n->min));
    nh_time from = n->traced_until > s->at ? n->traced_until : s->at;
    if (s->several) {
        const modal_state *m = modal_now(c, k);
        double share[NH_STATES];
        for (nh_time t = from;;) {
            find_shares(s, m, t, share);
            double fast = 0;
            for (int j = 0; j < m->states; j++)
                if (fabs(m->part[p - nh_design.cluster[k].at][j]) * share[j] > rough)
                    fast = larger(fast, m->rate[j]);
            t = fast > 0 ? within(t, 0.2 / fast) : to;
            if (t >= to)
                break;
            send_point(c, net, t, value_at(c, k, p, t));
        }
    } else if (s->closed) {
        /* The chord over a fifth of tau is off by 1/200 of what is left. */
        double left = fabs(s->off) * decay(seconds(s->at, from) * s->per_tau);
        for (int i = 1; i < 60 && left > rough; i++, left *= 0.8187) {
            nh_time t = after(from, 0.2 * i * s->tau);
            if (t >= to)
                break;
            send_point(c, net, t, value_at(c, k, p, t));
        }
    } else if (s->end != NH_NEVER) {
        double h = seconds(from, to), off = fabs(bow(c, s, p, seconds(s->at, s->end))) * h * h / 4;
        int pieces = off > rough ? (int)smaller(1 + sqrt(off / rough), 32) : 1;
        for (int i = 1; i < pieces; i++) {
            nh_time t = after(from, h * i / pieces);
            send_point(c, net, t, value_at(c, k, p, t));
        }
    }
    send_point(c, net, to, value_at(c, k, p, to));
}

/* `at`: what a net was before a window opened, in the step in which it opens, does not belong to it. */
static void follow_windows(nh_circuit *c, int net, nh_time at, double v) {
    for (int i = 0, left = net_of(c)[net].windows; left > 0; i++) {
        window_state *w = &c->window[i];
        if (!w->open || w->net != net)
            continue;
        left--;
        if (at < w->since)
            continue;
        w->min = smaller(w->min, v);
        w->max = larger(w->max, v);
    }
}

/* A net was between v0 and v1 for h seconds. */
static void hold(net_state *n, double least, double h, double v0, double v1) {
    double low = smaller(v0, v1), high = larger(v0, v1);
    if (h < least) {
        low = n->short_for > 0 ? smaller(low, n->floor) : low;
        high = n->short_for > 0 ? larger(high, n->ceiling) : high;
        h += n->short_for;
    }
    if (h < least) {
        n->short_for = h;
        n->floor = low;
        n->ceiling = high;
        return;
    }
    n->short_for = 0;
    n->held_min = smaller(n->held_min, high);
    n->held_max = larger(n->held_max, low);
}

/* Net at position p went from v0 to v1. */
static void follow_net(nh_circuit *c, int k, int p, int net, nh_time from, nh_time to, double v0, double v1,
                       double area) {
    const nh_net_def *d = &nh_design.net[net];
    net_state *n = &net_of(c)[net];
    n->integral += area;
    hold(n, d->hold, seconds(from, to), v0, v1);
    if (d->cell >= 0)
        follow_edge(c, k, p, net, v0, v1);
    /* Where a supply is at the end of so short a step shows in the next long one, if it stays there. */
    if (!is_supply(k) || seconds(from, to) >= SPIKE) {
        double low = is_supply(k) ? smaller(v0, v1) : v1, high = is_supply(k) ? larger(v0, v1) : v1;
        n->min = smaller(n->min, low);
        n->max = larger(n->max, high);
        if (n->windows) {
            if (is_supply(k))
                follow_windows(c, net, from, v0);
            follow_windows(c, net, to, v1);
        }
        if (d->volts > 0)
            follow_supply(c, k, p, net, from, to, v0, v1);
    }
    if (n->traced)
        trace_to(c, k, p, net, to);
}

/* Follows a net over all its small steps: it turns when it comes back by more than a small swing. */
static void follow_swing(net_state *n, const watch_state *w, double v, double level) {
    if (n->swing * (v - n->far) >= 0 && n->swing) {
        n->far = v;
        n->level_far = level;
    } else if (fabs(v - n->far) >= SMALL_SWING * (w->up - w->down)) {
        n->from = n->far;
        n->level_from = n->level_far;
        n->swing = v > n->far ? 1 : -1;
        n->far = v;
        n->level_far = level;
    }
}

/* The net starts to move. Remembers where, for the worst levels between edges. A level also
 * ends when something is changed at once and the net goes on the way it went, even if that
 * hardly shows at first, unless it was on its way: what switches beside an edge ends no level. If nothing was changed
 * and it turns back soon, as a gate does while the drain moves, it never came to a new level. Neither did it if it
 * turns or something is changed again among the voltages that no input can tell apart: the light of a slot that passes
 * moves a net in many small steps, and all of them are one edge. */
static void leave_level(nh_circuit *c, int p, double v, int way, bool jumped) {
    int net = nh_design.net_of[p], cell = net < 0 ? -1 : nh_design.net[net].cell;
    if (cell < 0)
        return;
    net_state *n = &net_of(c)[net];
    const watch_state *w = &watch_of(c)[cell];
    double level = is_steady(c, cell) ? v : NAN;
    follow_swing(n, w, v, level);
    double ahead = n->way * n->ahead / (w->up - w->down);
    bool going = ahead >= SMALL_SWING && ahead <= FORESIGHT;
    if (jumped && !going && (w->high ? v >= w->up : v <= w->down))
        n->way = 0;
    bool turns = way != 0 && way != n->way;
    if ((jumped || turns) && v > w->down && v < w->up) {
        n->level = n->level_before = n->swing == (w->high ? -1 : 1) ? n->level_from : n->level_far;
        n->turned = n->turned_before = v;
        if (turns)
            n->way = (int8_t)way;
        return;
    }
    if (!turns)
        return;
    if (n->way != 0 && fabs(v - n->turned) < SMALL_SWING * (w->up - w->down)) {
        n->level = n->level_before;
        n->turned = n->turned_before;
    } else {
        n->level_before = n->way == 0 ? level : n->level;
        n->turned_before = n->way == 0 ? v : n->turned;
        n->level = level;
        n->turned = v;
    }
    n->way = (int8_t)way;
}

/* What the net at position p still has to go from the last point on, V. */
static void set_ahead(nh_circuit *c, int p, double volts) {
    int net = nh_design.net_of[p];
    if (net >= 0)
        net_of(c)[net].ahead = volts;
}

/* The same after a step of h seconds by `move`, from the one before it: a net that charges through a resistance gets
 * slower and slower. One that does not may follow something else, so it counts as being where it belongs. */
static double way_ahead(double move, double h, double before, double h_before) {
    if (h <= 0 || h_before <= 0 || move * before <= 0)
        return 0;
    double slope = move / h;
    double bend = (before / h_before - slope) / ((h + h_before) / 2);
    if (bend * slope <= 0)
        return 0;
    double volts = (slope - bend * h / 2) * slope / bend;
    return volts;
}

/* V by which v is beyond the level that this input would have to pass to switch, on the side where it is sure. */
static double beyond(const watch_state *q, double v) {
    return q->high ? v - q->up : q->down - v;
}

/* How often an input was in doubt and came back without switching, on its net's way from v0 at `from` to v1. One that
 * goes up behind its supply, whose levels are ahead of it, is in none; one that stays where it is while they pass it
 * is. */
static void doubt(nh_circuit *c, int w, nh_time from, double v0, double v1) {
    watch_state *q = &watch_of(c)[w];
    const nh_watch_def *d = &nh_design.watch[w];
    /* Whose datasheet gives one voltage for both ways guarantees every other voltage. */
    if (d->kind != NH_CELL || !is_active(c, w) || q->up - q->down < 2 * LEAST_WAY)
        return;
    bool steady = is_steady(c, w);
    double far = beyond(q, v1), hair = HAIR * (q->up - q->down);
    if (far >= 0) {
        if (q->doubt && q->deep && (q->back || fabs(v1 - q->entered) <= hair))
            pin_of(c)[d->index].doubtful++;
        q->doubt = q->deep = q->back = false;
        q->sure = steady ? v1 : NAN;
        return;
    }
    if (!q->doubt) {
        if (steady && isnan(q->sure) && from >= part_of(c)[nh_design.pin[d->index].part].since && beyond(q, v0) >= 0)
            q->sure = v0;
        if (!steady || isnan(q->sure))
            return;
        q->entered = v1;
        q->doubt = true;
    }
    q->deep |= far < -hair;
    q->back |= beyond(q, v1) < beyond(q, q->sure) - hair;
}

/* What flowed through the protection of a pin: its peak, its charge, and what the
 * slow low-pass makes of it by time t. */
static void count_clamp(pin_state *p, double peak, double charge, double low, nh_time t) {
    p->clamp_amps = larger(p->clamp_amps, peak);
    p->clamp_coulombs += charge;
    p->clamp_low = p->clamp_low * decay(seconds(p->clamp_at, t) * (1 / SLOW_LAG)) + low;
    p->clamp_at = t;
    p->clamp_sustained = larger(p->clamp_sustained, p->clamp_low);
}

/* ------------------------------------------- what the supply cluster is told */

/* Charge announced since the last point of the supply cluster, with what was owed
 * there. */
static double drawn(const tap_state *q, nh_time t) {
    double h = seconds(q->at, t);
    return q->drawn + h * (q->amps + h / 2 * q->slope);
}

/* The part of it that the supply cluster does not know of. */
static double missing(const nh_circuit *c, const tap_state *q, nh_time t) {
    int u = supply_behind(c, q);
    double h = seconds(cluster_of(c)[u].at, t);
    return drawn(q, t) - q->known - q->late - h * (q->assumed + h / 2 * q->assumed_slope);
}

/* What is left of a charge that flows for h seconds with a time constant. */
static double left_of(double charge, double delay, double h) {
    return charge == 0 || delay <= 0 ? 0 : charge * decay(h / delay);
}

/* Charge that leaves within h seconds as the supply cluster knew at its last point,
 * without what was late there. */
static double foreseen(const tap_state *q, double h) {
    return q->known - left_of(q->known, q->known_delay, h) + h * (q->assumed + h / 2 * q->assumed_slope);
}
/* With what it makes up for in that time. */
static double expected(const tap_state *q, double h) {
    return foreseen(q, h) + q->late - left_of(q->late, q->late_delay, h);
}

/* Clusters that take their steps together: k alone, or the supply cluster and those
 * that joined it. */
static int group_size(const nh_circuit *c, int k) {
    return is_supply(k) ? 1 + supply_of(c)[k].joined : 1;
}
static int member(const nh_circuit *c, int k, int i) {
    return i ? members_of(c, k)[i - 1] : k;
}

static void count_steps(nh_circuit *c, int k, nh_time to);

/* The supplies and everybody with them rest until t. */
static double coil_ohms(const nh_circuit *c, int position);

/* What a battery gives while its cluster rests from its last point to t. */
static void drain(nh_circuit *c, int k, nh_time t) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    for (int i = d->elements; nh_design.batteries && i < d->elements + d->element_count; i++) {
        const nh_element_def *e = &nh_design.element[i];
        if (e->kind != NH_BATTERY)
            continue;
        double amps = battery_of(c)[e->slot].amps, more = amps * seconds(cluster_of(c)[k].at, t);
        cluster_of(c)[k].slip += fabs(more) * coil_ohms(c, e->coil + 1);
        x_of(c)[e->coil + 1] += more;
        /* The next step goes on along this line. */
        x1_of(c)[e->coil + 1] = x_of(c)[e->coil + 1] - amps * cluster_of(c)[k].span1;
        x2_of(c)[e->coil + 1] = x1_of(c)[e->coil + 1] - amps * cluster_of(c)[k].span2;
    }
}

/* Reads the currents of batteries from a step over REST_SECONDS, and how long nobody sees
 * that they run down. */
static void plan_nap(nh_circuit *c, int k) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    cluster_state *s = &cluster_of(c)[k];
    s->nap = NH_NEVER;
    for (int i = d->elements; nh_design.batteries && i < d->elements + d->element_count; i++) {
        const nh_element_def *e = &nh_design.element[i];
        if (e->kind != NH_BATTERY)
            continue;
        double amps = (y_of(c)[e->coil + 1] - x_of(c)[e->coil + 1]) / REST_SECONDS;
        battery_of(c)[e->slot].amps = amps;
        double falls = fabs(amps) * coil_ohms(c, e->coil + 1);
        if (falls > NAP_VOLTS / 1e6)
            s->nap = earlier(s->nap, after(s->at, larger(NAP_VOLTS - s->slip, 0) / falls));
    }
}

static void rest_until(nh_circuit *c, int u, nh_time t) {
    for (int i = 0; i < group_size(c, u); i++) {
        count_steps(c, member(c, u, i), t);
        drain(c, member(c, u, i), t);
        cluster_of(c)[member(c, u, i)].at = t;
    }
}

/* While the supply cluster rests and everybody takes what is expected, its last
 * point moves along, so that a change counts from the time at which it happens. */
static void supply_follows(nh_circuit *c, int u, nh_time t) {
    const cluster_state *s = &cluster_of(c)[u];
    if (!s->rest || supply_of(c)[u].calm || t <= s->at)
        return;
    for (int i = first_tap(u); i < past_tap(u); i++) {
        const tap_state *q = &tap_of(c)[i];
        if (q->amps != q->assumed || q->slope != 0 || q->at != s->at)
            return;
    }
    rest_until(c, u, t);
    for (int i = first_tap(u); i < past_tap(u); i++) {
        tap_state *q = &tap_of(c)[i];
        q->owed = left_of(q->owed, q->delay, seconds(q->at, t));
        q->at = t;
    }
}

/* When that part will be as large as the limit. */
static nh_time missing_due(const nh_circuit *c, const tap_state *q) {
    int u = supply_behind(c, q);
    const cluster_state *s = &cluster_of(c)[u];
    double a = q->amps - q->assumed - q->assumed_slope * seconds(s->at, q->at);
    double b = q->slope - q->assumed_slope, now = missing(c, q, q->at), best = 1e30;
    if (fabs(now) >= q->limit)
        return q->at;
    /* After the end of its step the supply cluster asks anew. */
    if (s->end != NH_NEVER) {
        double h = s->end > q->at ? seconds(q->at, s->end) : 0;
        if (fabs(now) + h * (fabs(a) + h / 2 * fabs(b)) < q->limit)
            return NH_NEVER;
    }
    if (b == 0)
        return a == 0 ? NH_NEVER : after(q->at, (q->limit - (a > 0 ? now : -now)) / fabs(a));
    /* now + a h + b/2 h^2 = +-limit */
    for (int sign = -1; sign <= 1; sign += 2) {
        double rest = now - sign * q->limit, inside = a * a - 2 * b * rest;
        if (inside < 0)
            continue;
        double w = -(a + (a < 0 ? -sqrt(inside) : sqrt(inside))), h1 = w / b, h2 = w != 0 ? 2 * rest / w : -1;
        best = h1 > 0 ? smaller(best, h1) : best;
        best = h2 > 0 ? smaller(best, h2) : best;
    }
    return after(q->at, best);
}

/* When a supply cluster at rest has to get up for charge that has flowed since, or
 * will soon. */
static nh_time debt_due(const nh_circuit *c, const tap_state *q) {
    int u = supply_behind(c, q);
    double least = NEGLIGIBLE * q->limit, open = least - fabs(missing(c, q, q->at) - q->owed);
    nh_time beat = cluster_of(c)[u].at + NH_MS, t = q->at;
    if (open > 0) {
        if (fabs(q->owed) <= open)
            return NH_NEVER;
        t = after(q->at, -q->delay * nh_log(1 - open / fabs(q->owed)));
    }
    return beat > t ? beat : t;
}

/* A supply at rest has shown its meters that much, V or A, so near is the same to them. */
static double blur(double x) {
    return UNSEEN * fabs(x) + FAINT;
}

/* When supplies at rest have to look at what a tap draws: as soon as it leaves its
 * window, and a while after it went beyond what their meters have seen. */
static nh_time calm_due(tap_state *q) {
    double a = q->amps, b = q->slope;
    if (a > q->most || a < q->least)
        q->beyond = earlier(q->beyond, q->at);
    else
        q->beyond = b == 0 ? NH_NEVER : after(q->at, ((b > 0 ? q->most : q->least) - a) / b);
    if (a < q->low || a > q->high || q->heap > SOON * q->limit)
        return q->at;
    nh_time leaves = b == 0 ? NH_NEVER : after(q->at, ((b > 0 ? q->high : q->low) - a) / b);
    return q->beyond < NH_NEVER - NOTICED ? earlier(leaves, q->beyond + NOTICED) : leaves;
}

static void set_tap_due(nh_circuit *c, int i) {
    int u = nh_design.tap[i].cluster;
    const cluster_state *s = &cluster_of(c)[u];
    tap_state *q = &tap_of(c)[i];
    nh_time t = NH_NEVER;
    if (!s->stale)
        t = supply_of(c)[u].calm ? calm_due(q)
            : s->rest            ? earlier(missing_due(c, q), debt_due(c, q))
                                 : missing_due(c, q);
    set_due(c, tap_leaf(i), t);
}

/* C that has left a tap at once and has not been replaced since. In the long run that is a
 * current of up to `leak`. */
static double heap_at(const tap_state *q, nh_time t) {
    double left = q->heap - (t > q->heaped ? q->leak * seconds(q->heaped, t) : 0);
    return larger(left, 0);
}

/* A charge leaves a tap at once. */
static void heap_up(tap_state *q, nh_time t, double charge) {
    double left = heap_at(q, t);
    if (left == 0)
        q->empty = t;
    q->heap = left + fabs(charge);
    q->heaped = t;
}

static void tap_to(tap_state *q, nh_time t) {
    if (t <= q->at)
        return;
    q->drawn = drawn(q, t);
    q->amps += q->slope * seconds(q->at, t);
    q->owed = left_of(q->owed, q->delay, seconds(q->at, t));
    q->at = t;
}

/* From time t on `amps` more are drawn from a tap, rising by `slope`. Others may
 * already have reported something later. */
static void draw(nh_circuit *c, int i, nh_time t, double amps, double slope, double charge) {
    int u = nh_design.tap[i].cluster;
    tap_state *q = &tap_of(c)[i];
    supply_follows(c, u, t);
    tap_to(q, t);
    double late = seconds(t, q->at);
    q->drawn += charge + late * (amps + late / 2 * slope);
    double before = q->amps;
    q->amps += amps + late * slope;
    q->slope += slope;
    if (!supply_of(c)[u].calm) {
        q->low = smaller(q->low, smaller(before, q->amps));
        q->high = larger(q->high, larger(before, q->amps));
    }
}

/* Time constant of two charges together. Their current is the sum of the single ones,
 * so that a net without any path, which takes hours, does not hold up the others. */
static double joint_delay(double charge, double delay, double more, double more_delay) {
    if (more == 0 || charge == 0)
        return more == 0 ? delay : more_delay;
    return (fabs(charge) + fabs(more)) / (fabs(charge) / delay + fabs(more) / more_delay);
}

/* A charge that was just announced flows with this time constant. */
static void owe(tap_state *q, double charge, double delay) {
    q->delay = joint_delay(q->owed, larger(q->delay, q->gentle), charge, larger(delay, q->gentle));
    q->owed += charge;
}

/* What should have left the tap by now. It comes from answers that were not quite as
 * expected in a step of h seconds. There it did no harm, but all at once it might. */
static void find_late(tap_state *q, double h) {
    double late = q->drawn - q->owed, slow = larger(h, q->gentle);
    q->late_delay = joint_delay(q->late, larger(q->late_delay, q->gentle), late - q->late, slow);
    q->late = late;
}

/* What was announced for the time between two moments. */
static double told(const piece_state *q, nh_time from, nh_time to) {
    double a = seconds(q->at, from), b = seconds(q->at, to);
    return (b - a) * (q->amps + q->slope / 2 * (a + b)) + (from == q->at ? q->lump : 0);
}

/* A cluster announces the current it takes from the tap behind its copy at p, and
 * a charge that decays with the time constant `delay`. While the supplies rest that counts as
 * gone, since together with all others it stays below SOON of what may be missing. */
static void tell(nh_circuit *c, int p, nh_time t, double amps, double slope, double lump, double delay) {
    int u = nh_design.tap[nh_design.tap_of[p]].cluster;
    piece_state *q = &piece_of(c)[p];
    int i = nh_design.tap_of[p];
    tap_state *r = &tap_of(c)[i];
    double more = amps - (q->amps + q->slope * seconds(q->at, t));
    if (more != 0 || slope != q->slope || lump != 0)
        draw(c, i, t, more, slope - q->slope, lump);
    if (lump != 0) {
        if (supply_of(c)[u].calm)
            heap_up(r, t, lump);
        else
            owe(r, lump, delay);
    }
    r->kicks += fabs(more) * 1e-6 + fabs(lump) > r->limit * 1e-3;
    set_tap_due(c, i);
    /* What really was taken may be so much more than was told that the supplies should have known
     * earlier. They hear of it now. */
    if (due_at(c, tap_leaf(i)) < t)
        set_due(c, tap_leaf(i), t);
    q->at = t;
    q->amps = amps;
    q->slope = slope;
    q->lump = lump;
    q->owes = supply_of(c)[u].calm ? 0 : supply_of(c)[u].rests;
}

/* Whether that charge still counts as being on its way. */
static bool owes(const nh_circuit *c, const piece_state *q) {
    int u = nh_design.tap[nh_design.tap_of[q - piece_of(c)]].cluster;
    return q->lump != 0 && q->owes == supply_of(c)[u].rests;
}

/* What is on its way when the supplies come to rest counts as gone from then on, if that is little
 * enough. */
static bool forget_debts(nh_circuit *c, int u, nh_time t) {
    for (int i = first_tap(u); i < past_tap(u); i++) {
        const tap_state *q = &tap_of(c)[i];
        if (heap_at(q, t) + fabs(q->owed) > SOON / 2 * q->limit)
            return false;
    }
    supply_of(c)[u].rests++;
    for (int i = first_tap(u); i < past_tap(u); i++) {
        tap_state *q = &tap_of(c)[i];
        if (q->owed != 0)
            heap_up(q, t, q->owed);
        q->owed = 0;
    }
    return true;
}

/* Each unit balances its own currents, but units with paces of their own could lose the balance between them. Where a
 * net with so much to ground, F, would move by so many volts at what is made up for afterwards, nothing that follows is
 * right. In sound circuits that was up to 90 mV, behind a diode that a load of amperes hangs on, and mostly a few.
 * A unit that slept long is another matter: supplies at rest are known to a millivolt, and that times a few siemens
 * and a tenth of a second is much charge, but a small current, A. */
#define BALANCED_FARADS 1e-6
#define UNBALANCED_VOLTS 0.3
#define UNBALANCED_AMPS 1e-3

static void check_balance(nh_circuit *c, int tap, nh_time from, nh_time to, double wrong) {
    double h = seconds(from, to), farads = tap_of(c)[tap].farads, holds = farads + tap_of(c)[tap].siemens * h;
    if (farads < BALANCED_FARADS || fabs(wrong) <= larger(UNBALANCED_VOLTS * holds, UNBALANCED_AMPS * h))
        return;
    int net = nh_design.net_of[nh_design.tap[tap].at];
    fail(c,
         "the currents at %s do not add up: %.3g uC between %.9g s and %.9g s are not accounted for, which is %.3g V "
         "there. This is a mistake of the simulation and none of the device",
         net < 0 ? "a node inside of a part" : nh_design.net[net].name, fabs(wrong) * 1e6, seconds(0, from),
         seconds(0, to), fabs(wrong) / holds);
}

/* A cluster has taken so much more than it told between two moments. The supplies make up for it in the step in which
 * they hear of it, and somebody whose step ends there takes that current for the one that flows. Where it would bring
 * the net out of balance within a tenth of the time in which the charge gathered, what is older than the last point of
 * the supplies is late too, as if it had flowed since then: 0.8 uC that somebody was off by in 168 us were 14 A for the
 * 56 ns of a step, and who looked at the end of it saw half a volt. The rest is paid at once. */
static void make_up_for(nh_circuit *c, int tap, nh_time from, nh_time to, double charge) {
    const cluster_state *s = &cluster_of(c)[nh_design.tap[tap].cluster];
    tap_state *q = &tap_of(c)[tap];
    if (charge == 0 || s->rest || s->stale || from >= s->at)
        return;
    double all = seconds(from, to), step = to > s->at ? seconds(s->at, to) : s->span1;
    double old = charge * seconds(from, earlier(s->at, to)) / all;
    if (fabs(old) * all / 10 <= UNBALANCED_VOLTS * larger(q->farads, BALANCED_FARADS) * step)
        return;
    q->late_delay = joint_delay(q->late, larger(q->late_delay, q->gentle), old, larger(all, q->gentle));
    q->late += old;
}

/* What really was taken up to t replaces what was announced. The cluster is about to
 * tell what comes next, and then it shows when that matters. */
static void settle_rail(nh_circuit *c, int p, nh_time from, nh_time to, double charge) {
    piece_state *q = &piece_of(c)[p];
    tap_state *r = &tap_of(c)[nh_design.tap_of[p]];
    double wrong = charge - told(q, from, to);
    check_balance(c, nh_design.tap_of[p], from, to, wrong);
    r->drawn += wrong;
    if (owes(c, q))
        r->owed += wrong; /* what has not flowed yet is not coming any more */
    else
        make_up_for(c, nh_design.tap_of[p], from, to, wrong);
    q->amps += q->slope * seconds(q->at, to);
    q->at = to;
    q->lump = 0;
}

/* The same for a cluster in closed form of whose swing `left` C have not flowed yet. */
static void settle_decline(nh_circuit *c, int p, nh_time from, nh_time to, double left) {
    piece_state *q = &piece_of(c)[p];
    if (q->lump != q->swing) {
        settle_rail(c, p, from, to, q->steady * seconds(from, to) + (q->swing - left));
        return;
    }
    if (left != 0) {
        tap_state *r = &tap_of(c)[nh_design.tap_of[p]];
        r->drawn -= left;
        r->owed -= owes(c, q) ? left : 0; /* it is not coming any more */
    }
    q->at = to;
    q->lump = 0;
}

/* ---------------------------------------------------------------- watches */

/* Levels of a watch while the nodes of its cluster have the values v. */
static void levels(const nh_circuit *c, int w, const double *v, nh_time t, double *up, double *down) {
    const nh_watch_def *d = &nh_design.watch[w];
    double low = v[d->ground], supply = v[d->supply] - low;
    if (d->kind == NH_ENABLE) {
        double volts = param_at(c, nh_design.element[d->index].param + 6, t);
        volts = volts > 0 ? volts : NH_IQ_VOLTS;
        *up = low + volts;
        *down = low + 0.9 * volts;
        return;
    }
    if (d->up_ratio != 0 && supply < DEAD_VOLTS) {
        *up = *down = ALWAYS;
        return;
    }
    *up = low + d->up_ratio * supply + d->up_volts;
    *down = smaller(*up - (d->kind == NH_CELL ? LEAST_WAY : 0), low + d->down_ratio * supply + d->down_volts);
}

static bool switches(const watch_state *q, double v, double up, double down) {
    return q->high ? v <= down && v < up : v >= up;
}

/* When a watch of a net in closed form is going to switch, which is at v at time t. */
static nh_time cross_closed(const nh_circuit *c, int k, int w, nh_time t, double v) {
    const cluster_state *s = &cluster_of(c)[k];
    const level_state *q = &level_of(c)[s->form * nh_design.watches + w];
    const watch_state *now = &watch_of(c)[w];
    if (switches(now, v, q->up, q->down))
        return t;
    if (now->high ? q->way >= 0 : q->way <= 0)
        return NH_NEVER;
    nh_time cross = later_by(s->at, q->wait);
    return cross > t ? cross : t;
}

/* Where the net at position p of a cluster with modes is going until the next turn, V. */
static double heading_of(const nh_circuit *c, int k, int p) {
    const modal_state *m = modal_now(c, k);
    return m->turn == NH_NEVER ? m->goal[p - nh_design.cluster[k].at] : value_at(c, k, p, m->turn);
}

/* The same for a cluster with modes. */
static nh_time cross_modes(const nh_circuit *c, int k, int w, nh_time t) {
    const cluster_state *s = &cluster_of(c)[k];
    const watch_state *q = &watch_of(c)[w];
    int at = nh_design.watch[w].at;
    if (switches(q, value_at(c, k, at, t), q->up, q->down))
        return t;
    if (!switches(q, heading_of(c, k, at), q->up, q->down))
        return NH_NEVER;
    const modal_state *m = modal_now(c, k);
    double wait = reach_level(s, m, at - nh_design.cluster[k].at, q->high ? q->down : q->up, seconds(s->at, t));
    nh_time cross = earlier(after(s->at, wait), m->turn == NH_NEVER ? s->arrives : m->turn);
    return cross > t ? cross : t;
}

/* The same for a cluster that is solved in steps, whose nodes have the values x at
 * its last point and y at the end of its step. The levels move with the supply. */
static nh_time cross_step(const nh_circuit *c, int k, int w, const double *x, const double *y, nh_time t) {
    const cluster_state *s = &cluster_of(c)[k];
    const watch_state *q = &watch_of(c)[w];
    int at = nh_design.watch[w].at;
    double up, down;
    levels(c, w, x, t, &up, &down);
    if (s->end == NH_NEVER)
        return switches(q, x[at], up, down) ? t : NH_NEVER;
    double h = seconds(s->at, s->end), curve = bow(c, s, at, h), sign = q->high ? -1 : 1;
    double first = sign * (x[at] - (q->high ? down : up)), last = sign * (y[at] - (q->high ? q->down : q->up));
    if (larger(first, last) + fabs(curve) * (h * h / 4) < 0)
        return NH_NEVER;
    curve *= sign;
    double wait = first_rise(first, (last - first) / h - h * curve, curve, seconds(s->at, t), h);
    return wait < 0 ? NH_NEVER : earlier(after(s->at, wait), s->end);
}

/* The supply of this part is there, but it has been away a moment ago. */
static bool is_pausing(const nh_circuit *c, int w) {
    const nh_watch_def *d = &nh_design.watch[w];
    return d->kind == NH_POWERED && watch_of(c)[w].high && !part_of(c)[d->index].on;
}

/* When this pin has moved as far as its part wants to hear of, or NH_NEVER. Until the next point of its cluster or
 * corner of its way a net goes one way only, or nearly. */
static nh_time strays_at(nh_circuit *c, int k, int pin, nh_time t) {
    const cluster_state *s = &cluster_of(c)[k];
    pin_state *q = &pin_of(c)[pin];
    int p = nh_design.net[nh_design.pin[pin].net].at;
    double v = value_at(c, k, p, t);
    if (isnan(q->from))
        q->from = v;
    if (fabs(v - q->from) >= q->by)
        return t;
    nh_time high = s->closed || s->several ? earlier(s->arrives, earlier(s->bend, s->piece)) : s->end, low = t;
    if (high == NH_NEVER || high <= t || fabs(value_at(c, k, p, high) - q->from) < q->by)
        return NH_NEVER;
    while (high - low > NEARLY) {
        nh_time half = low + (high - low) / 2;
        if (fabs(value_at(c, k, p, half) - q->from) < q->by)
            low = half;
        else
            high = half;
    }
    return high;
}

static nh_time aim_eyes(nh_circuit *c, int k, nh_time t) {
    nh_time first = NH_NEVER;
    for (int i = 0; i < c->eyes; i++) {
        int pin = eyed_of(c)[i];
        if (nh_design.net[nh_design.pin[pin].net].cluster == k)
            first = earlier(first, strays_at(c, k, pin, t));
    }
    return first;
}

/* Finds out when the watches of a cluster are going to switch, from time t on, and when
 * parts have paused long enough. Returns the first of these moments. */
static nh_time aim(nh_circuit *c, int k, nh_time t) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    const cluster_state *s = &cluster_of(c)[k];
    const double *x = x_of(c), *y = s->closed || s->end == NH_NEVER ? x : y_of(c);
    double v = s->closed && !s->several && t > s->at ? value_at(c, k, d->at, t) : x[d->at];
    nh_time first = NH_NEVER;
    for (int i = d->watches; i < d->watches + d->watch_count; i++) {
        watch_state *q = &watch_of(c)[i];
        nh_time cross = NH_NEVER;
        if (is_active(c, i)) {
            if (s->several) {
                levels(c, i, x, t, &q->up, &q->down);
                cross = cross_modes(c, k, i, t);
            } else if (s->closed) {
                const level_state *l = &level_of(c)[s->form * nh_design.watches + i];
                q->up = l->up;
                q->down = l->down;
                cross = cross_closed(c, k, i, t, v);
            } else {
                levels(c, i, y, t, &q->up, &q->down);
                cross = cross_step(c, k, i, x, y, t);
            }
            if (is_pausing(c, i))
                cross = earlier(cross, part_of(c)[nh_design.watch[i].index].ready);
        }
        cross_of(c)[i] = cross;
        first = earlier(first, cross);
    }
    return s->eyed ? earlier(first, aim_eyes(c, k, t)) : first;
}

/* The same for a net in closed form that is about to set out from its last point, and with nothing
 * but cells to watch it. */
static nh_time aim_cells(nh_circuit *c, int k) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    const cluster_state *s = &cluster_of(c)[k];
    const level_state *l = &level_of(c)[s->form * nh_design.watches + d->watches];
    const part_state *part = part_of(c);
    watch_state *q = &watch_of(c)[d->watches];
    nh_time *cross = cross_of(c) + d->watches, at = s->at, first = NH_NEVER;
    double v = x_of(c)[d->at];
    for (int i = 0; i < d->watch_count; i++, l++, q++) {
        nh_time t = NH_NEVER;
        if (part[nh_design.pin[nh_design.watch[d->watches + i].index].part].on) {
            double up = q->up = l->up, down = q->down = l->down;
            if (switches(q, v, up, down))
                t = at;
            else if (q->high ? l->way < 0 : l->way > 0)
                t = later_by(at, l->wait);
        }
        cross[i] = t;
        first = earlier(first, t);
    }
    return first;
}

/* The halves of a pin's protection that start or stop to conduct when its net comes
 * close to v. */
static int bends_at(const nh_circuit *c, int pin, double v) {
    const nh_pin_def *d = &nh_design.pin[pin];
    int now = pin_of(c)[pin].guard;
    double under = corner_of(d, BELOW, x_of(c)) - v, over = v - corner_of(d, ABOVE, x_of(c));
    return ((now & BELOW ? under < 0 : under > 0) ? BELOW : 0) | ((now & ABOVE ? over < 0 : over > 0) ? ABOVE : 0);
}

/* When the protection of a pin starts or stops to conduct in closed form. With
 * `now` those whose time that is do it. */
static nh_time find_bend(nh_circuit *c, int k, nh_time now) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    const cluster_state *s = &cluster_of(c)[k];
    nh_time first = NH_NEVER;
    for (int i = d->pins; i < d->pins + d->guarded; i++) {
        int pin = nh_design.cluster_pins[i], at = nh_design.pin[pin].at;
        int bends = bends_at(c, pin, s->several ? heading_of(c, k, at) : s->goal);
        for (int half = BELOW; half <= ABOVE; half++) {
            if (!(bends & half))
                continue;
            double corner = corner_of(&nh_design.pin[pin], half, x_of(c));
            nh_time t = after(s->at, reach(c, k, at, corner, corner));
            if (t <= s->at)
                t = s->at + 1;
            if (t == now)
                set_guard(c, pin, pin_of(c)[pin].guard ^ half);
            first = earlier(first, t);
        }
    }
    return first;
}

/* One end of a diode in a cluster with modes is ground. This is the position of the other, */
static inline int net_of_diode(const nh_element_def *e) {
    return e->at[0] + e->at[1];
}
/* and this the voltage over it when that net is at v, or the other way round. */
static inline double over_diode(const nh_element_def *e, double v) {
    return e->at[0] ? v : -v;
}

static bool all_block(const nh_circuit *c, int k) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    for (int i = d->elements; i < d->elements + d->element_count; i++) {
        const nh_element_def *e = &nh_design.element[i];
        const nh_diode *q = (const nh_diode *)(card_of(c) + e->card);
        if (e->kind != NH_DIODE)
            continue;
        double v = over_diode(e, x_of(c)[net_of_diode(e)]);
        if (v < q->least + AWAKE || v > q->most - AWAKE)
            return false;
    }
    return true;
}

/* When the first diode of a cluster with modes no longer blocks. */
static nh_time find_waking(const nh_circuit *c, int k) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    const cluster_state *s = &cluster_of(c)[k];
    nh_time first = NH_NEVER;
    for (int i = d->elements; i < d->elements + d->element_count; i++) {
        const nh_element_def *e = &nh_design.element[i];
        const nh_diode *q = (const nh_diode *)(card_of(c) + e->card);
        if (e->kind != NH_DIODE)
            continue;
        double v = over_diode(e, heading_of(c, k, net_of_diode(e)));
        if (v >= q->least && v <= q->most)
            continue;
        double level = over_diode(e, v < q->least ? q->least : q->most);
        nh_time t = after(s->at, reach(c, k, net_of_diode(e), level, level));
        first = earlier(first, t > s->at ? t : s->at + 1);
    }
    return first;
}

static void set_cluster_due(nh_circuit *c, int k, nh_time crossing) {
    const cluster_state *s = &cluster_of(c)[k];
    nh_time t = earlier(crossing, s->end);
    set_due(c, cluster_leaf(k), s->closed ? earlier(t, earlier(s->bend, s->piece)) : t);
}

/* ------------------------------------------------------------- closed form */

/* Something with a straight characteristic between a net and a fixed voltage. */
typedef struct branch {
    double siemens, farads;
    double volts;                  /* of the far end */
    double drop;                   /* part of these that turns into heat */
    double counts;                 /* -1 when `amps` counts what leaves the net, else 1 */
    int amps, heat, across, stage; /* meters, or -1 */
    int to;                        /* position of the far end */
} branch;

/* Everything on the net of a cluster in closed form. */
static int branches(nh_circuit *c, int k, branch *out) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    const double *x = x_of(c);
    int n = 0;
    for (int i = d->elements; i < d->elements + d->element_count; i++) {
        const nh_element_def *e = &nh_design.element[i];
        bool first = e->at[0] == d->at;
        int far = first ? e->at[1] : e->at[0];
        double value = card_of(c)[e->card];
        bool store = e->kind == NH_CAPACITOR;
        /* An element is measured from its first node to its second, or backwards, a part with a
         * supply pin where current enters it, which is the far end. */
        bool leaves = first != e->backwards && e->amps >= 0 && nh_design.meter[e->amps].kind == NH_THROUGH;
        out[n++] = (branch){.siemens = store ? 0 : value,
                            .farads = store ? value : 0,
                            .volts = x[far],
                            .counts = leaves ? -1 : 1,
                            .amps = e->amps,
                            .heat = store ? -1 : e->heat,
                            .across = e->volts,
                            .stage = -1,
                            .to = far};
    }
    const path *w = paths_of(c, k);
    for (int i = 0; i < cluster_of(c)[k].paths; i++, w++)
        out[n++] = (branch){.siemens = w->g,
                            .volts = x[w->to] + w->volts,
                            .drop = w->guard >= 0 ? w->volts : 0,
                            .counts = 1,
                            .amps = w->amps,
                            .heat = w->heat,
                            .across = -1,
                            .stage = w->stage,
                            .to = w->to};
    return n;
}

/* A time constant like that of the low-pass, or twice as long, would leave nothing
 * to divide by. */
static double unlike(double tau) {
    for (int i = 1; i <= 2; i++)
        if (fabs(tau - i * LAG) < 1e-6 * LAG)
            tau = i * LAG + 1e-6 * LAG;
    return tau;
}

/* The low-pass of a current that dies away from 1 A turns at so many A. */
static double highest_lagged(double tau) {
    double x = tau * (1 / LAG);
    return nh_exp(nh_log(x) / (1 - x));
}

/* Between which voltages above the goal n currents keep their direction. */
static void find_turns(form_state *f, int n, const double *p0, const double *p1) {
    f->below = -ALWAYS;
    f->above = ALWAYS;
    f->sided = false;
    for (int i = 0; i < n; i++) {
        if (p1[i] == 0)
            continue;
        double zero = -p0[i] / p1[i];
        f->sided |= zero == 0;
        f->below = zero < 0 ? larger(f->below, zero) : f->below;
        f->above = zero > 0 ? smaller(f->above, zero) : f->above;
    }
}

/* The gauges that a net adds to in one of its forms, in the order of its meters. */
static void list_gains(nh_circuit *c, int k, int form) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    form_state *f = &form_of(c)[FORMS * k + form];
    gain_state *g = gains_of(c, k, form);
    f->gains = 0;
    for (int m = d->meters; m < d->meters + d->summed; m++) {
        double p0 = row_of(shape0_of(c), form)[m];
        int gauge = nh_design.meter[m].gauge;
        if (gauge < 0 || (p0 == 0 && row_of(shape1_of(c), form)[m] == 0 && row_of(shape2_of(c), form)[m] == 0))
            continue;
        g[f->gains++] = (gain_state){.gauge = gauge, .meter = m, .steady = exactly(p0)};
    }
}

/* Works out what a net does while its pins and supplies are as they are now. */
static void shape_form(nh_circuit *c, int k, int form) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    form_state *f = &form_of(c)[FORMS * k + form];
    double *p0 = row_of(shape0_of(c), form), *p1 = row_of(shape1_of(c), form), *p2 = row_of(shape2_of(c), form);
    rail_state *rail = rail_of(c) + form * nh_design.positions;
    branch b[d->element_count + PATHS * d->pin_count + 1];
    int n = branches(c, k, b);
    double siemens = leak_of(c)[d->at], farads = farads_of(c)[d->at], amps = 0;
    for (int i = 0; i < n; i++) {
        siemens += b[i].siemens;
        farads += b[i].farads;
        amps += b[i].siemens * b[i].volts;
    }
    f->goal = amps / siemens;
    f->tau = unlike(farads / siemens);
    f->per_tau = 1 / f->tau;
    f->lag1 = f->tau / (f->tau - LAG);
    f->lag2 = f->tau / (f->tau - 2 * LAG);
    f->top1 = highest_lagged(f->tau);
    f->top2 = highest_lagged(f->tau / 2);
    for (int m = d->meters; m < d->meters + d->meter_count; m++)
        p0[m] = p1[m] = p2[m] = 0;
    for (int p = d->at + 1; p < d->at + 1 + d->rails; p++)
        rail[p] = (rail_state){.volts = x_of(c)[p]};
    for (int i = 0; i < n; i++) {
        /* What flows into the net is i0 + i1 u, driven by w - u. */
        double w = b[i].volts - f->goal, g = b[i].siemens, i0 = g * w, i1 = b[i].farads * f->per_tau - g;
        int m = b[i].amps;
        if (m >= 0) {
            p0[m] += i0 * b[i].counts;
            p1[m] += i1 * b[i].counts;
        }
        if ((m = b[i].heat) >= 0) {
            p0[m] += i0 * (w - b[i].drop);
            p1[m] += i1 * (w - b[i].drop) - i0;
            p2[m] -= i1;
        }
        if ((m = b[i].across) >= 0) {
            p0[m] += w;
            p1[m] -= 1;
        }
        if ((m = b[i].stage) >= 0) {
            p0[m] += i0;
            p1[m] += i1;
        }
        if (b[i].to == 0)
            continue;
        rail[b[i].to].steady += i0;
        rail[b[i].to].swing += i1;
        rail[b[i].to].at_once += g;
    }
    for (int p = d->at + 1; p < d->at + 1 + d->rails; p++)
        rail[p].later = rail[p].at_once * (1 - rail[p].at_once / siemens);
    f->clean = true;
    for (int i = d->watches; i < d->watches + d->watch_count; i++) {
        level_state *q = &level_of(c)[form * nh_design.watches + i];
        levels(c, i, x_of(c), cluster_of(c)[k].at, &q->up, &q->down);
        q->way = f->goal >= q->up ? 1 : f->goal <= q->down ? -1 : 0;
        q->log_left = q->way == 0 ? 0 : nh_log(q->way > 0 ? f->goal - q->up : q->down - f->goal);
        f->clean &= q->way != 0;
    }
    f->bends = f->plain = false;
    for (int i = d->pins; i < d->pins + d->guarded; i++)
        f->bends |= bends_at(c, nh_design.cluster_pins[i], f->goal) != 0;
    find_turns(f, d->magnitudes, p0 + d->meters, p1 + d->meters);
    list_gains(c, k, form);
    f->fresh = true;
    f->start = NAN;
}

/* Finds the voltages between which no protection of a net has to start. */
static void find_calm(nh_circuit *c, int k) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    cluster_state *s = &cluster_of(c)[k];
    const double *x = x_of(c);
    s->lowest = -ALWAYS;
    s->highest = ALWAYS;
    for (int i = d->pins; i < d->pins + d->guarded; i++) {
        const nh_pin_def *q = &nh_design.pin[nh_design.cluster_pins[i]];
        s->lowest = larger(s->lowest, corner_of(q, BELOW, x));
        s->highest = smaller(s->highest, corner_of(q, ABOVE, x));
    }
    s->fenced = true;
}

/* Brings the meters of a net up to date with what it did in one of its forms. */
static void settle_form(nh_circuit *c, int k, int form) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    form_state *f = &form_of(c)[FORMS * k + form];
    if (f->least > f->most)
        return;
    const double *restrict p0 = row_of(shape0_of(c), form), *restrict p1 = row_of(shape1_of(c), form);
    const double *restrict p2 = row_of(shape2_of(c), form);
    double *restrict ever = ever_of(c), *restrict peak = peak_of(c), h = f->spent, once = f->once, twice = f->twice;
    int first = d->meters + d->magnitudes, volts = d->meters + d->summed, draws = d->meters + d->meter_count - d->rails;
    IN_PAIRS
    for (int m = d->meters; m < first; m++)
        ever[m] += fabs(p0[m] * h + p1[m] * once);
    IN_PAIRS
    for (int m = first; m < volts; m++)
        ever[m] += p0[m] * h + p1[m] * once + p2[m] * twice;
    for (int m = volts; m < draws; m++)
        peak[m] = larger(peak[m], larger(fabs(p0[m] + p1[m] * f->least), fabs(p0[m] + p1[m] * f->most)));
    net_state *n = &net_of(c)[nh_design.net_of[d->at]];
    n->min = smaller(n->min, f->goal + f->least);
    n->max = larger(n->max, f->goal + f->most);
    n->held_min = smaller(n->held_min, f->goal + f->least);
    n->held_max = larger(n->held_max, f->goal + f->most);
    n->integral += f->goal * h + once;
    const rail_state *rail = rail_of(c) + form * nh_design.positions;
    for (int p = d->at + 1; p < d->at + 1 + d->rails; p++)
        over_of(c)[p] = larger(over_of(c)[p], f->goal + f->most - rail[p].volts);
    f->spent = f->once = f->twice = 0;
    f->least = ALWAYS;
    f->most = -ALWAYS;
}

/* Something in a cluster has changed for good. */
static void drop_forms(nh_circuit *c, int k) {
    cluster_state *s = &cluster_of(c)[k];
    for (int form = 0; form < s->forms; form++)
        settle_form(c, k, form);
    s->forms = 0;
    s->fenced = false;
    if (nh_design.cluster[k].states)
        modal_now(c, k)->formed = false;
}

/* The supplies of a net have moved. */
static void spoil_forms(nh_circuit *c, int k) {
    cluster_state *s = &cluster_of(c)[k];
    for (int form = 0; form < s->forms; form++)
        form_of(c)[FORMS * k + form].fresh = false;
    s->fenced = false;
}

/* Whether the pins of a net are wired in the same way. The sum of a few says it all. */
static bool is_same_wiring(const nh_cluster_def *d, const uint8_t *a, const uint8_t *b) {
    return d->pin_count <= WIRED || memcmp(a, b, (size_t)d->pin_count) == 0;
}

/* The form of a net with its pins as they are, if it is kept, or cluster_state.forms. */
static int find_form(const nh_circuit *c, int k) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    const cluster_state *s = &cluster_of(c)[k];
    const form_state *f = &form_of(c)[FORMS * k];
    const uint8_t *now = wiring_of(c) + d->pins;
    int form = 0;
    while (form < s->forms &&
           !(f[form].wiring == s->wiring && is_same_wiring(d, now, now + (form + 1) * nh_design.pins)))
        form++;
    return form;
}

/* Works out the form that find_form() has found, or a new one in the place of the oldest. */
static int renew_form(nh_circuit *c, int k, int form) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    cluster_state *s = &cluster_of(c)[k];
    form_state *f = &form_of(c)[FORMS * k];
    if (form == s->forms && form == FORMS) {
        form = s->oldest;
        s->oldest = (form + 1) % FORMS;
    }
    if (form < s->forms)
        settle_form(c, k, form);
    else
        s->forms++;
    f[form].wiring = s->wiring;
    f[form].least = ALWAYS;
    f[form].most = -ALWAYS;
    for (int i = d->pins; i < d->pins + d->pin_count; i++)
        wiring_of(c)[(form + 1) * nh_design.pins + i] = wiring_of(c)[i];
    shape_form(c, k, form);
    return form;
}

/* Announces an exponential current. A small charge is owed; a large one is told in
 * pieces that are right at their ends. */
static void tell_decline(nh_circuit *c, int k, int p, const rail_state *r) {
    cluster_state *s = &cluster_of(c)[k];
    piece_state *q = &piece_of(c)[p];
    double swing = r->swing * s->off, rest = swing * s->tau, limit = tap_of(c)[nh_design.tap_of[p]].limit;
    if (fabs(rest) <= limit / 8) {
        tell(c, p, s->at, r->steady, 0, rest, s->tau);
    } else {
        nh_time end = after(s->at, s->tau / 2);
        double h = seconds(s->at, end), charge = r->steady * h + rest * (1 - decay(h * s->per_tau));
        /* What is over sooner than time can tell counts with its mean. */
        double first = h < s->tau ? r->steady + swing : charge / h;
        tell(c, p, s->at, first, 2 * (charge - first * h) / (h * h), 0, 0);
        s->piece = earlier(s->piece, end);
    }
    q->steady = r->steady;
    q->swing = rest;
    q->at_once = r->at_once;
    q->later = r->later;
    q->delay = s->tau;
    q->until = ALWAYS;
}

/* The current through protection and where it is heading. */
static void watch_guards(nh_circuit *c, int k) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    cluster_state *s = &cluster_of(c)[k];
    const path *w = paths_of(c, k);
    s->clamped = false;
    for (int i = d->pins; i < d->pins + d->guarded; i++) {
        pin_state *p = &pin_of(c)[nh_design.cluster_pins[i]];
        p->clamp = p->clamp_next = 0;
    }
    for (int i = 0; i < s->paths; i++, w++) {
        if (w->guard < 0)
            continue;
        double u = x_of(c)[w->to] + w->volts - s->goal;
        pin_of(c)[w->guard].clamp += w->forward * w->g * (u - s->off);
        pin_of(c)[w->guard].clamp_next += w->forward * w->g * u;
        s->clamped = true;
    }
}

/* What the low-pass keeps of the input of a net while it forgets where it came from. */
static void find_kept(const form_state *f, gain_state *g) {
    double sum = g->in1 + g->in2, sign = sum < 0 ? -1 : 1, kept = -(g->fast1 + g->fast2);
    g->pure = sign * g->in1 >= 0 && sign * (g->in1 + 2 * g->in2) >= -1e-9 * fabs(sum);
    g->up = g->down = g->beyond = 0;
    if (f->tau >= LAG) {
        g->beyond = larger(g->rise, g->drop);
    } else if (g->pure) {
        g->up = larger(kept, 0);
        g->down = larger(-kept, 0);
    } else {
        g->up = -(smaller(g->fast1, 0) + smaller(g->fast2, 0));
        g->down = larger(g->fast1, 0) + larger(g->fast2, 0);
    }
}

/* What several currents or powers do when their net starts `off` V above the goal of its
 * present form, and when its watches switch. A bus starts from there again and again. */
static void restart(nh_circuit *c, int k, double off) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    int form = cluster_of(c)[k].form;
    form_state *f = form_now(c, k);
    double more = off / f->start - 1;
    if (fabs(more) < 1e-4)
        f->log_start += more * (1 - more * (1. / 2 - more / 3));
    else
        f->log_start = nh_log(fabs(off));
    f->start = off;
    f->stamp = ++c->stamps;
    f->takes = fabs(off) > d->still ? after(0, f->tau * (f->log_start - log_still(d))) : 0;
    f->all_once = off * f->tau;
    f->all_twice = off * off * (f->tau / 2);
    f->sweep = NOT_SEEN;
    f->plain = false;
    gain_state *g = gains_of(c, k, form);
    for (int i = 0; i < f->gains; i++, g++) {
        double in1 = row_of(shape1_of(c), form)[g->meter] * off, in2 = row_of(shape2_of(c), form)[g->meter] * off * off;
        if ((in1 + in2) * (g->in1 + g->in2) > 0) {
            g->change += fabs(in1 - g->in1) * f->top1 + fabs(in2 - g->in2) * f->top2;
        } else {
            g->from = in1 + in2 < 0 ? ALWAYS : -ALWAYS;
            g->height = 0;
        }
        g->in1 = in1;
        g->in2 = in2;
        g->fast1 = in1 * f->lag1;
        g->fast2 = in2 * f->lag2;
        g->rise = most_of(f, in1, in2);
        g->drop = most_of(f, -in1, -in2);
        g->stir = fabs(g->fast1) + fabs(g->fast2);
        find_kept(f, g);
    }
    double v = f->goal + off;
    for (int i = d->watches; i < d->watches + d->watch_count; i++) {
        level_state *q = &level_of(c)[form * nh_design.watches + i];
        bool there = q->way > 0 ? v >= q->up : v <= q->down && v < q->up;
        q->wait = q->way == 0 || there ? 0 : earlier(f->takes, after(0, f->tau * (f->log_start - q->log_left)));
    }
}

/* Works out how the gauges change when a net goes from form `was`, or from nowhere when that is
 * -1, to its present form. */
static void list_shifts(nh_circuit *c, int k, int was) {
    form_state *f = form_now(c, k);
    const form_state *f0 = &form_of(c)[FORMS * k + (was < 0 ? 0 : was)];
    const gain_state *g = gains_of(c, k, cluster_of(c)[k].form), *old = gains_of(c, k, was < 0 ? 0 : was);
    shift_state *list = shifts_of(c, k, cluster_of(c)[k].form);
    int n = 0, olds = was < 0 ? 0 : f0->gains;
    for (int i = 0, j = 0; i < f->gains || j < olds;) {
        bool goes = j < olds && (i == f->gains || old[j].meter <= g[i].meter);
        bool comes = i < f->gains && !(goes && old[j].meter < g[i].meter);
        const gain_state *any = goes ? &old[j] : &g[i];
        shift_state e = {.gauge = any->gauge, .meter = any->meter, .own = -1};
        if (goes) {
            e.steady = -old[j].steady;
            e.slow = old[j].steady;
            e.left1 = old[j].fast1;
            e.left2 = old[j].fast2;
            j++;
        }
        if (comes) {
            e.own = i;
            e.fast = g[i].fast1 + g[i].fast2;
            e.steady += g[i].steady;
            e.slow -= g[i].steady + e.fast;
            e.up = g[i].up;
            e.down = g[i].down;
            e.beyond = g[i].beyond;
            e.stir = g[i].stir;
            i++;
        }
        list[n++] = e;
    }
    f->shifts = n;
    f->was = was;
    f->listed = f->stamp;
    f->was_listed = was < 0 ? 0 : f0->stamp;
}

/* From its last point on a net shows its gauges what its form says, and what it showed in form
 * `was`, or not at all, fades away. The sums go on from where they are: what the low-pass has of
 * the old input it has too much of the new one. */
static void show_form(nh_circuit *c, int k, int was) {
    cluster_state *s = &cluster_of(c)[k];
    const form_state *f = form_now(c, k);
    if (f->was != was || f->listed != f->stamp || f->was_listed != (was < 0 ? 0 : form_of(c)[FORMS * k + was].stamp))
        list_shifts(c, k, was);
    gain_state *own = gains_of(c, k, s->form);
    const shift_state *e = shifts_of(c, k, s->form);
    double left = s->left;
    for (const shift_state *end = e + f->shifts; e < end; e++) {
        gauge_state *q = open_gauge(c, e->gauge);
        q->steady += e->steady;
        q->slow += (e->slow + (e->left1 + e->left2 * left) * left) * c->per_fade;
        set_stir(q, e->meter, e->stir, s->arrives);
        double others = q->more_until > c->clock ? q->more : 0;
        weigh_gauge(c, e->gauge, e->fast, e->up, e->down, others + e->beyond, f, e->own < 0 ? 0 : own + e->own);
    }
    s->shown = true;
}

/* A net shows its gauges nothing any more from its last point on. */
static void hide_form(nh_circuit *c, int k) {
    cluster_state *s = &cluster_of(c)[k];
    const gain_state *g = gains_of(c, k, s->form);
    if (!s->shown)
        return;
    set_clock(c, s->at);
    s->shown = false;
    s->arrives = 0;
    for (int i = 0; i < form_now(c, k)->gains; i++, g++) {
        gauge_state *q = open_gauge(c, g->gauge);
        q->steady -= g->steady;
        q->slow += (g->steady + (g->fast1 + g->fast2 * s->left) * s->left) * c->per_fade;
        set_stir(q, g->meter, 0, 0);
        close_gauge(c, g->gauge);
    }
}

/* Currents through parts that turn around on the way count with their magnitude. Adds what
 * settle_form() will miss. */
static void count_turns(nh_circuit *c, int k, const stretch *w) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    const cluster_state *s = &cluster_of(c)[k];
    for (int m = d->meters; m < d->meters + d->magnitudes; m++) {
        double p0 = row_of(shape0_of(c), s->form)[m], p1 = row_of(shape1_of(c), s->form)[m];
        if ((p0 + p1 * w->u0) * (p0 + p1 * w->u1) >= 0)
            continue;
        double zero = -p0 / p1, charge = p0 * w->h + p1 * w->once;
        double before = p0 * s->tau * nh_log(w->u0 / zero) + p1 * s->tau * (w->u0 - zero);
        ever_of(c)[m] += fabs(before) + fabs(charge - before) - fabs(charge);
    }
}

/* What has gone through the protection of the pins. */
static void count_guards(nh_circuit *c, int k, const stretch *w, nh_time to) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    const cluster_state *s = &cluster_of(c)[k];
    for (int i = d->pins; i < d->pins + d->guarded; i++) {
        pin_state *p = &pin_of(c)[nh_design.cluster_pins[i]];
        if (p->clamp == 0 && p->clamp_next == 0)
            continue;
        double last = p->clamp_next, first = last + (p->clamp - last) * w->from, more = first - last;
        double e = w->from > 0 ? w->to / w->from : 0, ef = decay(w->h * (1 / SLOW_LAG));
        double low = last * (1 - ef) + more * lagged(s->tau, e, ef, w->h, SLOW_LAG);
        count_clamp(p, larger(first, last + more * e), last * w->h + more * s->tau * (1 - e), low, to);
    }
}

/* What happens to the net itself on its way from v0 to v1. */
static void follow_closed(nh_circuit *c, int k, nh_time from, nh_time to, double v0, double v1) {
    int p = nh_design.cluster[k].at, net = nh_design.net_of[p];
    const nh_net_def *d = &nh_design.net[net];
    const cluster_state *s = &cluster_of(c)[k];
    form_state *f = form_now(c, k);
    net_state *n = &net_of(c)[net];
    bool all = from == s->at && to >= s->arrives;
    if (d->cell >= 0 && !(all && f->sweep != NOT_SEEN)) {
        int sweep = follow_edge(c, k, p, net, v0, v1);
        f->sweep = all ? sweep : NOT_SEEN;
    } else if (f->sweep == WHOLE_EDGE) {
        n->edge = 0;
    }
    if (d->volts > 0)
        follow_supply(c, k, p, net, from, to, v0, v1);
    if (n->windows)
        follow_windows(c, net, to, v1);
    if (n->traced) {
        settle_form(c, k, s->form);
        trace_to(c, k, p, net, to);
    }
}

static void count_modes(nh_circuit *c, int k, nh_time to);

/* A copy of a supply has not moved until t. */
static void stand_still(nh_circuit *c, int p, nh_time t) {
    hearsay *h = &hearsay_of(c)[p];
    if (t <= h->at)
        return;
    h->whole += x_of(c)[p] * seconds(h->at, t);
    h->at = t;
}

/* Counts what a net in closed form does up to a moment. Its meters are told later, see
 * settle_form(). */
static void count_closed(nh_circuit *c, int k, nh_time to) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    for (int p = d->at + d->nodes + d->coils; d->still < NH_STILL && p < d->at + d->nodes + d->coils + d->rails; p++)
        stand_still(c, p, to);
    cluster_state *s = &cluster_of(c)[k];
    form_state *f = form_now(c, k);
    nh_time from = s->counted;
    if (to <= from)
        return;
    if (s->several) {
        count_modes(c, k, to);
        return;
    }
    bool whole = from == s->at && s->left == 1 && to >= s->arrives;
    net_state *n = &net_of(c)[nh_design.net_of[d->at]];
    if (whole && f->plain && !(s->doubtful | s->clamped | n->traced) && n->windows == 0 &&
        !(f->sided && s->off * (f->least + f->most) < 0)) {
        f->spent += seconds(from, to);
        f->once += f->all_once;
        f->twice += f->all_twice;
        f->least = smaller(f->least, smaller(s->off, 0));
        f->most = larger(f->most, larger(s->off, 0));
        if (f->sweep == WHOLE_EDGE)
            n->edge = 0;
        s->counted = to;
        s->left = 0;
        return;
    }
    stretch w = stretch_of(s, f, to);
    double v0 = s->goal + w.u0, v1 = s->goal + w.u1;
    bool turns = w.u0 < f->below || w.u0 > f->above;
    /* Only currents that keep their direction may be added up. */
    if (turns || (f->sided && w.u0 * (f->least + f->most) < 0))
        settle_form(c, k, s->form);
    f->spent += w.h;
    f->once += w.once;
    f->twice += w.twice;
    f->least = smaller(f->least, smaller(w.u0, w.u1));
    f->most = larger(f->most, larger(w.u0, w.u1));
    if (turns) {
        count_turns(c, k, &w);
        settle_form(c, k, s->form);
    }
    follow_closed(c, k, from, to, v0, v1);
    if (s->doubtful || w.u1 != 0 || !f->clean) {
        s->doubtful = false;
        for (int i = d->watches; i < d->watches + d->watch_count; i++) {
            doubt(c, i, from, v0, v1);
            s->doubtful |= watch_of(c)[i].doubt || isnan(watch_of(c)[i].sure);
        }
    }
    if (s->clamped)
        count_guards(c, k, &w, to);
    const nh_net_def *e = &nh_design.net[nh_design.net_of[d->at]];
    f->plain = whole && !turns && f->clean && e->volts <= 0 && (e->cell < 0 || f->sweep != NOT_SEEN);
    s->counted = to;
    s->left = w.to;
}

/* A supply goes to v V, where position p stands for it. True if this net rests and will go on in the same
 * way: no current flows between the two, no input that this supply is the measure for sees another level,
 * and no protection starts. So only what depends on the supply itself is brought up to date, and what the
 * net does is worked out again when something else happens to it. */
static bool sleeps_on(nh_circuit *c, int k, int p, double v, nh_time t) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    cluster_state *s = &cluster_of(c)[k];
    if (s->several || s->stale || !s->cells || s->paths < 0 || !s->shown || s->arrives > t ||
        (s->doubtful | s->clamped) || s->guards || s->eyed || due_at(c, cluster_leaf(k)) != NH_NEVER)
        return false;
    form_state *f = form_now(c, k);
    rail_state *rail = rail_of(c) + s->form * nh_design.positions + p;
    if (rail->at_once != 0 || rail->swing != 0)
        return false;
    double *x = x_of(c), was = x[p], here = s->goal;
    level_state *l = &level_of(c)[s->form * nh_design.watches + d->watches];
    const part_state *part = part_of(c);
    x[p] = v;
    for (int i = d->watches; i < d->watches + d->watch_count; i++, l++) {
        watch_state *q = &watch_of(c)[i];
        double up, down;
        levels(c, i, x, t, &up, &down);
        bool on = part[nh_design.pin[nh_design.watch[i].index].part].on;
        if (on && !(q->high ? l->way > 0 && here >= up : l->way < 0 && here <= down && here < up)) {
            x[p] = was;
            return false;
        }
        l->up = up;
        l->down = down;
        if (on) {
            q->up = up;
            q->down = down;
        }
    }
    find_calm(c, k);
    if (here < s->lowest || here > s->highest) {
        x[p] = was;
        s->fenced = false;
        return false;
    }
    /* How far the net was above the supply so far. */
    if (s->left != 0 || f->most > 0) {
        count_closed(c, k, t);
        settle_form(c, k, s->form);
    }
    over_of(c)[p] = larger(over_of(c)[p], here - rail->volts);
    rail->volts = v;
    for (int form = 0; form < s->forms; form++)
        form_of(c)[FORMS * k + form].fresh = false;
    return true;
}

/* -------------------------------------------- closed form with several modes */

/* The number of the net at position p within its cluster, or -1 for a fixed voltage. */
static inline int net_in(const nh_cluster_def *d, int p) {
    return p >= d->at && p < d->at + d->nodes ? p - d->at : -1;
}

/* What else a cluster with modes has only takes charge: capacitors, and diodes that block. */
static inline bool is_ohmic(const nh_element_def *e) {
    return e->kind != NH_CAPACITOR && e->kind != NH_DIODE;
}

/* V of each net of a cluster for 1 A into each other one. One net after the other is taken
 * away as Gauss does it, but what leads from the others to ground is kept apart. So nothing is
 * ever subtracted, and nets that float together behind a small resistor keep all digits. */
static void find_ohms(nh_circuit *c, int k) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    int n = d->nodes;
    double g[NH_STATES][NH_STATES] = {{0}}, ground[NH_STATES], all[NH_STATES];
    for (int i = 0; i < n; i++)
        ground[i] = leak_of(c)[d->at + i];
    for (int i = d->elements; i < d->elements + d->element_count; i++) {
        const nh_element_def *e = &nh_design.element[i];
        int a = net_in(d, e->at[0]), b = net_in(d, e->at[1]);
        double siemens = card_of(c)[e->card];
        if (!is_ohmic(e))
            continue;
        if (a < 0 || b < 0) {
            ground[a < 0 ? b : a] += siemens;
            continue;
        }
        g[a][b] += siemens;
        g[b][a] += siemens;
    }
    const path *w = paths_of(c, k);
    for (int i = 0; i < cluster_of(c)[k].paths; i++, w++)
        ground[w->at - d->at] += w->g;
    for (int i = 0; i < n; i++) {
        all[i] = ground[i];
        for (int j = i + 1; j < n; j++)
            all[i] += g[i][j];
        for (int j = i + 1; j < n; j++) {
            ground[j] += g[j][i] / all[i] * ground[i];
            for (int l = i + 1; l < n; l++)
                g[j][l] += l == j ? 0 : g[j][i] / all[i] * g[i][l];
        }
    }
    for (int into = 0; into < n; into++) {
        double amps[NH_STATES] = {0};
        amps[into] = 1;
        for (int i = 0; i < n; i++)
            for (int j = i + 1; j < n; j++)
                amps[j] += g[j][i] / all[i] * amps[i];
        for (int i = n - 1; i >= 0; i--) {
            for (int j = i + 1; j < n; j++)
                amps[i] += g[i][j] * modal_now(c, k)->ohms[j][into];
            modal_now(c, k)->ohms[i][into] = amps[i] / all[i];
        }
    }
}

/* What 1 A through one capacitor does to the voltage over another, V. */
static double ohms_between(const modal_state *m, int i, int j) {
    const int net[2][2] = {{m->from[i], m->to[i]}, {m->from[j], m->to[j]}};
    double sum = 0;
    for (int a = 0; a < 2; a++)
        for (int b = 0; b < 2; b++)
            if (net[0][a] >= 0 && net[1][b] >= 0)
                sum += (a == b ? 1 : -1) * m->ohms[net[0][a]][net[1][b]];
    return sum;
}

/* Jacobi's method: turns a symmetric matrix until only its diagonal is left, the eigenvalues.
 * The eigenvectors are the columns of `turn`. */
static void diagonalize(int n, double (*a)[NH_STATES], double (*turn)[NH_STATES]) {
    for (int i = 0; i < n; i++)
        for (int j = 0; j < n; j++)
            turn[i][j] = i == j;
    bool done = false;
    for (int round = 0; !done && round < 30; round++) {
        done = true;
        for (int p = 0; p < n; p++) {
            for (int q = p + 1; q < n; q++) {
                if (fabs(a[p][q]) <= 1e-17 * sqrt(fabs(a[p][p] * a[q][q])))
                    continue;
                done = false;
                double half = (a[q][q] - a[p][p]) / (2 * a[p][q]);
                double t = (half < 0 ? -1 : 1) / (fabs(half) + sqrt(1 + half * half));
                double along = 1 / sqrt(1 + t * t), across = t * along;
                a[p][p] -= t * a[p][q];
                a[q][q] += t * a[p][q];
                a[p][q] = a[q][p] = 0;
                for (int i = 0; i < n; i++) {
                    double u = turn[i][p], v = turn[i][q];
                    turn[i][p] = along * u - across * v;
                    turn[i][q] = across * u + along * v;
                    if (i == p || i == q)
                        continue;
                    u = a[i][p];
                    v = a[i][q];
                    a[i][p] = a[p][i] = along * u - across * v;
                    a[i][q] = a[q][i] = across * u + along * v;
                }
            }
        }
    }
}

/* Lists what stores charge in a cluster: every net, and each capacitor that cannot be seen as
 * a part of one. `behind` is the time constant of a capacitor with its own series resistance. */
static void find_states(nh_circuit *c, int k, double *farads, double *behind) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    modal_state *m = modal_now(c, k);
    int n = d->nodes;
    for (int i = 0; i < n; i++) {
        farads[i] = farads_of(c)[d->at + i];
        behind[i] = 0;
        m->from[i] = i;
        m->to[i] = -1;
    }
    for (int i = d->stores; i < d->stores + d->store_count; i++) {
        const nh_element_def *e = &nh_design.element[nh_design.store[i]];
        const nh_store *q = (const nh_store *)(card_of(c) + e->card);
        int a = net_in(d, e->at[0]), b = net_in(d, e->at[1]);
        if (q->esr == 0 && (a < 0 || b < 0)) {
            farads[a < 0 ? b : a] += q->farads;
        } else if (q->farads > 0) {
            m->slot[n] = i;
            m->from[n] = a;
            m->to[n] = b;
            behind[n] = q->farads * q->esr;
            farads[n++] = q->farads;
        }
    }
    for (int i = d->elements; i < d->elements + d->element_count; i++) {
        const nh_element_def *e = &nh_design.element[i];
        if (e->kind == NH_DIODE)
            farads[net_in(d, net_of_diode(e))] += ((const nh_diode *)(card_of(c) + e->card))->cj;
    }
    m->states = n;
}

/* The rate of each term, and what the low-pass before the peaks makes of it. Like in unlike(),
 * no term may have the time constant of that. */
static void find_rates(modal_state *m) {
    int n = m->states;
    m->terms = n * (n + 3) / 2;
    for (bool alike = true; alike;) {
        alike = false;
        for (int i = 0, at = n; i < n; i++)
            for (int j = i; j < n; j++)
                m->rate[at++] = m->rate[i] + m->rate[j];
        for (int i = 0; i < m->terms; i++)
            alike |= fabs(m->rate[i] * LAG - 1) < 1e-6;
        for (int i = 0; alike && i < n; i++)
            m->rate[i] *= 1 + 3e-6;
    }
    m->slow = 0;
    for (int i = 0; i < m->terms; i++) {
        m->lag[i] = 1 / (1 - m->rate[i] * LAG);
        m->top[i] = highest_lagged(1 / m->rate[i]);
        m->slow += m->rate[i] * LAG < 1;
        int j = i;
        for (; j > 0 && m->rate[m->order[j - 1]] > m->rate[i]; j--)
            m->order[j] = m->order[j - 1];
        m->order[j] = i;
    }
    for (int i = m->slow; i < m->terms; i++)
        m->fall[i] = (i + 1 < m->terms ? m->lag[m->order[i + 1]] : 0) - m->lag[m->order[i]];
}

/* How the current out of each supply of a cluster answers its voltage. */
static void find_answers(nh_circuit *c, int k) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    const modal_state *m = modal_now(c, k);
    for (int p = d->at + d->nodes; p < d->at + d->nodes + d->rails; p++) {
        double lead[NH_STATES] = {0}, lift[NH_STATES], at_once = 0, later = 0, charge = 0;
        for (int i = d->elements; i < d->elements + d->element_count; i++) {
            const nh_element_def *e = &nh_design.element[i];
            if (is_ohmic(e) && (e->at[0] == p || e->at[1] == p))
                lead[net_in(d, e->at[e->at[0] == p])] += card_of(c)[e->card];
        }
        const path *w = paths_of(c, k);
        for (int i = 0; i < cluster_of(c)[k].paths; i++, w++)
            lead[w->at - d->at] += w->to == p ? w->g : 0;
        for (int i = 0; i < m->states; i++) {
            lift[i] = i < d->nodes ? 0 : (m->from[i] < 0 ? 0 : lift[m->from[i]]) - (m->to[i] < 0 ? 0 : lift[m->to[i]]);
            for (int j = 0; i < d->nodes && j < d->nodes; j++)
                lift[i] += m->ohms[i][j] * lead[j];
            at_once += i < d->nodes ? lead[i] : 0;
            later += i < d->nodes ? lead[i] * (1 - lift[i]) : 0;
        }
        for (int j = 0; j < m->states; j++) {
            double size = 0, amps = 0;
            for (int i = 0; i < m->states; i++)
                size += m->share[j][i] * lift[i];
            for (int i = 0; i < d->nodes; i++)
                amps += lead[i] * m->shape[i][j] * size;
            charge += amps / m->rate[j];
        }
        rail_state *r = &rail_of(c)[p];
        r->at_once = at_once;
        r->later = larger(later, 0);
        r->delay = at_once > r->later ? larger(charge, 0) / (at_once - r->later) : ALWAYS;
    }
}

/* Finds the modes of a cluster. A state u lies over C with r in series. The current C u' of
 * each capacitor lowers the voltages at all of them, so that u = end - Z C u', where Z has the
 * ohms between them, and r. With u = w / sqrt(C) that matrix becomes sqrt(C) Z sqrt(C), which is
 * symmetric, and its eigenvalues are the time constants. */
static void form_modes(nh_circuit *c, int k) {
    modal_state *m = modal_now(c, k);
    double farads[NH_STATES], behind[NH_STATES], tau[NH_STATES][NH_STATES], turn[NH_STATES][NH_STATES];
    find_states(c, k, farads, behind);
    find_ohms(c, k);
    int n = m->states;
    for (int i = 0; i < n; i++)
        for (int j = 0; j < n; j++)
            tau[i][j] = sqrt(farads[i] * farads[j]) * ohms_between(m, i, j) + (i == j ? behind[i] : 0);
    diagonalize(n, tau, turn);
    for (int j = 0; j < n; j++) {
        int slowest = 0;
        for (int i = 1; i < n; i++)
            if (tau[i][i] > tau[slowest][slowest])
                slowest = i;
        m->rate[j] = 1 / larger(tau[slowest][slowest], LEAST_TAU);
        tau[slowest][slowest] = -1;
        for (int i = 0; i < n; i++) {
            m->shape[i][j] = turn[i][slowest] / sqrt(farads[i]);
            m->share[j][i] = turn[i][slowest] * sqrt(farads[i]);
        }
    }
    find_rates(m);
    find_answers(c, k);
    m->formed = true;
}

/* Where the states of a cluster go from its last point on, what each mode adds to them there,
 * and when nothing is left of it. */
static void find_parts(nh_circuit *c, int k) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    cluster_state *s = &cluster_of(c)[k];
    modal_state *m = modal_now(c, k);
    const double *x = x_of(c);
    double amps[NH_STATES] = {0}, off[NH_STATES];
    for (int i = d->elements; i < d->elements + d->element_count; i++) {
        const nh_element_def *e = &nh_design.element[i];
        int a = net_in(d, e->at[0]), b = net_in(d, e->at[1]);
        if (is_ohmic(e) && (a < 0 || b < 0))
            amps[a < 0 ? b : a] += card_of(c)[e->card] * x[e->at[a >= 0]];
    }
    const path *w = paths_of(c, k);
    for (int i = 0; i < s->paths; i++, w++)
        amps[w->at - d->at] += w->g * (x[w->to] + w->volts);
    for (int i = 0; i < m->states; i++) {
        bool net = i < d->nodes;
        m->goal[i] = net ? 0 : (m->from[i] < 0 ? 0 : m->goal[m->from[i]]) - (m->to[i] < 0 ? 0 : m->goal[m->to[i]]);
        for (int j = 0; net && j < d->nodes; j++)
            m->goal[i] += m->ohms[i][j] * amps[j];
        off[i] = (net ? x[d->at + i] : inner_of(c)[m->slot[i]]) - m->goal[i];
    }
    s->arrives = s->at;
    for (int j = 0; j < m->states; j++) {
        double size = 0, most = 0;
        for (int i = 0; i < m->states; i++)
            size += m->share[j][i] * off[i];
        for (int i = 0; i < m->states; i++) {
            m->part[i][j] = m->shape[i][j] * size;
            most = larger(most, fabs(m->part[i][j]));
        }
        m->left[j] = 1;
        m->gone[j] = most > d->still ? after(s->at, (nh_log(most) - log_still(d)) / m->rate[j]) : s->at;
        s->arrives = s->arrives > m->gone[j] ? s->arrives : m->gone[j];
    }
}

/* When the first net of a cluster turns around. Less than NH_STILL is no turn. */
static nh_time find_turn(const nh_circuit *c, int k) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    const cluster_state *s = &cluster_of(c)[k];
    double first = ALWAYS;
    for (int i = 0; i < d->nodes; i++) {
        double a[NH_STATES + 1], r[NH_STATES + 1], slope[NH_STATES + 1], zero[NH_STATES];
        int n = way_of(s, modal_now(c, k), i, x_of(c)[d->at + i], a, r);
        for (int j = 0; j < n; j++)
            slope[j] = a[j] * r[j];
        int found = zeros_of(n - 1, slope + 1, r + 1, ALWAYS, zero);
        for (int j = 0; j < found && zero[j] < first; j++)
            if (fabs(sum_at(n, a, r, zero[j])) >= NH_STILL)
                first = zero[j];
    }
    nh_time turn = first < ALWAYS ? after(s->at, first) : NH_NEVER;
    return turn > s->at ? turn : s->at + 1;
}

/* A voltage or a current: a constant, and what each mode adds to it. */
typedef struct blend {
    double v[NH_STATES + 1];
} blend;

static blend volts_between(const nh_circuit *c, int k, int from, int to) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    const modal_state *m = modal_now(c, k);
    int a = net_in(d, from), b = net_in(d, to);
    blend u = {{(a < 0 ? x_of(c)[from] : m->goal[a]) - (b < 0 ? x_of(c)[to] : m->goal[b])}};
    for (int j = 0; j < m->states; j++)
        u.v[1 + j] = (a < 0 ? 0 : m->part[a][j]) - (b < 0 ? 0 : m->part[b][j]);
    return u;
}

static blend times(double factor, blend a, int n) {
    for (int j = 0; j <= n; j++)
        a.v[j] *= factor;
    return a;
}

/* The current through an element from its first node to its second, between which the voltage
 * is u. */
static blend amps_through(const nh_circuit *c, int k, const nh_element_def *e, blend u) {
    const modal_state *m = modal_now(c, k);
    double value = card_of(c)[e->card];
    if (e->kind == NH_DIODE)
        return (blend){{0}};
    if (is_ohmic(e))
        return times(value, u, m->states);
    for (int i = nh_design.cluster[k].nodes; i < m->states; i++)
        for (int j = 0; m->slot[i] == e->slot && j < m->states; j++)
            u.v[1 + j] = m->part[i][j];
    u.v[0] = 0;
    for (int j = 0; j < m->states; j++)
        u.v[1 + j] *= -value * m->rate[j];
    return u;
}

/* Adds a voltage or a current to what a meter shows, or the product of both. */
static void add_blend(double *term, int n, double sign, const blend *a) {
    for (int j = 0; j <= n; j++)
        term[j] += sign * a->v[j];
}
static void add_product(double *term, int n, const blend *a, const blend *b) {
    const double *i = a->v, *u = b->v;
    term[0] += i[0] * u[0];
    for (int j = 1, at = n + 1; j <= n; j++) {
        term[j] += i[0] * u[j] + i[j] * u[0];
        term[at++] += i[j] * u[j];
        for (int l = j + 1; l <= n; l++)
            term[at++] += i[j] * u[l] + i[l] * u[j];
    }
}

/* The current i leaves the node at position p, or enters it. If that is a supply it has to
 * come from there. */
static void draw_blend(nh_circuit *c, int k, int p, double sign, const blend *i) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    if (p < d->at + d->nodes || p >= d->at + d->nodes + d->rails)
        return;
    rail_of(c)[p].steady += sign * i->v[0];
    for (int j = 0; j < modal_now(c, k)->states; j++)
        pull_of(c)[NH_STATES * p + j] += sign * i->v[1 + j];
}

/* Works out what the meters of a cluster show from its last point on, and what it takes from
 * its supplies. */
static void find_terms(nh_circuit *c, int k) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    int n = modal_now(c, k)->states, meters = d->meter_count - d->rails;
    double *first = terms_of(c, k, d->meters);
    for (int i = 0; i < meters * (1 + modal_now(c, k)->terms); i++)
        first[i] = 0;
    for (int p = d->at + d->nodes; p < d->at + d->nodes + d->rails; p++) {
        rail_of(c)[p].steady = 0;
        for (int j = 0; j < n; j++)
            pull_of(c)[NH_STATES * p + j] = 0;
    }
    for (int j = d->elements; j < d->elements + d->element_count; j++) {
        const nh_element_def *e = &nh_design.element[j];
        blend u = volts_between(c, k, e->at[0], e->at[1]), i = amps_through(c, k, e, u);
        if (e->volts >= 0)
            add_blend(terms_of(c, k, e->volts), n, 1, &u);
        /* A part with a supply pin is measured where current enters it, which is no net of the
         * cluster. */
        bool through = e->amps >= 0 && nh_design.meter[e->amps].kind == NH_THROUGH;
        bool along = through ? !e->backwards : net_in(d, e->at[0]) < 0;
        if (e->amps >= 0)
            add_blend(terms_of(c, k, e->amps), n, along ? 1 : -1, &i);
        if (e->kind == NH_CAPACITOR)
            u = times(((const nh_store *)(card_of(c) + e->card))->esr, i, n);
        if (e->heat >= 0)
            add_product(terms_of(c, k, e->heat), n, &i, &u);
        draw_blend(c, k, e->at[0], 1, &i);
        draw_blend(c, k, e->at[1], -1, &i);
    }
    const path *w = paths_of(c, k);
    for (int j = 0; j < cluster_of(c)[k].paths; j++, w++) {
        blend u = volts_between(c, k, w->to, w->at), i = u;
        i.v[0] += w->volts;
        i = times(w->g, i, n);
        u.v[0] += w->guard < 0 ? w->volts : 0;
        if (w->heat >= 0)
            add_product(terms_of(c, k, w->heat), n, &i, &u);
        if (w->amps >= 0)
            add_blend(terms_of(c, k, w->amps), n, 1, &i);
        if (w->stage >= 0)
            add_blend(terms_of(c, k, w->stage), n, 1, &i);
        draw_blend(c, k, w->to, 1, &i);
    }
}

/* Announces what a cluster takes from the supply behind its copy at p, like tell_decline(). */
static void tell_modes(nh_circuit *c, int k, int p) {
    cluster_state *s = &cluster_of(c)[k];
    const modal_state *m = modal_now(c, k);
    const rail_state *r = &rail_of(c)[p];
    const double *pull = pull_of(c) + NH_STATES * p;
    piece_state *q = &piece_of(c)[p];
    double limit = tap_of(c)[nh_design.tap_of[p]].limit / 8, swing = 0, size = 0, amps = 0, fast = 0;
    for (int j = 0; j < m->states; j++) {
        double charge = pull[j] / m->rate[j];
        swing += charge;
        size += fabs(charge);
        amps += fabs(pull[j]);
        fast = fabs(charge) * m->states > limit ? m->rate[j] : fast;
    }
    if (size <= limit) {
        tell(c, p, s->at, r->steady, 0, swing, swing == 0 ? 0 : size / amps);
    } else {
        nh_time end = after(s->at, 0.5 / fast);
        double h = seconds(s->at, end), charge = r->steady * h, first = r->steady;
        for (int j = 0; j < m->states; j++) {
            charge += pull[j] / m->rate[j] * (1 - decay(h * m->rate[j]));
            first += h * m->rate[j] < 1 ? pull[j] : 0;
        }
        tell(c, p, s->at, first, 2 * (charge - first * h) / (h * h), 0, 0);
        s->piece = earlier(s->piece, end);
    }
    q->at_once = r->at_once;
    q->later = r->later;
    q->delay = r->delay;
    q->until = ALWAYS;
}

/* The current through protection, now and in the end. */
static void find_clamps(nh_circuit *c, int k) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    cluster_state *s = &cluster_of(c)[k];
    s->clamped = false;
    for (int i = d->pins; i < d->pins + d->guarded; i++) {
        pin_state *p = &pin_of(c)[nh_design.cluster_pins[i]];
        p->clamp = p->clamp_next = p->clamp_slope = 0;
    }
    const path *w = paths_of(c, k);
    for (int i = 0; i < s->paths; i++, w++) {
        if (w->guard < 0)
            continue;
        pin_state *p = &pin_of(c)[w->guard];
        double g = w->forward * w->g, volts = x_of(c)[w->to] + w->volts;
        p->clamp += g * (volts - x_of(c)[w->at]);
        p->clamp_next += g * (volts - modal_now(c, k)->goal[w->at - d->at]);
        p->clamp_slope -= g;
        s->clamped = true;
    }
}

/* From time t on a cluster shows its gauges nothing more, until show_modes() tells what comes
 * next. What it showed fades away. */
static void take_out_modes(nh_circuit *c, int k, nh_time t) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    cluster_state *s = &cluster_of(c)[k];
    const modal_state *m = modal_now(c, k);
    gain_state *g = gains_of(c, k, 0);
    double share[TERMS];
    if (!s->shown)
        return;
    find_term_shares(c, k, t, share);
    set_clock(c, t);
    look_back(c, g, d->summed);
    s->shown = false;
    s->arrives = 0;
    for (int i = 0; i < d->summed; i++, g++) {
        if (g->gauge < 0)
            continue;
        const double *term = terms_of(c, k, d->meters + i);
        double low = g->steady;
        for (int j = 0; j < m->terms; j++)
            low += term[1 + j] * share[j] * m->lag[j];
        gauge_state *q = open_gauge(c, g->gauge);
        q->steady -= g->steady;
        q->slow += low * c->per_fade;
        set_stir(q, g->meter, 0, 0);
    }
}

/* From its last point on a cluster shows its gauges what its terms say, as in show_form(). Each
 * meter has a gain_state of its own, which has no gauge when it shows nothing. */
static void show_modes(nh_circuit *c, int k) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    cluster_state *s = &cluster_of(c)[k];
    const modal_state *m = modal_now(c, k);
    gain_state *g = gains_of(c, k, 0);
    double share[TERMS];
    find_term_shares(c, k, s->at, share);
    set_clock(c, s->at);
    s->shown = true;
    for (int i = d->meters; i < d->meters + d->summed; i++, g++) {
        int gauge = nh_design.meter[i].gauge, before = g->gauge;
        const double *term = terms_of(c, k, i);
        *g = weigh_modes(m, term + 1, share);
        g->steady = exactly(term[0]);
        g->meter = i;
        g->gauge = g->steady != 0 || g->stir != 0 ? gauge : -1;
        if (gauge < 0 || (before < 0 && g->gauge < 0))
            continue;
        gauge_state *q = open_gauge(c, gauge);
        q->steady += g->steady;
        q->slow -= (g->steady + g->fast1) * c->per_fade;
        set_stir(q, i, g->stir, s->arrives);
        double others = q->more_until > c->clock ? q->more : 0;
        weigh_gauge(c, gauge, g->fast1, g->up, g->down, others + g->beyond, 0, g);
    }
}

/* It leaves the closed form, or goes over to the one for a single net. */
static void hide_modes(nh_circuit *c, int k) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    gain_state *g = gains_of(c, k, 0);
    set_clock(c, cluster_of(c)[k].at);
    for (int i = 0; i < d->summed; i++, g++) {
        if (g->gauge >= 0) {
            open_gauge(c, g->gauge);
            close_gauge(c, g->gauge);
        }
        g->gauge = -1;
    }
}

/* Some time in which the modes of a cluster fall from one share of what they were at its last
 * point to another: with the integral of each term. */
typedef struct decline {
    double h, from[NH_STATES], to[NH_STATES];
    double once[TERMS];
} decline;

static decline decline_of(const nh_circuit *c, int k, nh_time to) {
    const cluster_state *s = &cluster_of(c)[k];
    const modal_state *m = modal_now(c, k);
    decline w = {.h = seconds(s->counted, to)};
    find_shares(s, m, to, w.to);
    for (int i = 0, at = m->states; i < m->states; i++) {
        w.from[i] = m->left[i];
        w.once[i] = (w.from[i] - w.to[i]) / m->rate[i];
        for (int j = i; j < m->states; j++, at++)
            w.once[at] = (w.from[i] * m->left[j] - w.to[i] * w.to[j]) / m->rate[at];
    }
    return w;
}

/* The integral of the first n terms of a meter over that time. */
static double integral_of(const decline *w, const double *term, int n) {
    double sum = term[0] * w->h;
    for (int j = 0; j < n; j++)
        sum += term[1 + j] * w->once[j];
    return sum;
}

/* What a meter shows from the beginning of that time on, as a sum of exponentials. */
static int sum_of(const modal_state *m, const decline *w, const double *term, double *a, double *r) {
    a[0] = term[0];
    r[0] = 0;
    for (int j = 0; j < m->states; j++) {
        a[1 + j] = term[1 + j] * w->from[j];
        r[1 + j] = m->rate[j];
    }
    return 1 + m->states;
}

/* The charge that flows in either direction. */
static double both_ways(const modal_state *m, const decline *w, const double *term) {
    double low = term[0], high = term[0], sum = 0, before = 0;
    for (int j = 0; j < m->states; j++) {
        low += smaller(term[1 + j] * w->from[j], term[1 + j] * w->to[j]);
        high += larger(term[1 + j] * w->from[j], term[1 + j] * w->to[j]);
    }
    double a[NH_STATES + 1], r[NH_STATES + 1], zero[NH_STATES + 1];
    int n = sum_of(m, w, term, a, r), found = low < 0 && high > 0 ? zeros_of(n, a, r, w->h, zero) : 0;
    /* Up to each moment at which it turns, and to the end. */
    for (int i = 0; i <= found; i++) {
        double all = integral_of(w, term, m->states), t = i < found ? zero[i] : w->h;
        if (i < found) {
            all = a[0] * t;
            for (int j = 1; j < n; j++)
                all += a[j] / r[j] * (1 - decay(r[j] * t));
        }
        sum += fabs(all - before);
        before = all;
    }
    return sum;
}

/* The highest magnitude of a voltage in that time, if it is above `peak`. */
static double highest_volts(const modal_state *m, const decline *w, const double *term, double peak) {
    double first = term[0], last = term[0], most = fabs(term[0]);
    for (int j = 0; j < m->states; j++) {
        first += term[1 + j] * w->from[j];
        last += term[1 + j] * w->to[j];
        most += fabs(term[1 + j] * w->from[j]);
    }
    peak = larger(peak, larger(fabs(first), fabs(last)));
    if (most <= peak)
        return peak;
    double a[NH_STATES + 1], r[NH_STATES + 1], slope[NH_STATES + 1], zero[NH_STATES];
    int n = sum_of(m, w, term, a, r);
    for (int j = 0; j < n; j++)
        slope[j] = a[j] * r[j];
    int found = zeros_of(n - 1, slope + 1, r + 1, w->h, zero);
    for (int i = 0; i < found; i++)
        peak = larger(peak, fabs(sum_at(n, a, r, zero[i])));
    return peak;
}

/* What has gone through the protection of a pin at net i. */
static void count_guard_modes(const modal_state *m, int i, pin_state *p, const decline *w, nh_time to) {
    if (p->clamp == 0 && p->clamp_next == 0)
        return;
    double ef = decay(w->h * (1 / SLOW_LAG)), low = p->clamp_next * (1 - ef), charge = p->clamp_next * w->h;
    double first = p->clamp_next, last = p->clamp_next;
    for (int j = 0; j < m->states; j++) {
        double amps = p->clamp_slope * m->part[i][j], share = w->from[j] > 0 ? w->to[j] / w->from[j] : 0;
        first += amps * w->from[j];
        last += amps * w->to[j];
        low += amps * w->from[j] * lagged(1 / m->rate[j], share, ef, w->h, SLOW_LAG);
        charge += amps * w->once[j];
    }
    count_clamp(p, larger(first, last), charge, low, to);
}

/* Counts what a cluster does up to a moment. Its nets go on in one direction until then. */
static void count_modes(nh_circuit *c, int k, nh_time to) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    cluster_state *s = &cluster_of(c)[k];
    modal_state *m = modal_now(c, k);
    nh_time from = s->counted;
    decline w = decline_of(c, k, to);
    double v0[NH_STATES], v1[NH_STATES];
    for (int i = d->meters; i < d->meters + d->meter_count - d->rails; i++) {
        const double *term = terms_of(c, k, i);
        if (i < d->meters + d->magnitudes)
            ever_of(c)[i] += both_ways(m, &w, term);
        else if (i < d->meters + d->summed)
            ever_of(c)[i] += integral_of(&w, term, m->terms);
        else
            peak_of(c)[i] = highest_volts(m, &w, term, peak_of(c)[i]);
    }
    for (int i = 0; i < d->nodes; i++) {
        double area = m->goal[i] * w.h;
        for (int j = 0; j < m->states; j++)
            area += m->part[i][j] * w.once[j];
        v0[i] = state_at(m, i, w.from);
        v1[i] = state_at(m, i, w.to);
        follow_net(c, k, d->at + i, nh_design.net_of[d->at + i], from, to, v0[i], v1[i], area);
    }
    for (int i = d->pins; i < d->pins + d->pin_count; i++) {
        int pin = nh_design.cluster_pins[i];
        const nh_pin_def *q = &nh_design.pin[pin];
        double high = larger(v0[q->at - d->at], v1[q->at - d->at]);
        if (q->supplied)
            pin_of(c)[pin].over = larger(pin_of(c)[pin].over, high - x_of(c)[q->high]);
        if (s->clamped && i < d->pins + d->guarded)
            count_guard_modes(m, q->at - d->at, &pin_of(c)[pin], &w, to);
    }
    for (int i = d->watches; i < d->watches + d->watch_count; i++)
        doubt(c, i, from, v0[nh_design.watch[i].at - d->at], v1[nh_design.watch[i].at - d->at]);
    for (int j = 0; j < m->states; j++)
        m->left[j] = w.to[j];
    s->counted = to;
}

/* Moves the last point of a cluster with modes to t. */
static void bring_modes(nh_circuit *c, int k, nh_time t) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    cluster_state *s = &cluster_of(c)[k];
    const modal_state *m = modal_now(c, k);
    double share[NH_STATES], h = seconds(s->at, t), *x = x_of(c), *inner = inner_of(c);
    if (t > s->counted)
        count_modes(c, k, t);
    find_shares(s, m, t, share);
    take_out_modes(c, k, t);
    for (int p = d->at + d->nodes; p < d->at + d->nodes + d->rails; p++) {
        double charge = rail_of(c)[p].steady * h;
        for (int j = 0; t > s->at && j < m->states; j++)
            charge += pull_of(c)[NH_STATES * p + j] / m->rate[j] * (1 - share[j]);
        settle_rail(c, p, s->at, t, charge);
    }
    for (int i = 0; t > s->at && i < d->nodes; i++) {
        x[d->at + i] = state_at(m, i, share);
        set_ahead(c, d->at + i, m->goal[i] - x[d->at + i]);
    }
    for (int i = d->stores; t > s->at && i < d->stores + d->store_count; i++) {
        const nh_element_def *e = &nh_design.element[nh_design.store[i]];
        inner[i] = x[e->at[0]] - x[e->at[1]];
    }
    for (int i = d->nodes; t > s->at && i < m->states; i++)
        inner[m->slot[i]] = state_at(m, i, share);
    s->at = t;
}

static void plan_modes(nh_circuit *c, int k) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    cluster_state *s = &cluster_of(c)[k];
    modal_state *m = modal_now(c, k);
    settle_guards(c, k, x_of(c), LATE);
    set_clock(c, s->at);
    for (int i = d->meters; c->crests && i < d->meters + d->summed; i++)
        if (nh_design.meter[i].gauge >= 0)
            catch_crest(c, nh_design.meter[i].gauge, c->clock);
    if (!m->formed || s->paths < 0)
        form_modes(c, k);
    find_parts(c, k);
    m->turn = find_turn(c, k);
    for (int p = d->at; p < d->at + d->nodes; p++) {
        double v = x_of(c)[p], move = heading_of(c, k, p) - v;
        leave_level(c, p, v, move > NH_STILL ? 1 : move < -NH_STILL ? -1 : 0, s->jumped);
    }
    s->jumped = false;
    find_terms(c, k);
    s->piece = NH_NEVER;
    for (int p = d->at + d->nodes; p < d->at + d->nodes + d->rails; p++)
        tell_modes(c, k, p);
    if (s->guards || s->clamped)
        find_clamps(c, k);
    show_modes(c, k);
    s->bend = earlier(m->turn, earlier(find_bend(c, k, NH_NEVER), find_waking(c, k)));
    set_cluster_due(c, k, aim(c, k, s->at));
}

/* ------------------------------------------------------------------ steps */

static double source_volts(const injection_state *in, nh_time t) {
    if (in->what.kind != NH_INJ_SINE)
        return in->what.volts;
    double turns = seconds(in->start, t) * in->what.hertz;
    return in->what.volts + in->what.amplitude * nh_sin_turns(turns - (double)(int64_t)turns);
}

/* Meters of the current and the power of a source at a net. */
static int source_meter(int net) {
    return nh_design.meters + 2 * net;
}
/* A source is or was injected into this net and is still felt in its meters. */
static bool is_fed(const nh_circuit *c, int net) {
    const double *now = reading_of(c), *low = low_of(c);
    int m = source_meter(net), other = m + c->meters;
    return injection_of(c)[net].what.kind != NH_INJ_NONE || now[m] != 0 || now[other] != 0 || now[m + 1] != 0 ||
           now[other + 1] != 0 || low[m] != 0 || low[other] != 0 || last_of(c)[m] != 0 || last_of(c)[m + 1] != 0;
}

/* Voltage of a supply node at a time that may lie beyond what is computed. */
static double supply_ahead(const nh_circuit *c, int tap, nh_time t) {
    int u = nh_design.tap[tap].cluster;
    const cluster_state *s = &cluster_of(c)[u];
    int p = nh_design.tap[tap].at;
    double x = x_of(c)[p];
    if (s->rest || s->order == 0 || !s->stale)
        return value_at(c, u, p, t);
    /* Only as fast as both of the last steps went, or noise would feed itself. */
    double x1 = x1_of(c)[p], slope = (x - x1) / s->span1;
    double before = s->order > 1 ? (x1 - x2_of(c)[p]) / s->span2 : 0;
    slope = slope * before <= 0 ? 0 : fabs(before) < fabs(slope) ? before : slope;
    double move = slope * seconds(s->at, t), most = 2 * c->band;
    return x + (move > most ? most : move < -most ? -most : move);
}

/* The weights of the points before the last one in the curve that goes on from there for h
 * seconds: a parabola, or a line as long as only two points belong to it. */
static void weigh_points(const cluster_state *s, double h, double *w) {
    double t1 = s->span1, t2 = t1 + s->span2;
    w[0] = w[1] = 0;
    if (s->order == 1) {
        w[0] = -h / t1;
    } else if (s->order == 2) {
        w[0] = -h * (h + t2) / (t1 * s->span2);
        w[1] = h * (h + t1) / (t2 * s->span2);
    }
}

/* Continues the curve through the last points. */
static void forecast(const nh_circuit *c, int k, double h, double *out) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    const double *restrict x = x_of(c) + d->at, *restrict x1 = x1_of(c) + d->at, *restrict x2 = x2_of(c) + d->at;
    double w[2];
    weigh_points(&cluster_of(c)[k], h, w);
    IN_PAIRS
    for (int i = 0; i < d->nodes + d->coils; i++)
        out[i] = x[i] + w[0] * (x1[i] - x[i]) + w[1] * (x2[i] - x[i]);
}

/* The capacitor of a discharge as a source behind a resistor, for a step. */
static nh_line spark_line(const cluster_state *s, const injection_state *in) {
    double held = s->rate * in->what.farads, g = held / (1 + held / in->siemens);
    return (nh_line){g, g * in->inner + s->back * in->took * g / held};
}

/* Adds pins, loads and injections to a cluster that is about to be solved: what
 * leads to a fixed voltage as a sum for each node, the rest as ties. */
static void lump(nh_circuit *c, int k, nh_time end, double *siemens, double *amps, double *leads) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    const cluster_state *s = &cluster_of(c)[k];
    const double *y = y_of(c);
    nh_line *tie = tie_of(c);
    for (int i = d->ties; i < d->ties + d->tie_count; i++) {
        const nh_tie_def *t = &nh_design.tie[i];
        if (t->pin < 0)
            continue;
        int load = nh_design.pin[t->pin].load;
        tie[i] = (nh_line){0, 0};
        if (load >= 0 && nh_design.load[load].tie == i)
            tie[i] = nh_fade(load_of(c)[load].asked, 1 / LOAD_VOLTS, y[t->from] - y[t->to], &load_of(c)[load].zone);
    }
    const path *w = paths_of(c, k);
    for (int i = 0; i < s->paths; i++, w++) {
        if (w->tie >= 0) {
            tie[w->tie].g += w->g;
            tie[w->tie].k -= w->g * w->volts;
            continue;
        }
        int node = w->at - d->at, rail = w->to - d->at - d->nodes - d->coils;
        siemens[node] += w->g;
        amps[node] += w->g * (y[w->to] + w->volts);
        if (rail >= 0)
            leads[node * d->rails + rail] += w->g;
    }
    for (int i = 0; s->fed && i < d->nodes; i++) {
        int net = nh_design.net_of[d->at + i];
        const injection_state *in = net < 0 ? 0 : &injection_of(c)[net];
        if (!in || in->what.kind == NH_INJ_NONE)
            continue;
        nh_line l = {in->siemens, in->siemens * source_volts(in, end)};
        if (in->what.kind == NH_INJ_DISCHARGE)
            l = spark_line(s, in);
        siemens[i] += l.g;
        amps[i] += l.k;
    }
    for (int i = first_tap(k); i < past_tap(k); i++) {
        const tap_state *q = &tap_of(c)[i];
        int node = nh_design.tap[i].at - d->at;
        siemens[node] += s->rate * (q->answer + q->joint_answer);
        amps[node] -= s->rate * (q->step + q->joint_step) - s->back * q->last;
    }
}

/* Loads that have to fade, or not, at the end of the step. */
static bool settle_loads(nh_circuit *c, int k) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    const double *y = y_of(c);
    bool moved = false;
    for (int i = d->ties; i < d->ties + d->tie_count; i++) {
        const nh_tie_def *t = &nh_design.tie[i];
        int load = t->pin < 0 ? -1 : nh_design.pin[t->pin].load;
        if (load < 0 || nh_design.load[load].tie != i || load_of(c)[load].asked == 0)
            continue;
        moved |= nh_sink_zone(1 / LOAD_VOLTS, y[t->from] - y[t->to]) != load_of(c)[load].zone;
    }
    return moved;
}

/* Current and power of the sources in a cluster at the end of the step. */
static void read_sources(nh_circuit *c, int k, nh_time end, double *next) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    const cluster_state *s = &cluster_of(c)[k];
    for (int p = d->at; p < d->at + d->nodes; p++) {
        int net = nh_design.net_of[p];
        if (net < 0)
            continue;
        injection_state *in = &injection_of(c)[net];
        double v = y_of(c)[p], amps = 0;
        if (in->what.kind == NH_INJ_DISCHARGE) {
            nh_line l = spark_line(s, in);
            in->inner_next = v - (l.g * v - l.k) / in->siemens;
            in->took_next = in->what.farads * (in->inner_next - in->inner);
        } else if (in->what.kind == NH_INJ_SOURCE) {
            amps = in->siemens * (source_volts(in, end) - v);
        }
        next[source_meter(net)] = amps;
        next[source_meter(net) + 1] = amps * v;
    }
}

/* Currents of pins, loads and injections at the end of the step. */
static void read_pins(nh_circuit *c, int k, nh_time end) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    cluster_state *s = &cluster_of(c)[k];
    const double *y = y_of(c);
    double *next = next_of(c, s);
    for (int i = d->pins; s->clamped && i < d->pins + d->guarded; i++)
        pin_of(c)[nh_design.cluster_pins[i]].clamp_next = 0;
    const path *w = paths_of(c, k);
    for (int i = 0; i < s->paths; i++, w++) {
        double u = y[w->to] + w->volts - y[w->at], amps = w->g * u;
        if (w->guard >= 0) {
            /* What drops across its diode turns into heat as well. */
            u -= w->volts;
            pin_of(c)[w->guard].clamp_next += w->forward * amps;
            s->clamped = true;
        }
        next[w->heat] += amps * u;
        if (w->amps >= 0)
            next[w->amps] += amps;
        if (w->draw >= 0)
            next[w->draw] += amps;
        if (w->stage >= 0)
            next[w->stage] += amps;
    }
    for (int i = d->ties; i < d->ties + d->tie_count; i++) {
        const nh_tie_def *t = &nh_design.tie[i];
        int load = t->pin < 0 ? -1 : nh_design.pin[t->pin].load;
        if (load < 0 || nh_design.load[load].tie != i)
            continue;
        double v = y[t->from] - y[t->to], amps = tie_of(c)[i].g * v + tie_of(c)[i].k;
        next[nh_design.load[load].heat] += amps * v;
        if (nh_design.load[load].amps >= 0)
            next[nh_design.load[load].amps] += amps;
    }
    if (s->fed)
        read_sources(c, k, end, next);
}

/* A step showed how the current answers the voltage of the tap: by `after` at its
 * end, which makes `h` times that of charge. */
static void set_answer(piece_state *q, double at_once, double after, double h) {
    after = larger(after, 0);
    q->at_once = larger(at_once, after);
    q->later = after;
    q->delay = q->at_once > after ? after * h / (q->at_once - after) : ALWAYS;
    q->until = h;
}

/* Meter of what cluster k takes from the supply behind its copy at p. */
static int draw_meter(const nh_cluster_def *d, int p) {
    return d->meters + d->meter_count - d->rails + (p - d->at - d->nodes - d->coils);
}

/* Where a cluster finds the voltages of its supplies at the end of a step. */
typedef enum rails { AS_FORESEEN, AS_THEY_ARE, AS_TRIED } rails;

static bool solve(nh_circuit *c, int k, nh_time end, bool euler, rails from, const double *guess);

/* Nobody answers the supplies within their step. */
static void forget_answers(nh_circuit *c, int u) {
    const nh_cluster_def *d = &nh_design.cluster[u];
    for (int i = first_tap(u); i < past_tap(u); i++)
        tap_of(c)[i].joint = tap_of(c)[i].joint_step = tap_of(c)[i].joint_answer = 0;
    for (int i = d->ties; i < d->ties + d->tie_count; i++)
        if (nh_design.tie[i].pin < 0)
            tie_of(c)[i] = (nh_line){0, 0};
}

/* Everybody who joined answers the voltages that the supplies have in this round: with
 * a charge, and with how that changes. */
static bool ask_members(nh_circuit *c, int u, nh_time end, bool euler) {
    forget_answers(c, u);
    for (int i = 0; i < supply_of(c)[u].joined; i++) {
        int k = members_of(c, u)[i];
        const nh_cluster_def *d = &nh_design.cluster[k];
        const cluster_state *s = &cluster_of(c)[k];
        if (!solve(c, k, end, euler || s->order == 0, AS_TRIED, y_of(c) + d->at))
            return false;
        for (int p = d->at + d->nodes + d->coils; p < d->at + d->nodes + d->coils + d->rails; p++) {
            tap_state *q = &tap_of(c)[nh_design.tap_of[p]];
            double charge = step_charge(c, s, draw_meter(d, p)), farads = piece_of(c)[p].later * piece_of(c)[p].until;
            q->joint += charge;
            q->joint_answer += farads;
            q->joint_step += charge - farads * y_of(c)[p];
        }
    }
    return true;
}

/* What one supply does to another through cluster k, which took its step with them: as
 * much as both feel is a path between them. */
static void link_supplies(nh_circuit *c, int k, const double *mutual) {
    int u = nh_design.cluster[k].home;
    const nh_cluster_def *d = &nh_design.cluster[k], *supplies = &nh_design.cluster[u];
    for (int t = supplies->ties; t < supplies->ties + supplies->tie_count; t++) {
        const nh_tie_def *tie = &nh_design.tie[t];
        int from = -1, to = -1, first = d->at + d->nodes + d->coils;
        for (int i = 0; tie->pin < 0 && i < d->rails; i++) {
            int at = nh_design.tap[nh_design.tap_of[first + i]].at;
            from = at == tie->from ? i : from;
            to = at == tie->to ? i : to;
        }
        if (from < 0 || to < 0)
            continue;
        double both = smaller(mutual[from * d->rails + to], mutual[to * d->rails + from]);
        double farads = at_least(both, 0) / cluster_of(c)[k].rate;
        tap_state *a = &tap_of(c)[nh_design.tap_of[first + from]], *b = &tap_of(c)[nh_design.tap_of[first + to]];
        tie_of(c)[t].g += farads * cluster_of(c)[u].rate;
        a->joint_answer -= farads;
        b->joint_answer -= farads;
        a->joint_step += farads * y_of(c)[first + to];
        b->joint_step += farads * y_of(c)[first + from];
    }
}

/* Whether a supply is not where those who joined it thought. */
static bool surprises_members(const nh_circuit *c, int u, double most) {
    bool found = false;
    for (int i = 0; i < supply_of(c)[u].joined; i++) {
        const nh_cluster_def *d = &nh_design.cluster[members_of(c, u)[i]];
        for (int p = d->at + d->nodes + d->coils; p < d->at + d->nodes + d->coils + d->rails; p++)
            found |= fabs(y_of(c)[p] - y_of(c)[nh_design.tap[nh_design.tap_of[p]].at]) > most;
    }
    return found;
}

static double supply_from(const nh_circuit *c, int tap, nh_time t, rails from) {
    return from == AS_TRIED ? y_of(c)[nh_design.tap[tap].at] : supply_ahead(c, tap, t);
}

/* The time derivative at the end of a step of h seconds, see nh_step. */
static void set_formula(cluster_state *s, double h, bool euler) {
    double r = euler ? 0 : h / s->span1;
    s->rate = (1 + 2 * r) / (1 + r) / h;
    s->back = r * r / (1 + r) / h;
}

static void count_work(nh_circuit *c, int k, int work) {
    c->work += (uint64_t)work;
    cluster_of(c)[k].work += (uint64_t)work;
}

static void count_solve(nh_circuit *c, int k) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    int unknown = d->nodes + d->coils;
    c->solves++;
    count_work(c, k, SOLVE_WORK + d->element_count / 2 + unknown * unknown / 4);
}

/* A coil and its inductance before the supply at its other end was counted in. */
typedef struct leaning {
    nh_coil *coil;
    double henries;
} leaning;

static double takes_up(const nh_circuit *c, int i, double h);
static double grounded(const nh_circuit *c, int p, double h);

/* What holds the voltage of a tap within h seconds, S: its sources, its capacitors, and those behind a resistor or a
 * switch of its cluster. What lies farther away or behind a transistor is left out, so it is no less than this. */
static double held_by(const nh_circuit *c, int i, double h) {
    const nh_cluster_def *d = &nh_design.cluster[nh_design.tap[i].cluster];
    int own = nh_design.tap[i].at;
    double sum = tap_of(c)[i].siemens + takes_up(c, i, h) / h;
    for (int j = d->elements; j < d->elements + d->element_count; j++) {
        const nh_element_def *e = &nh_design.element[j];
        bool leads = e->kind == NH_RESISTOR || (e->kind == NH_SWITCH && !e->limited);
        double siemens = leads && (e->at[0] == own) != (e->at[1] == own) ? card_of(c)[e->card] : 0;
        if (siemens == 0)
            continue;
        int far = e->at[0] == own ? e->at[1] : e->at[0];
        double farads = far == 0                 ? INFINITY
                        : far < d->at + d->nodes ? grounded(c, far, h)
                                                 : takes_up(c, nh_design.tap_of[far], h);
        sum += 1 / (1 / siemens + h / at_least(farads, 1e-15));
    }
    return sum;
}

/* The current through the copy p of a node of supply u that is in the voltage which that is thought to have at t. */
static double heard_of(const nh_circuit *c, int p, const cluster_state *u, nh_time t) {
    const piece_state *r = &piece_of(c)[p];
    if (u->stale || u->end == NH_NEVER)
        return r->amps + r->slope * at_least(seconds(r->at, u->at), 0);
    return r->heard + r->heard_slope * at_least(seconds(u->at, earlier(t, u->end)), 0);
}

/* The supply at the other end of a cable gives way when more is drawn than it has heard of, and it hears that only
 * afterwards. In a short step that does not matter. In a long one each unit would answer the answers of the others,
 * more loudly every time, so it reckons with that at once, as if the supply had this resistance and all cables there
 * did what this one does: units that do the same are right then, and of one that is alone too much is assumed, which
 * the next steps put right. The resistance is written as an inductance, for which the solver has a place and which
 * takes no heat. */
static int lean(nh_circuit *c, int k, nh_time end, double *past, leaning *out) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    const cluster_state *s = &cluster_of(c)[k];
    int n = 0, first = first_rail(k);
    for (int p = d->at + d->nodes; is_supply(k) && p < first; p++) {
        const nh_element_def *e = &nh_design.element[nh_design.coil_at[p]];
        int side = e->at[1] >= first && e->at[1] < first + d->rails, rail = e->at[side];
        if (e->kind != NH_INDUCTOR || rail < first || rail >= first + d->rails)
            continue;
        const tap_state *q = &tap_of(c)[nh_design.tap_of[rail]];
        const cluster_state *u = &cluster_of(c)[nh_design.tap[nh_design.tap_of[rail]].cluster];
        nh_coil *coil = (nh_coil *)(card_of(c) + e->card);
        if (u->rest || q->per_henry == 0)
            continue;
        double gives = 1 / held_by(c, nh_design.tap_of[rail], 1 / s->rate), others = q->per_henry * coil->henries;
        /* What comes back of an error in the voltage if nothing is reckoned with. */
        if (others * gives / (s->rate * coil->henries) <= ECHO)
            continue;
        double ohms = others * gives, more = ohms / s->rate, heard = heard_of(c, rail, u, end);
        double own = past[p - d->at] * coil->henries + ohms * (side ? -heard : heard);
        out[n++] = (leaning){coil, coil->henries};
        coil->henries += more;
        past[p - d->at] = own / coil->henries;
    }
    return n;
}

/* Solves cluster k for the time `end`, the supply cluster with everybody who joined
 * it. Of these the forecast is in `y`. False when there is no solution. */
static bool solve(nh_circuit *c, int k, nh_time end, bool euler, rails from, const double *guess) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    cluster_state *s = &cluster_of(c)[k];
    set_formula(s, seconds(s->at, end), euler);
    int unknown = d->nodes + d->coils, all = unknown + d->rails;
    double past[all + 1], siemens[d->nodes + 1], amps[d->nodes + 1], leads[d->nodes * d->rails + 1];
    double at_once[d->rails + 1], after[d->rails + 1], mutual[d->rails * d->rails + 1];
    double *y = y_of(c) + d->at;
    const double *x = x_of(c) + d->at, *x1 = x1_of(c) + d->at;
    for (int i = 0; i < unknown; i++)
        y[i] = guess[i];
    for (int i = unknown; i < all; i++)
        y[i] = supply_from(c, nh_design.tap_of[d->at + i], from == AS_THEY_ARE ? s->at : end, from);
    for (int i = 0; i < all; i++)
        past[i] = s->rate * x[i] + s->back * (x[i] - x1[i]);
    if (s->moving)
        follow_ramps(c, k, end);
    else if (s->turning)
        follow_motors(c, k, end);
    nh_step step = {.rate = s->rate,
                    .back = s->back,
                    .per_span = s->order ? 1 / s->span1 : 0,
                    .past = past,
                    .siemens = siemens,
                    .amps = amps,
                    .leads = leads,
                    .ties = tie_of(c) + d->ties,
                    .card = card_of(c) + d->card,
                    .inner = inner_of(c) + d->stores,
                    .took = took_of(c) + d->stores,
                    .y = y,
                    .inner_next = inner_next_of(c) + d->stores,
                    .took_next = took_next_of(c) + d->stores,
                    .meters = next_of(c, s) + d->meters,
                    .at_once = at_once,
                    .after = after,
                    .mutual = from == AS_TRIED && d->rails > 1 ? mutual : 0,
                    .swing = c->hunt};
    leaning cables[d->coils + 1];
    int leans = from == AS_FORESEEN ? lean(c, k, end, past, cables) : 0;
    bool moved = true, solved = true;
    for (int i = 0; moved && solved && i < TRIES; i++) {
        if (is_supply(k) && supply_of(c)[k].joined && !ask_members(c, k, end, euler)) {
            solved = false;
            break;
        }
        for (int j = 0; j < d->nodes; j++) {
            siemens[j] = leak_of(c)[d->at + j] + s->rate * farads_of(c)[d->at + j];
            amps[j] = farads_of(c)[d->at + j] * past[j];
        }
        for (int j = 0; j < d->nodes * d->rails; j++)
            leads[j] = 0;
        lump(c, k, end, siemens, amps, leads);
        count_solve(c, k);
        solved = d->solve(&step);
        if (!solved)
            break;
        moved = d->guarded && settle_guards(c, k, y_of(c), i < TRIES / 2 ? LATE : 1e-6);
        /* As long as the current is not there yet it does not bend the way to the corner. */
        s->turn = moved ? smaller(s->turn, first_turn(c, k)) : s->turn;
        moved |= settle_loads(c, k);
        moved |= is_supply(k) && supply_of(c)[k].joined && surprises_members(c, k, i < TRIES / 2 ? TOGETHER : d->still);
    }
    for (int i = 0; i < leans; i++)
        cables[i].coil->henries = cables[i].henries;
    if (!solved)
        return false;
    double sum = 0;
    for (int i = 0; i < unknown; i++)
        sum += fabs(y[i]);
    if (moved || !(sum < NH_ABSURD))
        return false;
    read_pins(c, k, end);
    for (int i = 0; i < d->rails; i++)
        set_answer(&piece_of(c)[d->at + unknown + i], at_once[i], after[i], 1 / s->rate);
    if (step.mutual)
        link_supplies(c, k, mutual);
    return true;
}

/* The same for a group. `guess` goes by position. */
static bool solve_group(nh_circuit *c, int k, nh_time end, bool euler, rails from, const double *guess) {
    for (int i = 1; i < group_size(c, k); i++) {
        const nh_cluster_def *d = &nh_design.cluster[member(c, k, i)];
        for (int p = d->at; p < d->at + d->nodes + d->coils; p++)
            y_of(c)[p] = guess[p];
    }
    for (int i = 0; i < group_size(c, k); i++)
        if (cluster_of(c)[member(c, k, i)].arcs)
            draw_out(c, member(c, k, i), end);
    return solve(c, k, end, euler, from, guess + nh_design.cluster[k].at);
}

static double coil_ohms(const nh_circuit *c, int position) {
    const nh_element_def *e = &nh_design.element[nh_design.coil_at[position]];
    if (e->kind == NH_OPAMP || e->kind == NH_SENSE || (e->kind == NH_BATTERY && position == e->coil))
        return 1;
    if (e->kind == NH_BATTERY) {
        const nh_cell *b = (const nh_cell *)(card_of(c) + e->card);
        return b->volts[5] / b->coulombs;
    }
    /* The cards of coils and motors begin alike. */
    const nh_coil *coil = (const nh_coil *)(card_of(c) + nh_design.element[nh_design.coil_at[position]].card);
    return coil->dcr;
}

/* Charge that a cluster takes within h seconds for each volt by which its supply
 * rises, F. */
static double answer(const piece_state *q, double h) {
    if (h >= q->until)
        return h * q->later;
    double slow = q->until < ALWAYS ? 0 : q->later;
    return h * (slow + (q->at_once - slow) * q->delay / (h + q->delay));
}

/* How much of what the solution of a step is off from its forecast is the error of the formula.
 * That takes the course for a parabola through the last two points and the new one, and the
 * forecast is the one through the last three. Both are wrong by the third derivative times a
 * product of three lengths, and this is what follows for the solution. Points that lie much
 * further apart than the step is long tell little about it, and count as if they were closer. */
static double error_part(const cluster_state *s, double h) {
    return s->order < 2 ? 1 : 1 / (1 + s->rate * smaller(h + s->span1 + s->span2, 3 * h));
}

/* What a step may be off. Where a pin tells small voltages apart that is less, but no less than
 * a thousandth: a tenth of the length of the steps. */
static tolerance allowed(const nh_circuit *c, int k) {
    const tolerance usual = is_supply(k) ? c->supplies : c->signals;
    double still = nh_design.cluster[k].still;
    if (still == NH_STILL)
        return usual;
    double share = c->calls && still > HARDLY_FINER * NH_STILL ? FILLED_SHARE : smaller(1, larger(1e-3, still / FINE));
    return (tolerance){usual.volts * share, usual.share * share};
}

/* For how long a coil and the net at one of its ends swing once to and fro. */
static double swing_of(const nh_circuit *c, const nh_element_def *e, int k) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    double farads = 0;
    for (int i = 0; i < TERMINALS; i++)
        if (e->at[i] >= d->at && e->at[i] < d->at + d->nodes && nh_design.rings[e->at[i]])
            farads = larger(farads, farads_of(c)[e->at[i]]);
    return TURN * sqrt(farads * ((const nh_coil *)(card_of(c) + e->card))->henries);
}

/* Whether what is at the terminals of an element has a memory of its own. */
static bool only_leads(const nh_element_def *e) {
    return e->kind == NH_RESISTOR || e->kind == NH_INDUCTOR || e->kind == NH_SUPPLY || e->kind == NH_SWITCH;
}

/* Inside of a part, such as between the resistance and the inductance of a cable, there are nodes without any
 * capacitance. Their voltage follows from the others at once: a formula for what changes over time makes no error
 * there, and what looks like one is only that nobody could foresee the supplies and the currents that lead there. */
static void free_nodes(nh_circuit *c, int k) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    double volts = allowed(c, k).volts;
    for (int p = d->at; p < d->at + d->nodes; p++)
        if (nh_design.net_of[p] < 0 && farads_of(c)[p] == 0)
            leeway_of(c)[p] = leeway_of(c)[p + nh_design.positions] = ALWAYS;
    for (int i = d->elements; i < d->elements + d->element_count; i++)
        for (int j = 0; j < TERMINALS && !only_leads(&nh_design.element[i]); j++) {
            int p = nh_design.element[i].at[j];
            if (p >= d->at && p < d->at + d->nodes && leeway_of(c)[p] == ALWAYS)
                leeway_of(c)[p] = leeway_of(c)[p + nh_design.positions] = volts;
        }
}

/* What is tolerated at each position, first of every step and then of one that is shorter than such a swing. */
static void set_leeway(nh_circuit *c) {
    for (int k = 0; k < nh_design.clusters; k++) {
        const nh_cluster_def *d = &nh_design.cluster[k];
        double volts = allowed(c, k).volts;
        for (int p = d->at; p < d->at + d->nodes + d->coils; p++) {
            leeway_of(c)[p] = volts;
            leeway_of(c)[p + nh_design.positions] = nh_design.rings[p] ? RING_VOLTS : volts;
        }
        free_nodes(c, k);
        cluster_of(c)[k].swing = 0;
        for (int i = d->elements; c->averaged && i < d->elements + d->element_count; i++) {
            const nh_element_def *e = &nh_design.element[i];
            if (e->kind != NH_INDUCTOR && e->kind != NH_PMSM && e->kind != NH_DCMOTOR)
                continue;
            double swing = swing_of(c, e, k), henries = ((const nh_coil *)(card_of(c) + e->card))->henries;
            cluster_of(c)[k].swing = larger(cluster_of(c)[k].swing, swing);
            /* What rings with these volts takes them from as many amperes. */
            double amps = RING_VOLTS * swing / (TURN * henries);
            for (int p = d->at + d->nodes; swing > 0 && p < d->at + d->nodes + d->coils; p++)
                if (nh_design.coil_at[p] == i)
                    leeway_of(c)[p + nh_design.positions] = larger(volts, amps * coil_ohms(c, p));
        }
    }
}

static const double *tolerated(const nh_circuit *c, int k, double h) {
    return leeway_of(c) + nh_design.cluster[k].at + (h <= cluster_of(c)[k].swing ? nh_design.positions : 0);
}

/* The error of a step of h seconds as a share of what is tolerated. */
static double miss(const nh_circuit *c, int k, double h, const double *guess) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    const double *y = y_of(c) + d->at;
    const double *volts = tolerated(c, k, h), share = allowed(c, k).share;
    double worst = 0;
    for (int i = 0; i < d->nodes + d->coils; i++) {
        double off = nh_miss(y[i], guess[i], i < d->nodes ? 1 : coil_ohms(c, d->at + i), volts[i], share);
        worst = off > worst || off != off ? off : worst;
    }
    return worst * error_part(&cluster_of(c)[k], h);
}

/* Voltages may go in straight lines while a current follows them exponentially. How far
 * its curve over a step of h seconds is from a line, as a share of what is tolerated.
 * That grows with the square of the length and an error with the third power, so this is
 * the share to the power of 3/2. */
static double stray(const nh_circuit *c, int k, double h) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    const cluster_state *s = &cluster_of(c)[k];
    const double *a = now_of(c, s), *b = next_of(c, s), *last = last_of(c);
    curve w = curve_of(s, h);
    double worst = 0;
    for (int m = d->meters + d->powers; h > BRIEF && m < d->meters + d->summed; m++) {
        double bulge = w.before * (last[m] - a[m]) + w.after * (b[m] - a[m]);
        double off = fabs(bulge) / (c->steep * larger(fabs(a[m]), fabs(b[m])) + GLIMMER);
        worst = larger(worst, off * sqrt(off));
    }
    return worst;
}

/* Seconds since the last point of the supplies in which the cluster of a copy did not
 * look at their voltage: whatever is before its own last point is done. */
static double settled(const nh_circuit *c, int p) {
    int u = nh_design.tap[nh_design.tap_of[p]].cluster;
    nh_time from = cluster_of(c)[u].at, own = cluster_of(c)[nh_design.cluster_of[p]].at;
    return own > from ? seconds(from, own) : 0;
}

/* For so long, h at most, the answers to the voltages of the supplies are known well
 * enough. */
static double foreseeable(const nh_circuit *c, int u, double h) {
    for (int i = first_tap(u); i < past_tap(u); i++) {
        const nh_tap_def *d = &nh_design.tap[i];
        double siemens = 1, room = 0;
        while (siemens > 0) {
            siemens = 0;
            room = TRUST * tap_of(c)[i].farads;
            for (int j = d->copies; j < d->copies + d->copy_count; j++) {
                int p = nh_design.tap_copies[j];
                const piece_state *q = &piece_of(c)[p];
                double known = settled(c, p) + FARTHER * q->until;
                if (known >= h || cluster_of(c)[nh_design.cluster_of[p]].joined)
                    continue;
                siemens += q->later;
                room += q->later * known;
            }
            if (siemens * h <= room * (1 + 1e-9))
                break;
            h = room / siemens;
        }
    }
    return h;
}

/* A sine needs points, and a spark small steps however smooth it looks. */
static double longest_step(const nh_circuit *c, int k) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    double most = is_supply(k) ? SUPPLY_SECONDS : REST_SECONDS;
    if (cluster_of(c)[k].hertz > 0)
        most = smaller(most, 1 / (16 * cluster_of(c)[k].hertz));
    /* Its voltage follows the gap from step to step. */
    if (cluster_of(c)[k].arcs)
        most = smaller(most, ARC_SECONDS / 200);
    for (int i = 0; cluster_of(c)[k].fed && i < d->nodes; i++) {
        int net = nh_design.net_of[d->at + i];
        const injection_state *in = net < 0 ? 0 : &injection_of(c)[net];
        if (in && in->what.kind == NH_INJ_SINE)
            most = smaller(most, 1 / (16 * in->what.hertz));
        if (in && in->what.kind == NH_INJ_DISCHARGE)
            most = smaller(most, in->what.farads / (50 * in->siemens));
    }
    return most;
}

/* Whether the cluster of a copy learns the voltage of its supply only when it is told. */
static bool is_waiting(const nh_circuit *c, int p) {
    const cluster_state *s = &cluster_of(c)[nh_design.cluster_of[p]];
    return s->closed || s->rest;
}

/* Voltage of a tap at time t with which the cluster of a copy reckons. */
static double thought(const nh_circuit *c, int p, nh_time t) {
    const cluster_state *s = &cluster_of(c)[nh_design.cluster_of[p]];
    double x = x_of(c)[p];
    if (s->closed || s->end == NH_NEVER || t <= s->at)
        return x;
    double y = y_of(c)[p];
    return t < s->end ? x + (y - x) * seconds(s->at, t) / seconds(s->at, s->end) : y;
}

/* Whether the cluster of a copy takes more or less as soon as its supply moves. Who has joined the step is solved with
 * it, and who sleeps does not hear of it before it is much: a board on a cable lived on the answer that it expected
 * from a sleeping feed, an ampere for as long as its plug moved by microvolts. */
static bool is_listening(const nh_circuit *c, int p) {
    const cluster_state *s = &cluster_of(c)[nh_design.cluster_of[p]];
    return !s->joined && !s->rest;
}

/* Charge that those who go their own way take from a tap within h seconds for each
 * volt by which it rises, F. */
static double answer_of(const nh_circuit *c, int tap, double h) {
    const nh_tap_def *d = &nh_design.tap[tap];
    double sum = 0;
    for (int j = d->copies; j < d->copies + d->copy_count; j++) {
        int p = nh_design.tap_copies[j];
        sum += is_listening(c, p) ? answer(&piece_of(c)[p], h) : 0;
    }
    return sum;
}

/* Charge expected to leave the supply cluster until `end`. The others learn the new
 * voltage only afterwards. What they will answer is taken into account at once and
 * owed to them until then, or else a strong transistor and a supply behind a weak
 * capacitor would throw a charge to and fro for ever. */
static void reckon(nh_circuit *c, int u, nh_time end) {
    double h = seconds(cluster_of(c)[u].at, end);
    for (int i = first_tap(u); i < past_tap(u); i++) {
        const nh_tap_def *d = &nh_design.tap[i];
        tap_state *q = &tap_of(c)[i];
        q->step = expected(q, h);
        q->answer = 0;
        if (supply_of(c)[u].eased)
            continue; /* it moves by less than anybody has to know */
        if (q->mean) {
            q->answer = answer_of(c, i, h);
            q->step -= q->answer * x_of(c)[d->at];
            continue;
        }
        for (int j = d->copies; j < d->copies + d->copy_count; j++) {
            int p = nh_design.tap_copies[j];
            if (!is_listening(c, p))
                continue;
            /* Nobody hears of less than half the band. What is left of that is no
             * change that could be answered. */
            double farads = answer(&piece_of(c)[p], at_least(h - settled(c, p), 0));
            double hidden = is_waiting(c, p) ? x_of(c)[d->at] - x_of(c)[p] : 0;
            q->answer += farads;
            q->step -= farads * (thought(c, p, end) + (fabs(hidden) > c->band / 2 ? 0 : hidden));
        }
    }
}

/* How much longer a step may be when the error of this one was `off` of what is tolerated.
 * That grows with the third power of the length, or the second as long as there are only two
 * points to start from. */
static double stretch_by(double off, int order) {
    return 0.9 / (order > 1 ? nh_exp(nh_log(off) / 3) : sqrt(off));
}

/* How much shorter the next try has to be. */
static double shrink_by(double off, int order) {
    double shrink = off < UNSOLVED ? stretch_by(off, order) : 0.2;
    return shrink > 0.7 ? 0.7 : shrink < 0.05 ? 0.05 : shrink;
}

/* Decides how long the next step will be. This one, which was wanted a little longer
 * or cut off by something else, was accepted. */
static void set_step(cluster_state *s, double h, double wanted, bool cut, double off) {
    /* Right after a jump there is not much to go by, but a long way to go. */
    bool young = s->fresh < 4;
    /* An error that passes through zero is no sign of calm. */
    double seen = young ? off : larger(off, REMEMBERED * s->missed);
    /* Steps that double at most keep the formula that looks back stable. The damped one always is. */
    double most = young ? 10 : larger(2, smaller(10, s->swing / h));
    double grow = seen * most * most * most > 0.6 ? stretch_by(seen, s->order) : most;
    grow = grow > most ? most : grow < 0.3 ? 0.3 : grow;
    s->missed = off;
    if (s->order == 0)
        s->step = s->glides > 0 ? h : s->start;
    else
        s->step = at_least(!cut ? wanted * grow : larger(wanted, h * grow), TICK);
    if (s->fresh == 1 && s->glide == 0)
        s->start = at_least(h * smaller(grow, 2), 2 * TICK);
}

/* How long the members of a group want the next step to be. */
static double wish_for(nh_circuit *c, int k) {
    const cluster_state *s = &cluster_of(c)[k];
    if (s->order == 0 && s->glides == 0)
        return TICK;
    double h = smaller(s->order == 0 ? s->glide : s->step, longest_step(c, k));
    if (!is_supply(k))
        return h;
    return foreseeable(c, k, h);
}

/* The current of protection has a corner where it starts or ends, and no curve through the ends
 * of a step of h seconds shows it unless it lies there. */
static bool hides_corner(double h, double turn) {
    return h > BRIEF && turn > 0.01 && turn < 0.99;
}

/* Whether the tables have a function for most of the next step of a cluster: it goes its own
 * way, nothing acts on it from outside, and its curve does not begin just now. */
static bool goes_alone(const nh_circuit *c, int k) {
    const cluster_state *s = &cluster_of(c)[k];
    return !is_supply(k) && nh_design.cluster[k].stride && !s->fed && !s->moving && s->order;
}

/* Whether a step of h seconds of cluster k may take the damped formula, which lets a coil that rings with a net come to
 * rest. That is wrong by half the second derivative times the square of the length, and what the last three points say
 * of it must be tolerated everywhere: at the open end of a coil it is, in what somebody looks at it is not. */
static bool may_damp(const nh_circuit *c, int k, double h) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    const cluster_state *s = &cluster_of(c)[k];
    if (h > s->swing || s->order < 2)
        return false;
    const double *x = x_of(c) + d->at, *x1 = x1_of(c) + d->at, *x2 = x2_of(c) + d->at;
    const double *volts = tolerated(c, k, h), share = allowed(c, k).share;
    double t1 = s->span1, t2 = s->span2, w = h * h / (t1 + t2);
    for (int i = 0; i < d->nodes + d->coils; i++) {
        double off = w * ((x[i] - x1[i]) / t1 - (x1[i] - x2[i]) / t2);
        if (!(nh_miss(x[i] + off, x[i], i < d->nodes ? 1 : coil_ohms(c, d->at + i), volts[i], share) <= 1))
            return false;
    }
    return true;
}

/* Solves such a cluster for the time `end`. Returns the error as a share of what is tolerated,
 * or UNSOLVED. */
static double solve_alone(nh_circuit *c, int k, nh_time end) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    cluster_state *s = &cluster_of(c)[k];
    int at = d->at, unknown = d->nodes + d->coils;
    double siemens[d->nodes], amps[d->nodes], leads[d->nodes * d->rails + 1], guess[unknown], ohms[d->coils + 1];
    double at_once[d->rails + 1], after[d->rails + 1], h = seconds(s->at, end), w[2];
    double *y = y_of(c) + at;
    const tolerance most = allowed(c, k);
    const bool damped = may_damp(c, k, h);
    set_formula(s, h, damped);
    weigh_points(s, h, w);
    if (s->arcs)
        draw_out(c, k, end);
    if (s->turning)
        follow_motors(c, k, end);
    for (int i = unknown; i < unknown + d->rails; i++)
        y[i] = supply_ahead(c, nh_design.tap_of[at + i], end);
    for (int i = 0; i < d->nodes; i++)
        siemens[i] = amps[i] = 0;
    for (int i = 0; i < d->nodes * d->rails; i++)
        leads[i] = 0;
    for (int i = 0; i < d->coils; i++)
        ohms[i] = coil_ohms(c, at + d->nodes + i);
    lump(c, k, end, siemens, amps, leads);
    nh_stride stride = {.step = {.rate = s->rate,
                                 .back = s->back,
                                 .per_span = 1 / s->span1,
                                 .leads = leads,
                                 .ties = tie_of(c) + d->ties,
                                 .card = card_of(c) + d->card,
                                 .inner = inner_of(c) + d->stores,
                                 .took = took_of(c) + d->stores,
                                 .y = y,
                                 .inner_next = inner_next_of(c) + d->stores,
                                 .took_next = took_next_of(c) + d->stores,
                                 .meters = next_of(c, s) + d->meters,
                                 .at_once = at_once,
                                 .after = after},
                        .farads = farads_of(c) + at,
                        .leak = leak_of(c) + at,
                        .siemens = siemens,
                        .amps = amps,
                        .x = x_of(c) + at,
                        .x1 = x1_of(c) + at,
                        .x2 = x2_of(c) + at,
                        .w1 = w[0],
                        .w2 = w[1],
                        .guess = guess,
                        .part = error_part(s, h),
                        .ohms = ohms,
                        .volts = tolerated(c, k, h),
                        .share = most.share};
    double off = d->stride(&stride);
    count_solve(c, k);
    if (off != off)
        return UNSOLVED;
    bool moved = d->guarded && settle_guards(c, k, y_of(c), LATE);
    s->turn = moved ? first_turn(c, k) : 1;
    moved |= settle_loads(c, k);
    if (moved)
        return solve(c, k, end, damped, AS_FORESEEN, guess) ? miss(c, k, h, guess) : UNSOLVED;
    read_pins(c, k, end);
    for (int i = 0; i < d->rails; i++)
        set_answer(&piece_of(c)[at + unknown + i], at_once[i], after[i], 1 / s->rate);
    return off;
}

/* What is over long before a picosecond has passed comes out on the other side of where it goes
 * to with a formula that looks back. The damped one goes there and no further, from the forecast
 * or from where everything is. `off` is how wrong the step to `end` is, or UNSOLVED; where only
 * the first formula has a solution it stays. */
static bool damp(nh_circuit *c, int k, nh_time end, double off) {
    if (off <= GROSS)
        return true;
    double guess[nh_design.positions];
    for (int i = 0; i < group_size(c, k); i++)
        forecast(c, member(c, k, i), TICK, guess + nh_design.cluster[member(c, k, i)].at);
    return solve_group(c, k, end, true, AS_FORESEEN, guess) || solve_group(c, k, end, true, AS_FORESEEN, x_of(c)) ||
           (off < UNSOLVED && solve_group(c, k, end, false, AS_FORESEEN, guess));
}

/* As step_ahead(). */
static bool step_alone(nh_circuit *c, int k, nh_time limit) {
    cluster_state *s = &cluster_of(c)[k];
    double wanted = smaller(s->step, longest_step(c, k));
    limit = earlier(limit, s->corner);
    for (;;) {
        nh_time end = earlier(within(s->at, wanted), limit);
        double h = seconds(s->at, end), off = solve_alone(c, k, end);
        if (off < UNSOLVED)
            off = larger(off, stray(c, k, h));
        if (off <= 1 && hides_corner(h, s->turn)) {
            limit = within(s->at, h * s->turn);
            continue;
        }
        if (off <= 1 || (end - s->at == 1 && damp(c, k, end, off))) {
            s->end = end;
            set_step(s, h, wanted, end == limit, off);
            return true;
        }
        if (end - s->at == 1)
            return false;
        wanted = h * shrink_by(off, s->order);
    }
}

/* Solves one step ahead for k and its group, as long as accuracy allows but not beyond
 * `limit`. False when there is no solution even for a picosecond. */
static bool step_ahead(nh_circuit *c, int k, nh_time limit) {
    if (goes_alone(c, k))
        return step_alone(c, k, limit);
    int n = group_size(c, k);
    double guess[nh_design.positions], wish[n], off[n], wanted = REST_SECONDS;
    for (int i = 0; i < n; i++) {
        wish[i] = wish_for(c, member(c, k, i));
        wanted = smaller(wanted, wish[i]);
        limit = earlier(limit, cluster_of(c)[member(c, k, i)].corner);
    }
    nh_time at = cluster_of(c)[k].at;
    for (;;) {
        nh_time end = earlier(within(at, wanted), limit);
        double h = seconds(at, end), worst = 0, turn = 1;
        for (int i = 0; i < n; i++) {
            int m = member(c, k, i);
            forecast(c, m, h, guess + nh_design.cluster[m].at);
            cluster_of(c)[m].turn = 1;
        }
        if (is_supply(k))
            reckon(c, k, end);
        bool damped = cluster_of(c)[k].order == 0;
        for (int i = 0; i < n; i++)
            damped |= may_damp(c, member(c, k, i), h);
        bool solved = solve_group(c, k, end, damped, AS_FORESEEN, guess);
        for (int i = 0; i < n; i++) {
            int m = member(c, k, i);
            bool first = cluster_of(c)[m].order == 0;
            off[i] = !solved ? UNSOLVED : first ? 0 : miss(c, m, h, guess + nh_design.cluster[m].at);
            double strays = solved && !first ? stray(c, m, h) : 0;
            off[i] = strays > off[i] ? strays : off[i];
            worst = off[i] > worst || off[i] != off[i] ? off[i] : worst;
            turn = smaller(turn, cluster_of(c)[m].turn);
        }
        if (solved && worst <= 1 && hides_corner(h, turn)) {
            limit = within(at, h * turn);
            continue;
        }
        if ((solved && worst <= 1) || (end - at == 1 && damp(c, k, end, solved ? worst : UNSOLVED))) {
            for (int i = 0; i < n; i++) {
                cluster_state *s = &cluster_of(c)[member(c, k, i)];
                s->end = end;
                set_step(s, h, wish[i], end == limit || wish[i] > wanted, off[i]);
            }
            return true;
        }
        if (end - at == 1)
            return false;
        wanted = h * shrink_by(worst, cluster_of(c)[k].order);
        for (int i = 0; i < n; i++)
            wish[i] = off[i] > 1 ? smaller(wish[i], wanted) : wish[i];
    }
}

/* Voltages of a cluster within its step, by their place in the cluster. */
static const double *values_at(const nh_circuit *c, int k, nh_time t, double *out) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    for (int i = 0; i < d->nodes + d->coils + d->rails; i++)
        out[i] = value_at(c, k, d->at + i, t);
    return out;
}

/* V s at position p between two moments, with a and b V at these. */
static double area_of(const nh_circuit *c, int k, int p, nh_time from, nh_time to, double a, double b) {
    const cluster_state *s = &cluster_of(c)[k];
    double h = seconds(from, to);
    if (from == s->at && to == s->end)
        return h * ((a + b) / 2 - bow(c, s, p, h) * (h * h / 6));
    return s->end == NH_NEVER ? a * h : (a + b + 4 * value_at(c, k, p, from + (to - from) / 2)) / 6 * h;
}

/* Nets on the way from one moment to another. `a` and `b` hold the voltages of the
 * cluster at these. */
static void follow_nets(nh_circuit *c, int k, nh_time from, nh_time to, const double *a, const double *b) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    for (int i = 0; i < d->nodes; i++) {
        int p = d->at + i, net = nh_design.net_of[p];
        if (net >= 0)
            follow_net(c, k, p, net, from, to, a[i], b[i], area_of(c, k, p, from, to, a[i], b[i]));
    }
    for (int i = d->nodes + d->coils; d->still < NH_STILL && i < d->nodes + d->coils + d->rails; i++) {
        hearsay *q = &hearsay_of(c)[d->at + i];
        q->whole += area_of(c, k, d->at + i, from, to, a[i], b[i]);
        q->at = to;
    }
}

/* What goes through the protection of a pin between two moments of a step, whole seconds
 * long. It goes in a straight line, from or to the point where the protection turns. */
static void count_clamp_step(const nh_circuit *c, const cluster_state *s, int pin, double whole, nh_time from,
                             nh_time to) {
    pin_state *p = &pin_of(c)[pin];
    double a = seconds(s->at, from), b = seconds(s->at, to), start = 0, end = whole;
    if (whole > 0 && (p->clamp == 0) != (p->clamp_next == 0)) {
        double turn = whole * turn_of_guard(c, &nh_design.pin[pin]);
        start = p->clamp == 0 && turn < whole ? turn : 0;
        end = p->clamp == 0 ? whole : turn;
    }
    double rate = whole > 0 ? (p->clamp_next - p->clamp) / (end - start) : 0;
    double early = larger(a, start), late = smaller(b, end);
    if (whole == 0)
        late = b;
    if (late <= early) {
        count_clamp(p, 0, 0, 0, to);
        return;
    }
    double h = late - early, first = p->clamp + rate * (early - start), last = first + rate * h, rise = rate * SLOW_LAG;
    double low = last - rise - (first - rise) * decay(h * (1 / SLOW_LAG));
    count_clamp(p, larger(first, last), (first + last) / 2 * h, low * decay((b - late) * (1 / SLOW_LAG)), to);
}

/* What happens above the supplies and in the protection of the pins. */
static void follow_pins(nh_circuit *c, int k, nh_time from, nh_time to, const double *a, const double *b) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    const cluster_state *s = &cluster_of(c)[k];
    double whole = s->end == NH_NEVER ? 0 : seconds(s->at, s->end);
    for (int i = d->pins; i < d->pins + d->pin_count; i++) {
        int pin = nh_design.cluster_pins[i];
        const nh_pin_def *q = &nh_design.pin[pin];
        pin_state *p = &pin_of(c)[pin];
        if (q->supplied) {
            int at = q->at - d->at, high = q->high - d->at;
            double over = q->high ? larger(a[at] - a[high], b[at] - b[high]) : larger(a[at], b[at]);
            p->over = larger(p->over, over);
        }
        if (s->clamped && i < d->pins + d->guarded && (p->clamp != 0 || (whole > 0 && p->clamp_next != 0)))
            count_clamp_step(c, s, pin, whole, from, to);
    }
}

/* Measures a cluster that is solved in steps, or rests, up to a time that is not
 * after the end of its step. */
/* Within a step currents are parabolas and the shaft goes on evenly: Simpson's rule. */
static void count_motors(nh_circuit *c, int k, nh_time from, nh_time to) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    for (int i = d->elements; nh_design.motors && i < d->elements + d->element_count; i++) {
        const nh_element_def *e = &nh_design.element[i];
        if (e->kind != NH_PMSM && e->kind != NH_DCMOTOR)
            continue;
        double middle = torque_at(c, e, from + (to - from) / 2);
        motor_of(c)[e->slot].impulse +=
            seconds(from, to) / 6 * (torque_at(c, e, from) + 4 * middle + torque_at(c, e, to));
    }
}

/* ---------------------------------------------------- volts and amperes at once */

/* W below which nobody asks what a transistor bears. */
#define NO_STRAIN 1e-3

/* The windows of one width that end at the edges first .. last, while its transistor gets so many J and J V in each ps
 * from `from` on, when it had `joules` and `weighed`. */
static void close_windows(strain_state *s, int w, uint64_t first, uint64_t last, nh_time from, double joules,
                          double weighed, double watts, double volts) {
    const nh_time slice = (nh_time)NH_NARROWEST / SLICES << w;
    for (uint64_t n = first; n <= last; n++) {
        double got = watts * (double)(n * slice - from), j = joules + got, q = weighed + got * volts;
        double *was = &s->width[w].joules[n % SLICES], *was_weighed = &s->width[w].weighed[n % SLICES];
        double most = j - *was;
        if (most > s->width[w].most) {
            s->width[w].most = most;
            s->width[w].volts = (q - *was_weighed) / most;
            s->width[w].from = n >= SLICES ? (n - SLICES) * slice : 0;
        }
        *was = j;
        *was_weighed = q;
    }
}

/* All windows inside of a stretch are alike, so of a long one only the first are looked at, and the last edges are
 * noted. */
static void pass_edges(strain_state *s, int w, uint64_t first, uint64_t last, nh_time from, double joules,
                       double weighed, double watts, double volts) {
    if (last < first + 2 * SLICES) {
        close_windows(s, w, first, last, from, joules, weighed, watts, volts);
        return;
    }
    close_windows(s, w, first, first + SLICES, from, joules, weighed, watts, volts);
    const nh_time slice = (nh_time)NH_NARROWEST / SLICES << w;
    for (uint64_t n = last - SLICES + 1; n <= last; n++) {
        double got = watts * (double)(n * slice - from);
        s->width[w].joules[n % SLICES] = joules + got;
        s->width[w].weighed[n % SLICES] = weighed + got * volts;
    }
}

/* It gets `watts` at `volts` between two moments, and nothing since the last time. */
static void strain(strain_state *s, nh_time from, nh_time to, double watts, double volts) {
    double each = watts * 1e-12;
    for (int w = 0; w < NH_WIDTHS; w++) {
        const nh_time slice = (nh_time)NH_NARROWEST / SLICES << w;
        uint64_t before = from / slice, last = to / slice;
        if (before > s->width[w].edge)
            pass_edges(s, w, s->width[w].edge + 1, before, from, s->joules, s->weighed, 0, 0);
        if (last > before)
            pass_edges(s, w, before + 1, last, from, s->joules, s->weighed, each, volts);
        s->width[w].edge = last;
    }
    s->joules += each * (double)(to - from);
    s->weighed += each * (double)(to - from) * volts;
}

/* What the channel turns into heat, and V from drain to source. `at` are the voltages of a cluster from its first
 * position on. */
static double channel_watts(const nh_circuit *c, int fet, const double *at, double *volts) {
    const nh_element_def *e = &nh_design.element[fet];
    const int first = nh_design.cluster[e->cluster].at;
    double v[3], sign = e->kind == NH_NMOS ? 1 : -1;
    for (int i = 0; i < 3; i++)
        v[i] = e->at[i] == 0 ? 0 : at[e->at[i] - first];
    double vds = sign * (v[0] - v[2]);
    int side = 0;
    nh_plane p = nh_channel((const nh_fet *)(card_of(c) + e->card), sign * (v[1] - v[2]), vds, &side);
    *volts = fabs(vds);
    return fabs((p.g1 * sign * (v[1] - v[2]) + p.g2 * vds + p.k) * vds);
}

/* A bridge that stands for its mean shows no edges, and what its transistors carry is not in their channels. */
static void strain_all(nh_circuit *c, int k, nh_time from, nh_time to, const double *a, const double *b) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    for (int i = d->strains; i < d->strains + d->strain_count; i++) {
        const nh_strain_def *e = &nh_design.strain[i];
        int pair = nh_design.element[e->element].pair;
        if (pair >= 0 && pair_of(c)[pair].hertz != 0)
            continue;
        double v0, v1, w0 = channel_watts(c, e->element, a, &v0),
                       w1 = a == b ? (v1 = v0, w0) : channel_watts(c, e->element, b, &v1);
        if (w0 + w1 < 2 * NO_STRAIN)
            continue;
        strain(&strain_of(c)[i], from, to, (w0 + w1) / 2, (w0 * v0 + w1 * v1) / (w0 + w1));
    }
}

static void count_steps(nh_circuit *c, int k, nh_time to) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    cluster_state *s = &cluster_of(c)[k];
    nh_time from = s->counted;
    if (to <= from)
        return;
    for (int i = d->shared; c->crests && i < d->shared + d->shared_count; i++)
        catch_crest(c, gauge_index(nh_design.shared_meters[i]), to);
    if (s->fed)
        catch_crest(c, supply_gauge(), to);
    int all = d->nodes + d->coils + d->rails;
    double early[all + 1], late[all + 1];
    const double *a = x_of(c) + d->at, *b = s->end == NH_NEVER ? a : y_of(c) + d->at;
    if (s->end != NH_NEVER && from > s->at)
        a = values_at(c, k, from, early);
    if (s->end != NH_NEVER && to < s->end)
        b = values_at(c, k, to, late);
    passage w = passage_of(seconds(from, to));
    if (from == s->at && to == s->end)
        count_step(c, k, &w);
    else
        count_piece(c, k, d->meters, d->meter_count - d->rails, &w, from, to);
    for (int p = d->at; s->fed && p < d->at + d->nodes; p++)
        if (nh_design.net_of[p] >= 0)
            count_piece(c, k, source_meter(nh_design.net_of[p]), 2, &w, from, to);
    follow_nets(c, k, from, to, a, b);
    follow_pins(c, k, from, to, a, b);
    for (int i = d->watches; i < d->watches + d->watch_count; i++)
        doubt(c, i, from, a[nh_design.watch[i].at - d->at], b[nh_design.watch[i].at - d->at]);
    count_motors(c, k, from, to);
    if (d->strain_count > 0 && !c->ahead)
        strain_all(c, k, from, to, a, b);
    s->counted = to;
    note_draw(c, to);
}

/* What the meters show at the end of the step is what they show now. */
static void accept_readings(nh_circuit *c, int k) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    cluster_state *s = &cluster_of(c)[k];
    s->row = c->meters - s->row;
    if (!s->clamped)
        return;
    s->clamped = false;
    for (int i = d->pins; i < d->pins + d->guarded; i++) {
        pin_state *p = &pin_of(c)[nh_design.cluster_pins[i]];
        p->clamp = p->clamp_next;
        s->clamped |= p->clamp != 0;
    }
}

/* Charges that went through n meters within the step. */
static inline void keep_charges(int n, double back, double per_rate, const double *restrict next,
                                double *restrict last) {
    IN_PAIRS
    for (int i = 0; i < n; i++)
        last[i] = (next[i] + back * last[i]) * per_rate;
}

/* What the meters of a cluster have to remember of the step. */
static void keep_readings(nh_circuit *c, int k) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    const cluster_state *s = &cluster_of(c)[k];
    double back = s->back, per_rate = 1 / s->rate, *last = last_of(c);
    const double *now = now_of(c, s), *next = next_of(c, s);
    int powers = d->meters + d->currents, draws = d->meters + d->meter_count - d->rails;
    keep_charges(d->currents, back, per_rate, next + d->meters, last + d->meters);
    for (int m = powers; m < d->meters + d->summed; m++)
        last[m] = now[m];
    keep_charges(d->rails, back, per_rate, next + draws, last + draws);
    for (int p = d->at; s->fed && p < d->at + d->nodes; p++)
        if (nh_design.net_of[p] >= 0) {
            int m = source_meter(nh_design.net_of[p]);
            keep_charges(2, back, per_rate, next + m, last + m);
        }
}

static inline void shift(int n, double *restrict x2, double *restrict x1, double *restrict x,
                         const double *restrict y) {
    IN_PAIRS
    for (int i = 0; i < n; i++) {
        x2[i] = x1[i];
        x1[i] = x[i];
        x[i] = y[i];
    }
}

/* From drain to source, or from source to drain where holes flow, without the diode beside the channel. */
static double channel_amps(const nh_circuit *c, int fet, const double *at) {
    const nh_element_def *e = &nh_design.element[fet];
    double sign = e->kind == NH_NMOS ? 1 : -1, source = at[e->at[2]];
    double vgs = sign * (at[e->at[1]] - source), vds = sign * (at[e->at[0]] - source);
    int side = 0;
    nh_plane p = nh_channel((const nh_fet *)(card_of(c) + e->card), vgs, vds, &side);
    return p.g1 * vgs + p.g2 * vds + p.k;
}

/* Whether transistors one above the other conduct at the end of the step at the same time. What the
 * lower one takes out of a coil or gives to it goes through one of them only. */
static void watch_stacks(nh_circuit *c, int k, nh_time from, nh_time to) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    const double *y = y_of(c);
    for (int i = d->stacks; i < d->stacks + d->stack_count; i++) {
        const int *fet = nh_design.stack[i].fet;
        const nh_element_def *high = &nh_design.element[fet[0]], *low = &nh_design.element[fet[1]];
        stack_state *s = &stack_of(c)[i];
        double amps = larger(smaller(channel_amps(c, fet[0], y), channel_amps(c, fet[1], y)), 0);
        double top = y[high->at[high->kind == NH_NMOS ? 0 : 2]], bottom = y[low->at[low->kind == NH_NMOS ? 2 : 0]];
        if (s->amps <= CROSSES) {
            s->lone = from;
            s->coulombs = 0;
        }
        if (amps > CROSSES || s->amps > CROSSES) {
            s->count += s->amps <= CROSSES || s->count == 0;
            double charge = (s->amps + amps) / 2 * seconds(from, to), lasts = seconds(s->lone, to);
            s->coulombs += charge;
            s->joules += charge * larger(top - bottom, 0);
            if (lasts > s->longest) {
                s->longest = lasts;
                s->amps_then = s->coulombs / lasts;
            }
        }
        s->amps = amps;
    }
}

/* The end of the step solved ahead becomes the last point. */
static void accept(nh_circuit *c, int k) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    cluster_state *s = &cluster_of(c)[k];
    int unknown = d->nodes + d->coils;
    count_work(c, k, STEP_WORK + d->meter_count);
    count_steps(c, k, s->end);
    keep_readings(c, k);
    watch_stacks(c, k, s->at, s->end);
    s->slip = 0;
    const double *x = x_of(c), *y = y_of(c), h = seconds(s->at, s->end);
    s->still = true;
    for (int p = d->at; p < d->at + d->nodes; p++) {
        double move = y[p] - x[p], before = x[p] - x1_of(c)[p];
        s->still &= fabs(move) < d->still;
        if (s->jumped && fabs(move) * s->span1 > SPED_UP * fabs(before) * h)
            set_ahead(c, p, 0);
        leave_level(c, p, x[p], move > NH_STILL ? 1 : move < -NH_STILL ? -1 : 0, s->jumped);
        if (d->watch_count)
            set_ahead(c, p, way_ahead(move, h, before, s->span1));
    }
    s->jumped = false;
    for (int p = d->at + d->nodes; p < d->at + unknown; p++)
        s->still &= fabs(y[p] - x[p]) * coil_ohms(c, p) < d->still;
    shift(unknown + d->rails, x2_of(c) + d->at, x1_of(c) + d->at, x_of(c) + d->at, y + d->at);
    for (int i = d->stores; i < d->stores + d->store_count; i++) {
        /* What a spark has disconnected keeps its charge and takes none. */
        if (c->injections && card_of(c)[nh_design.element[nh_design.store[i]].card] == 0) {
            took_of(c)[i] = 0;
            continue;
        }
        inner_of(c)[i] = inner_next_of(c)[i];
        took_of(c)[i] = took_next_of(c)[i];
    }
    for (int p = d->at; s->fed && p < d->at + d->nodes; p++) {
        int net = nh_design.net_of[p];
        if (net < 0 || injection_of(c)[net].what.kind != NH_INJ_DISCHARGE)
            continue;
        injection_of(c)[net].inner = injection_of(c)[net].inner_next;
        injection_of(c)[net].took = injection_of(c)[net].took_next;
    }
    accept_readings(c, k);
    for (int i = first_tap(k); i < past_tap(k); i++) {
        tap_state *q = &tap_of(c)[i];
        double v = x[nh_design.tap[i].at], lost = q->step + q->answer * v;
        q->last = lost + q->joint;
        q->lost += lost;
    }
    s->span2 = s->span1;
    s->span1 = seconds(s->at, s->end);
    s->at = s->end;
    s->end = NH_NEVER;
    /* Only the second one starts where everything has followed and tells which way it goes on. */
    s->glides -= s->glides > 0;
    s->order += s->glides == 0 && s->order < 2;
    s->fresh++;
}

/* What comes next has nothing to do with the points before. */
static void start_anew(cluster_state *s) {
    s->order = s->fresh = s->glides = 0;
    s->glide = 0;
    s->patience = s->skipped = 0;
    s->rest = s->still = false;
}

/* The arcs of a cluster at its last point: those that have too little current left are out. */
static void burn(nh_circuit *c, int k) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    cluster_state *s = &cluster_of(c)[k];
    double now = seconds(0, s->at);
    bool out = false;
    for (int i = d->elements; i < d->elements + d->element_count; i++) {
        const nh_element_def *e = &nh_design.element[i];
        nh_throttle *q = (nh_throttle *)(card_of(c) + e->card);
        if (!has_arc(c, e))
            continue;
        const double *x = x_of(c);
        if (goes_out(q, (e->at[0] ? x[e->at[0]] : 0) - (e->at[1] ? x[e->at[1]] : 0), now)) {
            q->arc = 0;
            out = true;
        } else {
            s->still = false;
        }
    }
    if (out) {
        start_anew(s);
        s->jumped = true;
        s->changed = s->at;
        examine(c, k);
    }
}

static void accept_group(nh_circuit *c, int k) {
    nh_time from = cluster_of(c)[k].at;
    for (int i = 0; i < group_size(c, k); i++)
        accept(c, member(c, k, i));
    /* What a supply draws from another through a cable, step by step: only the last one is remembered. */
    const nh_cluster_def *d = &nh_design.cluster[k];
    for (int p = first_rail(k); is_supply(k) && p < first_rail(k) + d->rails; p++)
        settle_rail(c, p, from, cluster_of(c)[k].at, last_of(c)[draw_meter(d, p)]);
    for (int i = 0; i < group_size(c, k); i++)
        if (cluster_of(c)[member(c, k, i)].arcs)
            burn(c, member(c, k, i));
}

/* Lets the points before the last one lie on a level line, on which a cluster
 * that rested goes on when its surroundings move a little. */
static void flatten(nh_circuit *c, int k) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    cluster_state *s = &cluster_of(c)[k];
    double *x = x_of(c), *x1 = x1_of(c), *x2 = x2_of(c), *last = last_of(c);
    const double *now = now_of(c, s);
    for (int p = d->at; p < d->at + d->nodes + d->coils + d->rails; p++)
        x1[p] = x2[p] = x[p];
    for (int i = d->stores; i < d->stores + d->store_count; i++)
        took_of(c)[i] = 0;
    for (int m = d->meters; m < d->meters + d->meter_count; m++)
        last[m] = is_curved(m) ? now[m] : now[m] * s->span1;
    for (int p = d->at; s->fed && p < d->at + d->nodes; p++)
        for (int net = nh_design.net_of[p], i = 0; net >= 0 && i < 2; i++)
            last[source_meter(net) + i] = now[source_meter(net) + i] * s->span1;
    for (int i = first_tap(k); i < past_tap(k); i++) {
        tap_state *q = &tap_of(c)[i];
        q->last = (q->assumed + q->joint / REST_SECONDS) * s->span1;
    }
    s->span2 = s->span1;
    s->order = 2;
}

/* Voltage of a supply node at the end of its step solved ahead. */
static double supply_goal(const nh_circuit *c, int tap) {
    int u = nh_design.tap[tap].cluster;
    return value_at(c, u, nh_design.tap[tap].at, NH_NEVER);
}

/* Charge that still has to leave a tap within the next millisecond. */
static double due_soon(const tap_state *q) {
    return fabs(q->known - left_of(q->known, q->known_delay, 1e-3)) + fabs(q->late);
}

/* Whether the supplies follow the currents out of them without overshoot. Then they stay
 * between two voltages while these stay between two values. */
static bool is_plain(const nh_circuit *c, int u) {
    const nh_cluster_def *d = &nh_design.cluster[u];
    return !supply_of(c)[u].joined && d->nodes > 0 && d->coils == 0 && cluster_of(c)[u].guards == 0;
}

/* Whether what is drawn from a tap changes by itself. */
static bool is_sloping(const nh_circuit *c, int u) {
    bool found = false;
    for (int i = first_tap(u); i < past_tap(u); i++)
        found |= tap_of(c)[i].slope != 0 || tap_of(c)[i].assumed_slope != 0;
    return found;
}

static bool starts_calm(nh_circuit *c, int u);

/* Whether the supplies of a cluster are, half a band aside, where their step ends. */
static bool has_steady_supplies(const nh_circuit *c, int k) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    nh_time t = cluster_of(c)[k].at;
    for (int p = d->at + d->nodes + d->coils; p < d->at + d->nodes + d->coils + d->rails; p++) {
        int tap = nh_design.tap_of[p];
        if (fabs(supply_goal(c, tap) - supply_ahead(c, tap, t)) > c->band / 2)
            return false;
    }
    return true;
}

/* Whether a group that hardly moves stays where it is while the supplies stay where
 * they are now. If so its meters show the currents that go on for ever. */
static bool rests(nh_circuit *c, int k) {
    cluster_state *s = &cluster_of(c)[k];
    int n = group_size(c, k);
    for (int i = 0; i < n; i++) {
        const cluster_state *q = &cluster_of(c)[member(c, k, i)];
        if (!q->still || q->busy || q->driven || q->order == 0 || q->slip > 0.99 * NAP_VOLTS)
            return false;
    }
    if (!has_steady_supplies(c, k))
        return false;
    s->asked = smaller(s->asked, s->step);
    if (s->skipped < s->patience && s->step < 2 * s->asked) {
        s->skipped++;
        return false;
    }
    for (int i = first_tap(k); i < past_tap(k); i++) {
        const tap_state *q = &tap_of(c)[i];
        if (due_soon(q) > (is_plain(c, k) ? SOON : NEGLIGIBLE) * q->limit)
            return false;
    }
    /* They stay for ever only if the windows say so. */
    bool quiet = !is_supply(k) || !is_sloping(c, k) || starts_calm(c, k);
    for (int i = first_tap(k); i < past_tap(k); i++) {
        tap_state *q = &tap_of(c)[i];
        q->step = REST_SECONDS * q->assumed;
        q->answer = 0;
    }
    const double *x = x_of(c), *y = y_of(c);
    quiet = quiet && solve_group(c, k, after(s->at, REST_SECONDS), true, AS_THEY_ARE, x);
    for (int i = 0; quiet && i < n; i++) {
        const nh_cluster_def *m = &nh_design.cluster[member(c, k, i)];
        for (int p = m->at; quiet && p < m->at + m->nodes + m->coils; p++)
            quiet = fabs(y[p] - x[p]) * (p < m->at + m->nodes ? 1 : coil_ohms(c, p)) < m->still;
    }
    s->skipped = 0;
    s->asked = s->step;
    s->patience = quiet ? 0 : s->patience < MOST_PATIENCE ? 2 * s->patience + 1 : MOST_PATIENCE;
    s->nap = NH_NEVER;
    for (int i = 0; quiet && i < n; i++) {
        const nh_cluster_def *m = &nh_design.cluster[member(c, k, i)];
        plan_nap(c, member(c, k, i));
        s->nap = earlier(s->nap, cluster_of(c)[member(c, k, i)].nap);
        accept_readings(c, member(c, k, i));
        for (int p = m->at + m->nodes + m->coils; p < m->at + m->nodes + m->coils + m->rails; p++)
            x_of(c)[p] = y[p];
    }
    return quiet;
}

/* In a short step the low-pass goes only a short way towards its input. */
static void bound_meter(nh_circuit *c, int k, int m) {
    const cluster_state *s = &cluster_of(c)[k];
    double low = fabs(low_of(c)[s->low_row + m]), input = fabs(now_of(c, s)[m]), way = 1;
    if (s->end != NH_NEVER) {
        /* A parabola goes beyond its ends by less than 3/2 of what its mean is off. */
        course p = course_of(c, s, m, s->at, s->end);
        input = larger(input, fabs(p.b)) + 1.5 * fabs(p.mean - (p.a + p.b) / 2);
        way = smaller(1, seconds(s->counted, s->end) * (1 / LAG));
    }
    gauge_state *q = &gauge_of(c)[gauge_index(m)];
    double before = q->tops;
    set_top(c, m, input > low ? low + (input - low) * way : low);
    if (q->tops <= before || !is_stirred(q, s->at) || q->bound + q->tops <= q->peak * NOTABLE)
        return;
    /* Nets on their way can make a peak now that they could not before. */
    set_clock(c, s->at);
    open_gauge(c, gauge_index(m));
    close_gauge(c, gauge_index(m));
}

/* Limits what the meters of a cluster that share their gauge with others can show
 * until it is planned again. */
static void bound_steps(nh_circuit *c, int k) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    for (int i = d->shared; i < d->shared + d->shared_count; i++)
        bound_meter(c, k, nh_design.shared_meters[i]);
    for (int p = d->at; cluster_of(c)[k].fed && p < d->at + d->nodes; p++)
        if (nh_design.net_of[p] >= 0)
            bound_meter(c, k, source_meter(nh_design.net_of[p]));
}

/* Announces the currents of the step solved ahead: the charge exactly, and a slope
 * where that makes a difference in between. */
static void tell_steps(nh_circuit *c, int k) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    const cluster_state *s = &cluster_of(c)[k];
    double h = s->end == NH_NEVER ? 0 : seconds(s->at, s->end);
    for (int p = d->at + d->nodes + d->coils; p < d->at + d->nodes + d->coils + d->rails; p++) {
        int m = draw_meter(d, p);
        double amps = now_of(c, s)[m], slope = 0;
        if (h > 0) {
            double rise = next_of(c, s)[m] - amps;
            if (h > LEAST_SLOPE && fabs(rise) * h > NEGLIGIBLE * tap_of(c)[nh_design.tap_of[p]].limit)
                slope = rise / h;
            amps = step_charge(c, s, m) / h - slope * h / 2;
        }
        tell(c, p, s->at, amps, slope, 0, 0);
    }
}

/* ------------------------------------------------ bringing clusters to a time */

static void mark(nh_circuit *c, int k) {
    if (cluster_of(c)[k].stale)
        return;
    for (int i = 0; i < group_size(c, k); i++) {
        cluster_of(c)[member(c, k, i)].stale = true;
        set_due(c, cluster_leaf(member(c, k, i)), NH_NEVER);
    }
    if (is_supply(k))
        supply_of(c)[k].calm = false;
    else
        stale_of(c)[c->stale_count++] = k;
    for (int i = first_tap(k); i < past_tap(k); i++)
        set_tap_due(c, i);
}

/* Solves from the last point to t, which lies within the step solved ahead. Where the
 * supplies rested, only the mean of what they gave is known: it is what the step ends
 * with. */
static void solve_to(nh_circuit *c, int k, nh_time t) {
    cluster_state *s = &cluster_of(c)[k];
    double guess[nh_design.positions], h = seconds(s->at, t);
    for (int i = 0; i < group_size(c, k); i++) {
        const nh_cluster_def *d = &nh_design.cluster[member(c, k, i)];
        for (int p = d->at; p < d->at + d->nodes + d->coils; p++)
            guess[p] = value_at(c, member(c, k, i), p, t);
    }
    bool rested = is_supply(k) && supply_of(c)[k].eased, whole = !is_supply(k) || rested || foreseeable(c, k, h) == h;
    if (is_supply(k))
        reckon(c, k, t);
    if (whole && solve_group(c, k, t, rested || s->order == 0, AS_FORESEEN, guess)) {
        for (int i = 0; i < group_size(c, k); i++)
            cluster_of(c)[member(c, k, i)].end = t;
        s->even = rested;
        accept_group(c, k);
        s->even = false;
        return;
    }
    while (s->at < t && !c->failed)
        if (step_ahead(c, k, t))
            accept_group(c, k);
        else
            no_solution(c, k);
}

/* Moves the last point of a signal cluster on its own to t, with everything that is
 * counted and drawn until then. What was solved ahead is gone. */
static void bring(nh_circuit *c, int k, nh_time t) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    cluster_state *s = &cluster_of(c)[k];
    int first = d->at + d->nodes + d->coils;
    nh_time from = s->at;
    if (s->several) {
        bring_modes(c, k, t);
        return;
    }
    if (s->closed) {
        count_closed(c, k, t);
        set_clock(c, t);
        look_back(c, gains_of(c, k, s->form), form_now(c, k)->gains);
        s->off *= s->left;
        x_of(c)[d->at] = s->goal + s->off;
        set_ahead(c, d->at, -s->off);
        s->at = t;
        for (int p = first; p < first + d->rails; p++)
            settle_decline(c, p, from, t, piece_of(c)[p].swing * s->left);
        return;
    }
    bool resting = s->end == NH_NEVER;
    if (resting) {
        count_steps(c, k, t);
        drain(c, k, t);
        s->at = t;
    } else if (t == s->end) {
        accept(c, k);
        if (s->arcs)
            burn(c, k);
    } else if (t > from) {
        solve_to(c, k, t);
    }
    s->end = NH_NEVER;
    for (int p = first; t > from && p < first + d->rails; p++) {
        int m = draw_meter(d, p);
        settle_rail(c, p, from, t, resting ? now_of(c, s)[m] * seconds(from, t) : last_of(c)[m]);
    }
}

/* From its last point on, which is that of the supplies as well, a cluster goes its own
 * way again. */
static void leave(nh_circuit *c, int k) {
    int u = nh_design.cluster[k].home;
    int n = 0;
    for (int i = 0; i < supply_of(c)[u].joined; i++)
        if (members_of(c, u)[i] != k)
            members_of(c, u)[n++] = members_of(c, u)[i];
    supply_of(c)[u].joined = n;
    if (n == 0)
        forget_answers(c, u);
    cluster_of(c)[k].joined = false;
    stale_of(c)[c->stale_count++] = k;
}

/* Something in the cluster changes at once. */
static void jump(nh_circuit *c, int k) {
    start_anew(&cluster_of(c)[k]);
    cluster_of(c)[k].jumped = true;
    cluster_of(c)[k].changed = cluster_of(c)[k].at;
    if (is_supply(k))
        supply_of(c)[k].eased = false;
    if (cluster_of(c)[k].joined)
        leave(c, k);
}

/* --------------------------------------------------------- supply cluster */

/* Loads that lie on a supply node are not part of any solver. What they draw is steady in
 * between. */
static void count_load(nh_circuit *c, int i, nh_time t) {
    const nh_load_def *d = &nh_design.load[i];
    load_state *q = &load_of(c)[i];
    if (d->tap < 0 || t <= q->counted)
        return;
    double h = seconds(q->counted, t);
    if (d->amps >= 0)
        ever_of(c)[d->amps] += reading_of(c)[d->amps] * h;
    ever_of(c)[d->heat] += reading_of(c)[d->heat] * h;
    q->counted = t;
}

static void set_load_meter(nh_circuit *c, int m, double now, nh_time t) {
    int g = gauge_index(m);
    double more = exactly(now) - exactly(reading_of(c)[m]);
    reading_of(c)[m] = now;
    if (more == 0 || g < 0)
        return;
    set_clock(c, t);
    gauge_state *q = open_gauge(c, g);
    q->steady += more;
    q->slow -= more * c->per_fade;
    close_gauge(c, g);
}

/* The load draws what is asked, or less from a supply that is almost gone. */
static void set_load(nh_circuit *c, int i, nh_time t) {
    const nh_load_def *d = &nh_design.load[i];
    load_state *q = &load_of(c)[i];
    double volts = tap_of(c)[d->tap].seen, share = nh_awake(1 / LOAD_VOLTS, volts), amps;
    amps = q->asked * (share > 1 ? 1 : share < 0 ? 0 : share);
    if (amps != q->amps) {
        draw(c, d->tap, t, amps - q->amps, 0, 0);
        tap_of(c)[d->tap].kicks++;
        set_tap_due(c, d->tap);
    }
    q->amps = amps;
    if (d->amps >= 0)
        set_load_meter(c, d->amps, amps, t);
    set_load_meter(c, d->heat, amps * volts, t);
}

/* From time t on the cluster of a copy of a tap reckons with v volts there. One that takes steps
 * looks for itself. */
static void raise_copy(nh_circuit *c, int p, double v, nh_time t) {
    int k = nh_design.cluster_of[p];
    if (!cluster_of(c)[k].closed || sleeps_on(c, k, p, v, t))
        return;
    if (!cluster_of(c)[k].stale)
        bring(c, k, t);
    stand_still(c, p, t);
    x_of(c)[p] = v;
    spoil_forms(c, k);
    mark(c, k);
}

/* From time t on everybody reckons with v volts on a tap. */
static void publish(nh_circuit *c, int i, double v, nh_time t) {
    const nh_tap_def *d = &nh_design.tap[i];
    for (int j = d->loads; j < d->loads + d->load_count; j++)
        count_load(c, nh_design.tap_loads[j], t);
    tap_of(c)[i].seen = tap_of(c)[i].told = v;
    for (int j = d->loads; j < d->loads + d->load_count; j++)
        set_load(c, nh_design.tap_loads[j], t);
    for (int j = d->copies; j < d->copies + d->copy_count; j++)
        raise_copy(c, nh_design.tap_copies[j], v, t);
}

/* How far off a supply may be with which a cluster reckons: for a pin that tells small voltages
 * apart no more than these. */
static double band_of(const nh_circuit *c, int k) {
    double still = nh_design.cluster[k].still;
    return still < NH_STILL ? smaller(c->band, larger(LEAST_BAND, FINER * still)) : c->band;
}

/* Whether somebody reads small voltages in a cluster whose copies of the supplies have to be as fine:
 * a net alone is put right when it is read, see follow_supplies(). */
static bool is_told_finely(int k) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    return d->still < NH_STILL && !(d->simple && d->nodes == 1);
}

/* And the least of them on a tap, or 0. */
static double fine_band(const nh_circuit *c, int i) {
    const nh_tap_def *d = &nh_design.tap[i];
    double least = 0;
    for (int j = d->copies; j < d->copies + d->copy_count; j++) {
        int k = nh_design.cluster_of[nh_design.tap_copies[j]];
        if (is_told_finely(k))
            least = least > 0 ? smaller(least, band_of(c, k)) : band_of(c, k);
    }
    return least;
}

/* Those with such a pin hear of what is too little for the others. */
static void tell_fine(nh_circuit *c, int i, double v, nh_time t) {
    const nh_tap_def *d = &nh_design.tap[i];
    tap_state *q = &tap_of(c)[i];
    if (fabs(v - q->told) <= q->fine / 2)
        return;
    q->told = v;
    for (int j = d->copies; j < d->copies + d->copy_count; j++) {
        int p = nh_design.tap_copies[j], k = nh_design.cluster_of[p];
        if (is_told_finely(k))
            raise_copy(c, p, v, t);
    }
}

/* How far off the voltages may be with which everybody reckons. Supplies at rest are
 * known as well as they stay where they are. */
static double nearness(const nh_circuit *c, int u) {
    return !cluster_of(c)[u].rest ? c->band / 2
           : supply_of(c)[u].calm ? larger(NH_STILL, supply_of(c)[u].swing / 2)
                                  : NH_STILL;
}

/* For so long nobody beyond a coil sees that one end of it has jumped by so many volts. */
static double unseen(double henries, double volts) {
    return smaller(STAIR_SECONDS, STAIR_AMPS * henries / at_least(fabs(volts), 1e-9));
}

static void supply_to(nh_circuit *c, int u, nh_time t);

/* How far off the cluster of a copy may be about its supply at time t. What it has taken since its last point is wrong
 * by that times its conductance, and the supply gets it back at once when the two meet: for a millivolt behind a diode
 * of a few siemens, after 130 us, half a microcoulomb. That may be no more than what may be missing from the supply
 * before it has to know. What is still to come counts for nothing: the supply reckons with the answer to its step, and
 * two that called each other for it at the same moment would never come to an end. */
static double bearable(const nh_circuit *c, int p, nh_time t) {
    const cluster_state *s = &cluster_of(c)[nh_design.cluster_of[p]];
    const tap_state *q = &tap_of(c)[nh_design.tap_of[p]];
    double lost = t > s->at ? piece_of(c)[p].later * seconds(s->at, t) : 0;
    return q->farads < BALANCED_FARADS || lost * c->band <= q->limit ? c->band : larger(q->limit / lost, NH_STILL);
}

/* Clusters that are solved in steps follow the supply by themselves, unless it
 * goes another way than they thought. Those at rest know only what they are told. */
static void warn_followers(nh_circuit *c, int i, nh_time t) {
    int u = nh_design.tap[i].cluster;
    const nh_tap_def *d = &nh_design.tap[i];
    for (int j = d->copies; j < d->copies + d->copy_count; j++) {
        int p = nh_design.tap_copies[j], k = nh_design.cluster_of[p];
        const cluster_state *s = &cluster_of(c)[k];
        if (s->closed || s->stale || s->joined)
            continue;
        double thought = s->rest ? x_of(c)[p] : y_of(c)[p];
        double now = s->rest ? supply_goal(c, i) : value_at(c, u, d->at, s->end);
        /* Who tells microvolts apart across a resistor has one end of it here. */
        double still = nh_design.cluster[k].still, near = s->rest ? nearness(c, u) : c->band;
        if (s->rest && still < NH_STILL / 2)
            near = smaller(near, still);
        if (!s->rest)
            near = smaller(near, bearable(c, p, t));
        if (fabs(thought - now) <= smaller(near, band_of(c, k)))
            continue;
        if (is_supply(k)) {
            supply_to(c, k, t);
            cluster_of(c)[k].rest = false;
        } else {
            bring(c, k, t);
            cluster_of(c)[k].rest = false;
            mark(c, k);
        }
    }
}

/* What a copy of a tap is going to draw: its present current and slope, and when
 * that ends. */
static nh_time piece_end(const nh_circuit *c, int p) {
    const cluster_state *s = &cluster_of(c)[nh_design.cluster_of[p]];
    return s->closed ? s->piece : s->end;
}

/* Charge that a capacitor of the supply cluster takes up within h seconds for each
 * volt, F. What lies behind series resistance needs its time. */
static double store_takes(const nh_circuit *c, const nh_element_def *e, double h) {
    const nh_store *store = (const nh_store *)(card_of(c) + e->card);
    double u = inner_of(c)[e->slot] * store->per_half;
    double farads = store->farads * (store->floor + (1 - store->floor) / (1 + u * u));
    return farads * h / (h + farads * store->esr);
}

/* The same for everything between position p and ground. */
static double grounded(const nh_circuit *c, int p, double h) {
    double farads = farads_of(c)[p];
    for (int i = nh_design.first_to_ground[p]; i < nh_design.first_to_ground[p + 1]; i++)
        farads += store_takes(c, &nh_design.element[nh_design.to_ground[i]], h);
    return farads;
}

/* The same for a tap. A capacitor to another supply holds no more than what holds
 * that one. */
static double takes_up(const nh_circuit *c, int i, double h) {
    const nh_tap_def *d = &nh_design.tap[i];
    double farads = farads_of(c)[d->at];
    for (int j = d->stores; j < d->stores + d->store_count; j++) {
        const nh_element_def *e = &nh_design.element[nh_design.tap_stores[j]];
        int far = e->at[0] == d->at ? e->at[1] : e->at[0];
        double own = store_takes(c, e, h);
        farads += far ? own / (1 + own / grounded(c, far, h)) : own;
    }
    return farads;
}

/* The same with what hangs on the tap by a wire, directly. */
static double takes_up_wired(const nh_circuit *c, int i, double h) {
    const nh_tap_def *tap = &nh_design.tap[i];
    const nh_cluster_def *d = &nh_design.cluster[tap->cluster];
    double farads = takes_up(c, i, h);
    for (int j = d->elements; c->wired && j < d->elements + d->element_count; j++) {
        const nh_element_def *e = &nh_design.element[j];
        double siemens = e->kind == NH_SWITCH && !e->limited ? card_of(c)[e->card] : 0;
        if (siemens < WIRE || (e->at[0] == tap->at) == (e->at[1] == tap->at))
            continue;
        int far = e->at[0] == tap->at ? e->at[1] : e->at[0];
        double there = far == 0 ? OF_GROUND : far < d->at + d->nodes ? grounded(c, far, h) : 0;
        farads += there > 0 ? 1 / (1 / there + 1 / (h * siemens)) : 0;
    }
    return farads;
}

/* The charge that may be missing from a tap before the supply cluster has to know,
 * and how long it takes at least to get out of the capacitors without a drop across
 * their series resistance. */
static void weigh_tap(nh_circuit *c, int i) {
    const nh_tap_def *d = &nh_design.tap[i];
    tap_state *q = &tap_of(c)[i];
    q->gentle = 0;
    for (int j = d->stores; j < d->stores + d->store_count; j++) {
        const nh_element_def *e = &nh_design.element[nh_design.tap_stores[j]];
        const nh_store *store = (const nh_store *)(card_of(c) + e->card);
        q->gentle = larger(q->gentle, store_takes(c, e, ALWAYS) * store->esr);
    }
    q->farads = takes_up_wired(c, i, ALWAYS);
    q->limit = c->band * at_least(q->farads, LEAST_TAP);
}

/* Decides which currents the supply cluster reckons with for a step of about h
 * seconds from its last point on. Returns when they end. */
static nh_time assume(nh_circuit *c, int u, double h) {
    nh_time t = cluster_of(c)[u].at, limit = NH_NEVER;
    for (int i = first_tap(u); i < past_tap(u); i++) {
        const nh_tap_def *d = &nh_design.tap[i];
        tap_state *q = &tap_of(c)[i];
        double amps = 0, slope = 0, rises = 0, now = 0;
        for (int j = d->loads; j < d->loads + d->load_count; j++)
            amps += load_of(c)[nh_design.tap_loads[j]].amps;
        now = amps;
        for (int j = d->copies; j < d->copies + d->copy_count; j++) {
            int p = nh_design.tap_copies[j];
            piece_state *r = &piece_of(c)[p];
            double a = r->amps + r->slope * seconds(r->at, t), left;
            r->heard_slope = 0;
            now += r->amps + r->slope * seconds(r->at, q->at);
            slope += r->slope;
            if (r->slope != 0) {
                nh_time end = piece_end(c, p);
                left = end > t ? seconds(t, end) : 0;
                if (left >= h / 4) {
                    rises += r->slope;
                    r->heard_slope = r->slope;
                    limit = earlier(limit, end);
                } else {
                    a += r->slope * left;
                }
            }
            amps += a;
            r->heard = a;
        }
        /* Added up anew, because differences leave a trace of rounding. */
        q->amps = now;
        q->slope = slope;
        bool steady = q->kicks < MANY_KICKS || q->span == 0 || q->short_steps > STUCK;
        double before = q->assumed;
        q->mean = !steady;
        q->assumed = steady ? amps : q->taken / q->span;
        q->assumed_slope = steady ? rises : 0;
        /* What is made up for looks the greater the shorter the step was. */
        double change = smaller(fabs(q->assumed - before), fabs(q->assumed - q->steady));
        q->steady = q->assumed;
        if (change > 0)
            cluster_of(c)[u].step = smaller(cluster_of(c)[u].step, larger(1e-9, 1e-3 * q->farads / change));
    }
    return limit;
}

/* s, V: a supply that rushes up is told of so often and no more often, as long as nobody is further off than that. A
 * cable of half a microhenry into a few ceramic capacitors swings with 25 V/us and rests after thousands of steps of
 * the band. */
#define NEWS 0.1e-9
#define RUSH 10e-3

static double drift_band(double slope, double band) {
    return larger(band, smaller(fabs(slope) * NEWS, RUSH));
}

/* V/s, of a supply that goes a long way in its present step, else 0. */
static double rush(const nh_circuit *c, int i, nh_time t) {
    int p = nh_design.tap[i].at;
    const cluster_state *s = &cluster_of(c)[nh_design.cluster_of[p]];
    if (s->end == NH_NEVER || s->end <= s->at)
        return 0;
    double move = y_of(c)[p] - x_of(c)[p];
    if (fabs(move) < RUSH)
        return 0;
    double h = seconds(s->at, s->end), curve = bow(c, s, p, h);
    return move / h + (2 * seconds(s->at, t) - h) * curve;
}

/* What the others are told of a tap that is at v now. On its way through the step solved
 * ahead they hear of a voltage that it will soon have, so that it is as long below as above. */
static double stair(const nh_circuit *c, int i, double v, nh_time t) {
    double most = LEAD * drift_band(rush(c, i, t), c->band), ahead = supply_goal(c, i) - v;
    return v + (ahead > most ? most : ahead < -most ? -most : ahead);
}

/* When off + slope t + curve t^2 is beyond the band on either side, for `from` <= t <= h. */
static nh_time leaves_band(nh_time at, double off, double slope, double curve, double band, double from, double h) {
    double first = -1;
    for (int sign = -1; sign <= 1; sign += 2) {
        double wait = first_rise(sign * off - band, sign * slope, sign * curve, from, h);
        if (wait >= 0 && (first < 0 || wait < first))
            first = wait;
    }
    return first >= 0 ? after(at, first) : NH_NEVER;
}

/* The next moment after t at which the voltage of a tap is off by the band from what the
 * others reckon with. */
static void set_drift(nh_circuit *c, int i, nh_time t) {
    int u = nh_design.tap[i].cluster;
    const cluster_state *s = &cluster_of(c)[u];
    tap_state *q = &tap_of(c)[i];
    int p = nh_design.tap[i].at;
    q->drift = q->stray = NH_NEVER;
    if (s->end == NH_NEVER)
        return;
    double h = seconds(s->at, s->end), from = seconds(s->at, t), x = x_of(c)[p], curve = bow(c, s, p, h);
    double slope = (y_of(c)[p] - x) / h - h * curve;
    double fast = rush(c, i, t);
    q->drift = leaves_band(s->at, x - q->seen, slope, curve, drift_band(fast, c->band), from, h);
    if (q->fine > 0)
        q->stray = leaves_band(s->at, x - q->told, slope, curve, drift_band(fast, q->fine), from, h);
}

static void set_supply_due(nh_circuit *c, int u, nh_time crossing) {
    nh_time t = earlier(crossing, cluster_of(c)[u].rest ? cluster_of(c)[u].nap : cluster_of(c)[u].end);
    for (int i = first_tap(u); i < past_tap(u); i++)
        t = earlier(t, earlier(tap_of(c)[i].drift, tap_of(c)[i].stray));
    set_due(c, cluster_leaf(u), t);
}

static void pass_corner(nh_circuit *c, int k);

/* One net can leave the closed form for a while, and come back. */
static void choose_way(nh_circuit *c, int k);

/* From the last point of the supplies on cluster k takes its steps with them. The
 * books of the taps have nothing to do with it any more. */
static void join(nh_circuit *c, int k) {
    int u = nh_design.cluster[k].home;
    const nh_cluster_def *d = &nh_design.cluster[k];
    cluster_state *s = &cluster_of(c)[k];
    nh_time t = cluster_of(c)[u].at;
    bring(c, k, t);
    for (int p = d->at + d->nodes + d->coils; p < d->at + d->nodes + d->coils + d->rails; p++) {
        piece_state *q = &piece_of(c)[p];
        draw(c, nh_design.tap_of[p], t, -q->amps, -q->slope, 0);
        tap_of(c)[nh_design.tap_of[p]].assumed -= q->amps;
        q->amps = q->slope = 0;
    }
    s->joined = s->stale = true;
    s->loose = 0;
    members_of(c, u)[supply_of(c)[u].joined++] = k;
    choose_way(c, k);
}

/* The charge with which cluster k answers a volt at one of its supplies within h
 * seconds, as a multiple of what is taken up there. Hundreds of clusters hang on a tap: `takes` keeps what
 * has been found for each of those of u, and is negative for the others. */
static double bond(const nh_circuit *c, int k, double h, int u, double *takes) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    double most = 0;
    for (int p = d->at + d->nodes + d->coils; p < d->at + d->nodes + d->coils + d->rails; p++) {
        int tap = nh_design.tap_of[p];
        double *here = tap >= first_tap(u) && tap < past_tap(u) ? &takes[tap - first_tap(u)] : 0;
        double farads = here && *here >= 0 ? *here : takes_up_wired(c, tap, h);
        if (here)
            *here = farads;
        most = larger(most, answer(&piece_of(c)[p], h) / farads);
    }
    return most;
}

/* Everybody whose answers would keep the steps of the supplies short takes his with
 * them. Who changes at once, or hardly answers any more, goes his own way again. */
static void choose_members(nh_circuit *c, int u) {
    double h = smaller(cluster_of(c)[u].step, SUPPLY_SECONDS), takes[past_tap(u) - first_tap(u) + 1];
    for (int i = 0; i < past_tap(u) - first_tap(u); i++)
        takes[i] = -1;
    for (int i = supply_of(c)[u].joined - 1; i >= 0; i--) {
        int k = members_of(c, u)[i];
        cluster_state *s = &cluster_of(c)[k];
        s->loose = bond(c, k, h, u, takes) < LEAVES ? s->loose + 1 : 0;
        if (s->corner <= s->at)
            pass_corner(c, k);
        else if (s->loose > LOOSE_STEPS)
            leave(c, k);
    }
    bool bound = false;
    for (int i = first_tap(u); i < past_tap(u); i++)
        bound |= tap_of(c)[i].answer > JOINS * takes_up_wired(c, i, at_least(cluster_of(c)[u].span1, TICK));
    for (int k = nh_design.supplies; bound && !c->stale_count && k < nh_design.clusters; k++) {
        cluster_state *s = &cluster_of(c)[k];
        if (s->joined || nh_design.cluster[k].home != u || bond(c, k, h, u, takes) < JOINS)
            continue;
        if (s->wait)
            s->wait--;
        else
            join(c, k);
    }
}

/* The steps of these clusters cannot be found together: everybody goes his own way
 * for a while. */
static void part_company(nh_circuit *c, int u) {
    while (supply_of(c)[u].joined) {
        cluster_state *s = &cluster_of(c)[members_of(c, u)[supply_of(c)[u].joined - 1]];
        s->shy = 2 * s->shy + 10 < LONGEST_WAIT ? 2 * s->shy + 10 : LONGEST_WAIT;
        s->wait = s->shy;
        leave(c, members_of(c, u)[supply_of(c)[u].joined - 1]);
    }
}

/* Where the supplies would come to rest with other currents out of the taps. The answer
 * lies in `y`, and nothing else has to be kept there while they rest. */
static bool press(nh_circuit *c, int u, const double *amps) {
    for (int i = first_tap(u); i < past_tap(u); i++) {
        tap_of(c)[i].step = PRESSED * amps[i];
        tap_of(c)[i].answer = 0;
    }
    nh_time end = after(cluster_of(c)[u].at, PRESSED);
    return solve(c, u, end, true, AS_THEY_ARE, x_of(c) + nh_design.cluster[u].at);
}

/* By how much a supply can move, V, while every tap draws between `low` and `high`. More
 * current out of any of them lowers all of them, so both ends tell. ALWAYS if they are
 * not between these now. */
static double spread(nh_circuit *c, int u, const double *low, const double *high) {
    const nh_cluster_def *d = &nh_design.cluster[u];
    const double *x = x_of(c) + d->at, *y = y_of(c) + d->at, near = SOON * c->band + NH_STILL;
    double other[d->nodes + 1], worst = 0;
    if (!press(c, u, high))
        return ALWAYS;
    for (int i = 0; i < d->nodes; i++)
        other[i] = y[i];
    if (!press(c, u, low))
        return ALWAYS;
    for (int i = 0; i < d->nodes; i++) {
        double least = smaller(y[i], other[i]), most = larger(y[i], other[i]);
        if (x[i] < least - near || x[i] > most + near)
            return ALWAYS;
        worst = larger(worst, most - least);
    }
    return cluster_of(c)[u].guards ? ALWAYS : worst;
}

/* How far each tap pulls the supplies down when about this is drawn. */
static bool probe(nh_circuit *c, int u, const double *about) {
    const nh_cluster_def *d = &nh_design.cluster[u];
    const double *y = y_of(c) + d->at;
    int n = past_tap(u);
    double amps[n + 1], base[d->nodes + 1];
    for (int i = first_tap(u); i < n; i++)
        amps[i] = about[i];
    if (!press(c, u, amps))
        return false;
    for (int j = 0; j < d->nodes; j++)
        base[j] = y[j];
    for (int i = first_tap(u); i < n; i++) {
        tap_state *q = &tap_of(c)[i];
        double more = q->limit * 1e5, worst = 0;
        amps[i] += more;
        if (!press(c, u, amps))
            return false;
        amps[i] = about[i];
        for (int j = 0; j < d->nodes; j++) {
            worst = larger(worst, fabs(y[j] - base[j]));
            sag_of(c)[nh_design.tap[i].sag + j] = (base[j] - y[j]) / more;
        }
        q->give = worst / more;
    }
    for (int p = d->at; p < d->at + d->nodes + d->coils + d->rails; p++)
        probed_at_of(c)[p] = x_of(c)[p];
    supply_of(c)[u].probed = true;
    return true;
}

/* That is known for where they are now, or found out for when about this is drawn. */
static bool is_probed(nh_circuit *c, int u, const double *about) {
    const nh_cluster_def *d = &nh_design.cluster[u];
    const double *x = x_of(c);
    for (int p = d->at; supply_of(c)[u].probed && p < d->at + d->nodes + d->coils + d->rails; p++)
        supply_of(c)[u].probed = fabs(x[p] - probed_at_of(c)[p]) <= ELSEWHERE;
    return supply_of(c)[u].probed || probe(c, u, about);
}

/* Whether everybody else answers the voltage of a supply so strongly that it does not
 * just follow what they draw. */
static bool is_touchy(const nh_circuit *c, int u) {
    bool found = false;
    for (int i = first_tap(u); i < past_tap(u); i++) {
        const nh_tap_def *d = &nh_design.tap[i];
        double siemens = 0;
        for (int j = d->copies; j < d->copies + d->copy_count; j++)
            siemens += piece_of(c)[nh_design.tap_copies[j]].later;
        found |= siemens * tap_of(c)[i].give > TOUCHY;
    }
    return found;
}

/* Whether the sags tell of the same `swing` as the ends of these windows. They do not when they
 * were found where a regulator blocked, or was at its limit, and it is not now. */
static bool sags_agree(const nh_circuit *c, int u, const double *least, const double *most, double swing) {
    int nodes = nh_design.cluster[u].nodes;
    double worst = 0;
    for (int j = 0; j < nodes; j++) {
        double sum = 0;
        for (int i = first_tap(u); i < past_tap(u); i++)
            sum += sag_of(c)[nh_design.tap[i].sag + j] * (most[i] - least[i]);
        worst = larger(worst, sum);
    }
    return fabs(worst - swing) <= SOON * c->band;
}

/* Tries windows of which only one may be wider than before, by `more` A in all. */
static bool try_windows(nh_circuit *c, int u, const double *low, const double *high, const double *leak, double head,
                        int wider, double more) {
    int n = past_tap(u);
    double least[n + 1], most[n + 1];
    for (int i = first_tap(u); i < n; i++) {
        double extra = i == wider ? head * (high[i] - low[i]) : 0;
        least[i] = low[i] - extra - leak[i] - TRACE;
        most[i] = high[i] + extra + leak[i] + TRACE;
        more += 2 * extra;
    }
    double swing = spread(c, u, least, most);
    if (wider >= 0 && more > 0 && swing < ALWAYS)
        tap_of(c)[wider].give = larger(0, swing - supply_of(c)[u].swing) / more;
    if (swing > c->band)
        return false;
    if (!sags_agree(c, u, least, most, swing)) {
        double middle[n + 1];
        for (int i = first_tap(u); i < n; i++)
            middle[i] = (least[i] + most[i]) / 2;
        if (!probe(c, u, middle) || is_touchy(c, u))
            return false;
    }
    supply_of(c)[u].swing = swing;
    for (int i = first_tap(u); i < n; i++) {
        tap_state *q = &tap_of(c)[i];
        q->low = least[i] + leak[i];
        q->high = most[i] - leak[i];
        q->leak = leak[i];
        q->heap = 0;
        q->heaped = q->empty = q->at;
    }
    return true;
}

/* What a tap draws now and within the longest step from now on. */
typedef struct range {
    double low, high;
} range;

static range draws(const tap_state *q) {
    double later = q->amps + q->slope * SUPPLY_SECONDS;
    return (range){smaller(q->amps, later), larger(q->amps, later)};
}

/* A tap has left its window at time t, or charges leave it at once faster than thought.
 * If the supplies stay where they are with that, too, the window gets wider. */
static bool widen(nh_circuit *c, int u, nh_time t) {
    int n = past_tap(u), wider = -1, count = 0;
    double low[n + 1], high[n + 1], leak[n + 1], more = 0, swing = supply_of(c)[u].swing;
    for (int i = first_tap(u); i < n; i++) {
        tap_state *q = &tap_of(c)[i];
        tap_to(q, t);
        if (q->beyond < NH_NEVER - NOTICED && q->beyond + NOTICED <= t)
            return false;
        low[i] = smaller(q->low, draws(q).low);
        high[i] = larger(q->high, draws(q).high);
        leak[i] = q->leak;
        if (q->heap > SOON * q->limit) {
            double span = seconds(q->empty, t);
            if (span <= 0)
                return false;
            leak[i] = 2 * (q->leak + q->heap / span);
        }
        double add = high[i] - low[i] + 2 * leak[i] - (q->high - q->low + 2 * q->leak);
        if (add <= 0)
            continue;
        wider = count++ ? -1 : i;
        more += add;
        swing += add * q->give;
    }
    if (count == 0 || swing > c->band || is_touchy(c, u))
        return false;
    if (!(wider >= 0 && try_windows(c, u, low, high, leak, HEADROOM, wider, more)) &&
        !try_windows(c, u, low, high, leak, 0, wider, more))
        return false;
    for (int i = first_tap(u); i < n; i++)
        set_tap_due(c, i);
    return true;
}

/* The meters of the supplies show what is drawn with these currents, and what is as good as
 * the same. Only what comes together makes a peak, so all of them count or none. */
static void see(nh_circuit *c, int u) {
    bool more = false, less = false;
    for (int i = first_tap(u); i < past_tap(u); i++) {
        const tap_state *q = &tap_of(c)[i];
        more |= q->assumed > q->most;
        less |= q->assumed < q->least;
    }
    for (int i = first_tap(u); i < past_tap(u); i++) {
        tap_state *q = &tap_of(c)[i];
        q->most = more ? q->assumed + blur(q->assumed) : q->most;
        q->least = less ? q->assumed - blur(q->assumed) : q->least;
    }
}

/* Lets the supplies rest with these currents out of the taps if they are close to where they
 * would come to rest anyway. */
static bool lie_down(nh_circuit *c, int u, const double *amps) {
    const nh_cluster_def *d = &nh_design.cluster[u];
    const double *x = x_of(c) + d->at, *y = y_of(c) + d->at;
    if (!press(c, u, amps))
        return false;
    for (int i = 0; i < d->nodes; i++)
        if (!(fabs(y[i] - x[i]) <= c->band))
            return false;
    for (int i = 0; i < d->nodes; i++)
        lie_of(c)[d->at + i] = y[i];
    for (int i = first_tap(u); i < past_tap(u); i++) {
        tap_state *q = &tap_of(c)[i];
        q->assumed = amps[i];
        /* What came faster than the windows allow for has been taken into account. */
        q->heap = 0;
        q->heaped = q->empty = q->at;
    }
    accept_readings(c, u);
    return true;
}

/* What is drawn now has lasted so long that it has come through the low-pass before the peaks. The
 * meters of the supplies are shown that at once, for when the rest is over only the mean of what
 * was drawn in it will be known. */
static void show_lasting(nh_circuit *c, int u) {
    const nh_cluster_def *d = &nh_design.cluster[u];
    const cluster_state *s = &cluster_of(c)[u];
    const double *now = now_of(c, s);
    int meter[d->summed + 2 * d->nodes + 1], n = 0;
    for (int m = d->meters; m < d->meters + d->summed; m++)
        meter[n++] = m;
    for (int p = d->at; s->fed && p < d->at + d->nodes; p++)
        for (int i = 0; nh_design.net_of[p] >= 0 && i < 2; i++)
            meter[n++] = source_meter(nh_design.net_of[p]) + i;
    for (int i = 0; i < n; i++)
        *low_now(c, meter[i]) = now[meter[i]];
    for (int i = 0; i < n; i++) {
        /* The power out of a source has no gauge. */
        if (gauge_index(meter[i]) < 0)
            continue;
        if (is_shared(meter[i]))
            gauge_of(c)[gauge_index(meter[i])].looked = NH_NEVER;
        notice(c, meter[i], now[meter[i]], s->at);
    }
}

/* What the meters are shown of a tap in a rest. A pulse is no peak. */
static double without_pulse(const tap_state *q) {
    return smaller(q->most, larger(q->least, q->amps));
}

/* After an exchange in the middle of their rest the supplies rest on if what is drawn
 * from now on moves them by less than the band. */
static bool rests_on(nh_circuit *c, int u) {
    const cluster_state *s = &cluster_of(c)[u];
    int n = past_tap(u);
    double amps[n + 1], low[n + 1], high[n + 1], leak[n + 1];
    bool inside = true, lasting = false;
    if (!supply_of(c)[u].eased || s->busy || s->driven || s->order == 0 || !is_plain(c, u))
        return false;
    for (int i = first_tap(u); i < n; i++) {
        const tap_state *q = &tap_of(c)[i];
        if (due_soon(q) > SOON * q->limit)
            return false;
        bool lasts = q->beyond < NH_NEVER - NOTICED && q->beyond + NOTICED <= s->at;
        amps[i] = lasts ? q->amps : without_pulse(q);
        lasting |= lasts;
        range r = draws(q);
        inside &= r.low >= q->low && r.high <= q->high;
        low[i] = smaller(q->drew, r.low);
        high[i] = larger(q->drew, r.high);
        leak[i] = 0;
    }
    if (!is_probed(c, u, amps) || is_touchy(c, u))
        return false;
    supply_of(c)[u].swing = inside ? supply_of(c)[u].swing : 0;
    if (!(inside || try_windows(c, u, low, high, leak, 0, -1, 0)) || !lie_down(c, u, amps))
        return false;
    if (lasting)
        show_lasting(c, u);
    return true;
}

/* The first windows of supplies that come to rest with these currents out of the taps. */
static bool open_windows(nh_circuit *c, int u, const double *amps, const double *low, const double *high) {
    int n = past_tap(u);
    double leak[n + 1];
    bool same = true;
    for (int i = first_tap(u); i < n; i++) {
        tap_state *q = &tap_of(c)[i];
        same &= high[i] - low[i] <= TRACE;
        leak[i] = 0;
        q->drew = amps[i];
        q->beyond = NH_NEVER;
        q->heap = 0;
        q->heaped = q->empty = q->at;
        q->low = low[i] - TRACE;
        q->high = high[i] + TRACE;
        q->leak = 0;
    }
    supply_of(c)[u].swing = 0;
    return same || try_windows(c, u, low, high, leak, 0, -1, 0);
}

/* The supplies have come to rest. Without windows they are asked again every now and
 * then. */
static bool starts_calm(nh_circuit *c, int u) {
    const nh_cluster_def *d = &nh_design.cluster[u];
    int n = past_tap(u);
    double amps[n + 1], low[n + 1], high[n + 1];
    for (int i = first_tap(u); i < n; i++) {
        const tap_state *q = &tap_of(c)[i];
        range r = draws(q);
        amps[i] = q->assumed;
        low[i] = smaller(q->assumed, r.low);
        high[i] = larger(q->assumed, r.high);
    }
    if (!is_plain(c, u) || !is_probed(c, u, amps) || is_touchy(c, u))
        return false;
    for (int i = 0; i < d->nodes; i++)
        lie_of(c)[d->at + i] = x_of(c)[d->at + i];
    return open_windows(c, u, amps, low, high);
}

/* Supplies never stand still while loads come and go. They rest nevertheless when all that
 * was drawn since they were asked the last time moves them by less than the band. */
static bool settles(nh_circuit *c, int u) {
    const cluster_state *s = &cluster_of(c)[u];
    int n = past_tap(u);
    double amps[n + 1], shown[n + 1], low[n + 1], high[n + 1];
    if (supply_of(c)[u].watched++ < supply_of(c)[u].enough)
        return false;
    supply_of(c)[u].watched = 0;
    supply_of(c)[u].enough = supply_of(c)[u].enough < MOST_WATCHED ? 2 * supply_of(c)[u].enough + 1 : MOST_WATCHED;
    bool little = true;
    for (int i = first_tap(u); i < n; i++) {
        tap_state *q = &tap_of(c)[i];
        range r = draws(q);
        amps[i] = q->amps;
        shown[i] = without_pulse(q);
        low[i] = smaller(q->low, r.low);
        high[i] = larger(q->high, r.high);
        q->low = r.low;
        q->high = r.high;
        little &= due_soon(q) <= SOON * q->limit && fabs(q->owed) <= SOON / 2 * q->limit;
    }
    if (!little || s->busy || s->driven || s->order == 0 || !is_plain(c, u) || !is_probed(c, u, amps) ||
        is_touchy(c, u))
        return false;
    if (!open_windows(c, u, amps, low, high) || !lie_down(c, u, shown))
        return false;
    supply_of(c)[u].enough = WATCHED;
    return true;
}

/* When the first step of the supplies of a cluster ends of those that are solved ahead. */
static nh_time known_until(const nh_circuit *c, int k) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    nh_time first = NH_NEVER;
    for (int p = d->at + d->nodes + d->coils; p < d->at + d->nodes + d->coils + d->rails; p++) {
        const cluster_state *s = &cluster_of(c)[nh_design.tap[nh_design.tap_of[p]].cluster];
        if (!s->stale && s->end != NH_NEVER && s->end > cluster_of(c)[k].at)
            first = earlier(first, s->end);
    }
    return first;
}

static void plan_supply(nh_circuit *c, int u) {
    cluster_state *s = &cluster_of(c)[u];
    choose_members(c, u);
    if (c->stale_count)
        return; /* who goes his own way first tells what he is going to draw */
    if (nh_design.cluster[u].nodes == 0) {
        s->stale = false;
        return;
    }
    nh_time limit = assume(c, u, s->step);
    if (!has_steady_supplies(c, u))
        limit = earlier(limit, known_until(c, u));
    s->rest = false;
    for (int i = first_tap(u); i < past_tap(u); i++) {
        tap_state *q = &tap_of(c)[i];
        weigh_tap(c, i);
        q->known = q->owed;
        q->known_delay = larger(q->delay, q->gentle);
        find_late(q, s->span1);
    }
    bool on = rests_on(c, u) || settles(c, u);
    supply_of(c)[u].eased = false;
    if (on || rests(c, u)) {
        s->rest = true;
        /* Batteries have currents of their own, so there are none in supplies that are plain. */
        if (on)
            s->nap = NH_NEVER;
        for (int i = 0; i < group_size(c, u); i++)
            flatten(c, member(c, u, i));
        for (int i = first_tap(u); i < past_tap(u); i++)
            tap_of(c)[i].known = tap_of(c)[i].late = 0;
        supply_of(c)[u].calm = (on || starts_calm(c, u)) && forget_debts(c, u, s->at);
        see(c, u);
    } else if (!step_ahead(c, u, limit)) {
        if (supply_of(c)[u].joined)
            part_company(c, u);
        else
            no_solution(c, u);
        return;
    }
    s->stale = false;
    for (int i = 0; i < supply_of(c)[u].joined; i++) {
        int k = members_of(c, u)[i];
        cluster_state *q = &cluster_of(c)[k];
        q->stale = false;
        q->rest = s->rest;
        q->shy = 0;
        bound_steps(c, k);
        set_cluster_due(c, k, aim(c, k, s->at));
    }
    bound_steps(c, u);
    tell_steps(c, u);
    for (int i = first_tap(u); i < past_tap(u); i++) {
        tap_state *q = &tap_of(c)[i];
        q->kicks = 0;
        double v = x_of(c)[nh_design.tap[i].at];
        if (fabs(v - q->seen) > (s->rest ? nearness(c, u) : c->band / 2))
            publish(c, i, stair(c, i, v, s->at), s->at);
        else if (tap_of(c)[i].fine > 0)
            tell_fine(c, i, v, s->at);
        warn_followers(c, i, s->at);
        set_drift(c, i, s->at);
    }
    set_supply_due(c, u, aim(c, u, s->at));
    for (int i = first_tap(u); i < past_tap(u); i++)
        set_tap_due(c, i);
}

/* The last point of the supply cluster has moved by h seconds. `late` is what is left
 * of what was late before. */
static void close_books(nh_circuit *c, int u, double h, const double *late) {
    for (int i = first_tap(u); i < past_tap(u); i++) {
        tap_state *q = &tap_of(c)[i];
        double v = x_of(c)[nh_design.tap[i].at];
        /* What is only announced has not been taken. */
        q->taken = q->taken / 2 + (q->drawn - q->owed - q->begun) - answer_of(c, i, h) * (v - q->begun_volts);
        q->span = q->span / 2 + h;
        q->short_steps = q->span < KICKED ? q->short_steps + 1 : 0;
        q->drawn -= q->lost;
        q->late = late[i];
        q->begun = q->drawn - q->owed;
        q->begun_volts = v;
        q->lost = 0;
    }
}

/* Moves the last point of the supply cluster to t, with the charge that really was
 * drawn until then. */
static void supply_to(nh_circuit *c, int u, nh_time t) {
    cluster_state *s = &cluster_of(c)[u];
    if (s->stale)
        return;
    supply_of(c)[u].eased = supply_of(c)[u].calm;
    double h = seconds(s->at, t), news = 0, wrong = 0, late[nh_design.taps + 1];
    for (int i = first_tap(u); i < past_tap(u); i++) {
        tap_state *q = &tap_of(c)[i];
        tap_to(q, t);
        double left = q->step + q->answer * y_of(c)[nh_design.tap[i].at];
        news = larger(news, fabs(q->drawn - q->owed - foreseen(q, h) - q->late) / q->limit);
        wrong = larger(wrong, fabs(q->drawn - q->owed - left) / q->limit);
        late[i] = left_of(q->late, q->late_delay, h);
    }
    if (t == s->at) {
        for (int i = 0; i < group_size(c, u); i++)
            cluster_of(c)[member(c, u, i)].end = NH_NEVER;
    } else if (s->rest && news < NEGLIGIBLE) {
        rest_until(c, u, t);
        for (int p = first_rail(u); p < first_rail(u) + nh_design.cluster[u].rails; p++) {
            double amps = now_of(c, s)[draw_meter(&nh_design.cluster[u], p)];
            settle_rail(c, p, piece_of(c)[p].at, t, amps * seconds(piece_of(c)[p].at, t));
        }
        for (int i = first_tap(u); i < past_tap(u); i++)
            tap_of(c)[i].lost = expected(&tap_of(c)[i], h);
        close_books(c, u, h, late);
    } else if (t == s->end && wrong < WRONG) {
        accept_group(c, u);
        close_books(c, u, h, late);
    } else {
        for (int i = 0; i < group_size(c, u); i++)
            cluster_of(c)[member(c, u, i)].rest = false;
        for (int i = first_tap(u); i < past_tap(u); i++) {
            tap_state *q = &tap_of(c)[i];
            double sure = expected(q, h), more = q->drawn - q->owed - foreseen(q, h) - q->late;
            q->assumed = (sure + more - left_of(more, q->gentle, h)) / h;
            q->known = q->late = q->assumed_slope = 0;
            q->mean = false;
            q->drew = q->assumed;
        }
        solve_to(c, u, t);
        close_books(c, u, h, late);
    }
    mark(c, u);
}

/* ------------------------------------------------------- planning everything */

/* The meters of a cluster go on in the other way. What the low-pass kept of them goes along:
 * nets in closed form have it in their gauges. */
static void hand_over(nh_circuit *c, int k) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    const cluster_state *s = &cluster_of(c)[k];
    set_clock(c, s->at);
    for (int m = d->meters; m < d->meters + d->summed; m++) {
        int g = gauge_index(m);
        double *low = low_now(c, m);
        if (g < 0) {
            *low = 0;
            continue;
        }
        gauge_state *q = open_gauge(c, g);
        if (s->closed) {
            q->slow += *low * c->per_fade;
            *low = 0;
            if (is_shared(m))
                set_top(c, m, 0);
            else
                q->peak = larger(q->peak, peak_of(c)[m]);
        } else if (!is_shared(m)) {
            *low = q->slow * c->fade;
            q->slow = 0;
            peak_of(c)[m] = larger(peak_of(c)[m], q->peak);
        }
        close_gauge(c, g);
    }
}

static void choose_way(nh_circuit *c, int k) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    cluster_state *s = &cluster_of(c)[k];
    if (s->fed) {
        s->fed = false;
        for (int p = d->at; p < d->at + d->nodes; p++)
            s->fed |= nh_design.net_of[p] >= 0 && is_fed(c, nh_design.net_of[p]);
    }
    bool free = !s->moving && !s->fed && !s->joined, simple = d->simple && s->ideal;
    bool closed = free && (simple || (d->states && s->constant && all_block(c, k))), several = closed && !simple;
    if (closed == s->closed && several == s->several)
        return;
    double *x = x_of(c);
    if (s->several)
        hide_modes(c, k);
    else
        hide_form(c, k);
    drop_forms(c, k);
    for (int i = d->stores; i < d->stores + d->store_count; i++) {
        /* A single net does not follow what is inside its capacitors. */
        const nh_element_def *e = &nh_design.element[nh_design.store[i]];
        if (s->closed && !s->several)
            inner_of(c)[i] = x[e->at[0]] - x[e->at[1]];
        took_of(c)[i] = 0;
    }
    s->several = several;
    for (int i = 0; several && i < d->summed; i++)
        gains_of(c, k, 0)[i].gauge = -1;
    if (closed != s->closed) {
        s->closed = closed;
        hand_over(c, k);
    }
    for (int m = d->meters; m < d->meters + d->meter_count; m++)
        reading_of(c)[m] = reading_of(c)[c->meters + m] = 0;
    s->end = s->bend = s->piece = NH_NEVER;
    s->doubtful = true;
    start_anew(s);
    int first = d->at + d->nodes + d->coils;
    for (int p = first; closed && p < first + d->rails; p++)
        x[p] = tap_of(c)[nh_design.tap_of[p]].seen;
}

static void plan_closed(nh_circuit *c, int k) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    cluster_state *s = &cluster_of(c)[k];
    double v = x_of(c)[d->at];
    if (!s->fenced)
        find_calm(c, k);
    if (s->guards || v < s->lowest || v > s->highest)
        settle_guards(c, k, x_of(c), LATE);
    int form = find_form(c, k), was = s->shown ? s->form : -1;
    bool kept = form < s->forms && form_of(c)[FORMS * k + form].fresh;
    if (!kept || form == was) {
        hide_form(c, k);
        was = -1;
    }
    form = kept ? form : renew_form(c, k, form);
    set_clock(c, s->at);
    form_state *f = &form_of(c)[FORMS * k + form];
    look_back(c, gains_of(c, k, form), f->gains);
    s->form = form;
    s->goal = f->goal;
    s->tau = f->tau;
    s->per_tau = f->per_tau;
    s->off = v - f->goal;
    if (fabs(s->off) <= d->still) {
        s->off = 0;
        x_of(c)[d->at] = v = f->goal;
    }
    if (s->off != f->start)
        restart(c, k, s->off);
    s->arrives = later_by(s->at, f->takes);
    leave_level(c, d->at, v, s->off > 0 ? -1 : s->off < 0, s->jumped);
    s->jumped = false;
    s->piece = NH_NEVER;
    for (int p = d->at + 1; p < d->at + 1 + d->rails; p++)
        tell_decline(c, k, p, &rail_of(c)[s->form * nh_design.positions + p]);
    if (s->guards || s->clamped)
        watch_guards(c, k);
    show_form(c, k, was);
    s->left = 1;
    s->bend = f->bends ? find_bend(c, k, NH_NEVER) : NH_NEVER;
    set_cluster_due(c, k, s->cells && !s->eyed ? aim_cells(c, k) : aim(c, k, s->at));
}

static void plan_steps(nh_circuit *c, int k) {
    cluster_state *s = &cluster_of(c)[k];
    s->end = NH_NEVER;
    s->rest = rests(c, k);
    if (s->rest) {
        flatten(c, k);
    } else {
        /* Where the supplies are going to be is known up to the end of their step. */
        nh_time limit = has_steady_supplies(c, k) ? NH_NEVER : known_until(c, k);
        if (!step_ahead(c, k, limit)) {
            no_solution(c, k);
            return;
        }
    }
    bound_steps(c, k);
    tell_steps(c, k);
    set_cluster_due(c, k, s->rest ? earlier(s->nap, aim(c, k, s->at)) : aim(c, k, s->at));
}

/* The next supply cluster that has to be planned, or -1. One that draws from another through a cable
 * comes before that. */
static inline int stale_supply(const nh_circuit *c) {
    for (int u = nh_design.supplies - 1; u >= 0; u--)
        if (cluster_of(c)[u].stale)
            return u;
    return -1;
}

static bool is_planned(const nh_circuit *c) {
    return (!c->stale_count && stale_supply(c) < 0) || c->failed;
}

/* Computes ahead everything that was changed. */
static void plan(nh_circuit *c) {
    while (!is_planned(c)) {
        int k = c->stale_count ? stale_of(c)[--c->stale_count] : stale_supply(c);
        cluster_state *s = &cluster_of(c)[k];
        if (s->corner <= s->at)
            pass_corner(c, k);
        count_work(c, k, !is_supply(k) && s->closed ? CLOSED_WORK : PLAN_WORK);
        if (is_supply(k)) {
            plan_supply(c, k);
            continue;
        }
        s->stale = false;
        /* A single net in closed form goes on in that way unless something acts on it. */
        if (!s->closed || s->several || s->fed || s->moving || s->joined || !s->ideal)
            choose_way(c, k);
        if (s->several)
            plan_modes(c, k);
        else if (s->closed)
            plan_closed(c, k);
        else
            plan_steps(c, k);
    }
}

/* ----------------------------------------------------------------- events */

enum { GOES_OFF, COMES_ON, EDGE, MOVED };

static void enqueue(nh_circuit *c, int class, int major, int minor, nh_event event) {
    queued *q = queue_of(c);
    uint64_t key = (uint64_t) class << 60 | (uint64_t)major << 30 | (uint64_t)minor;
    if (c->queued == queue_length()) {
        fail(c, "%d events of the circuit were never collected", c->queued - c->polled);
        return;
    }
    int i = c->queued++;
    for (; i > c->polled && q[i - 1].key > key; i--)
        q[i] = q[i - 1];
    q[i].key = key;
    q[i].event.kind = event.kind;
    q[i].event.index = event.index;
    q[i].event.high = event.high;
}

/* Where the net was before it crossed. If it crosses in the picosecond in which something was changed at once,
 * leave_level() has not asked yet: then it is where the step begins, unless that is no such level either or its supply
 * is not there. */
static double level_left(const nh_circuit *c, const watch_state *q, int net) {
    const double level = net_of(c)[net].level;
    if (q->high ? level <= q->up : level >= q->down)
        return level;
    const double v = x_of(c)[nh_design.net[net].at];
    return is_steady(c, nh_design.net[net].cell) && (q->high ? v <= q->down : v >= q->up) ? v : NAN;
}

/* One change lets a line with a coil in its way swing: three edges or more, and then, for much longer than any of its
 * swings took, none. Where it turned in between are no levels. What goes on like that is a clock, whoever drives it,
 * and two edges are a pulse. */
static bool has_swung(const net_state *n, nh_time t) {
    return n->flips >= 3 && t - n->flipped > CALM * n->pause;
}

/* What came after one change is over: nothing of it is open any more. */
static void end_swings(net_state *n, nh_time t) {
    if (has_swung(n, t)) {
        n->swings += n->flips - 1;
    } else {
        n->lowest_high = smaller(n->lowest_high, n->swung_high);
        n->highest_low = larger(n->highest_low, n->swung_low);
    }
    n->flips = 0;
    n->pause = 0;
    n->swung_high = ALWAYS;
    n->swung_low = -ALWAYS;
}

static void count_level(net_state *n, nh_time changed, nh_time t, bool high, double level) {
    if (n->after != changed || has_swung(n, t))
        end_swings(n, n->after != changed ? changed : t);
    double *best = n->flips == 0 ? high ? &n->lowest_high : &n->highest_low : high ? &n->swung_high : &n->swung_low;
    if (high ? level < *best : level > *best)
        *best = level;
    if (n->flips > 0 && t - n->flipped > n->pause)
        n->pause = t - n->flipped;
    n->after = changed;
    n->flipped = t;
    n->flips++;
}

static void flip_cell(nh_circuit *c, int w, nh_time t) {
    watch_state *q = &watch_of(c)[w];
    int pin = nh_design.watch[w].index, net = nh_design.pin[pin].net;
    bool high = q->high = !q->high;
    q->doubt = q->deep = q->back = false;
    q->sure = is_steady(c, w) ? high ? q->up : q->down : NAN;
    enqueue(c, EDGE, pin, 0, (nh_event){NH_EV_EDGE, pin, high});
    if (nh_design.net[net].cell != w)
        return;
    net_state *n = &net_of(c)[net];
    count_level(n, cluster_of(c)[nh_design.net[net].cluster].changed, t, !high, level_left(c, q, net));
    if (high) {
        n->rises++;
        n->rises_ever++;
    } else {
        n->falls++;
        n->falls_ever++;
    }
}

/* Cells whose net crosses their level now. Returns when the next watch of the cluster has to
 * be looked at, which is t when something else than a cell crosses its own. */
static nh_time flip_cells(nh_circuit *c, int k, nh_time t) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    nh_time *cross = cross_of(c) + d->watches, next = NH_NEVER;
    for (int i = 0; i < d->watch_count; i++) {
        nh_time at = cross[i];
        if (at <= t && nh_design.watch[d->watches + i].kind == NH_CELL) {
            cross[i] = at = NH_NEVER;
            flip_cell(c, d->watches + i, t);
        }
        next = earlier(next, at);
    }
    return next;
}

static void look_away(nh_circuit *c, int part) {
    int *eyed = eyed_of(c);
    for (int i = c->eyes - 1; i >= 0; i--) {
        const nh_pin_def *d = &nh_design.pin[eyed[i]];
        if (d->part != part)
            continue;
        pin_of(c)[eyed[i]].by = 0;
        cluster_of(c)[nh_design.net[d->net].cluster].eyed--;
        eyed[i] = eyed[--c->eyes];
    }
}

/* Tells the parts whose pins on this cluster have moved until now as far as they wanted to hear of. */
static void watch_out(nh_circuit *c, int k, nh_time t) {
    for (int i = 0; cluster_of(c)[k].eyed > 0 && i < c->eyes; i++) {
        const nh_pin_def *d = &nh_design.pin[eyed_of(c)[i]];
        if (nh_design.net[d->net].cluster != k || strays_at(c, k, eyed_of(c)[i], t) > t)
            continue;
        int part = d->part;
        look_away(c, part);
        enqueue(c, MOVED, part, 0, (nh_event){NH_EV_MOVED, part, false});
        i = -1;
    }
}

/* Looks again when the cells of a cluster will switch, whose voltages go on as
 * they were. */
static void aim_again(nh_circuit *c, int k, nh_time t) {
    if (cluster_of(c)[k].stale)
        return;
    nh_time crossing = aim(c, k, t);
    if (is_supply(k))
        set_supply_due(c, k, crossing);
    else
        set_cluster_due(c, k, crossing);
}

static double node_volts(const nh_circuit *c, nh_time t, int k, int p);

/* Whether anything keeps the net of a gate from going where a stray charge takes it. */
static bool is_held(const nh_circuit *c, const nh_gate_def *g, nh_time t) {
    const int *links = nh_design.gate_items + g->items, *pins = links + g->links, *anchors = pins + g->pins;
    int reached[1 + g->links * (TERMINALS - 1)], n = 1;
    reached[0] = nh_design.element[g->element].at[1];
    for (int i = 0; i < n; i++) {
        int at = reached[i], net = net_at(at);
        for (int a = 0; a < g->anchors; a++)
            if (anchors[a] == at)
                return true;
        if (net >= 0 && injection_of(c)[net].what.kind != NH_INJ_NONE)
            return true;
        for (int p = 0; p < g->pins; p++) {
            const nh_pin_def *d = &nh_design.pin[pins[p]];
            const pin_state *q = &pin_of(c)[pins[p]];
            if (d->at == at && (q->pull != NH_Z || q->out == NH_LOW || (q->out != NH_Z && !d->open_drain)))
                return true;
        }
        for (int l = 0; l < g->links; l++) {
            const nh_element_def *e = &nh_design.element[links[l]];
            int ends = e->kind == NH_PMSM ? 3 : 2;
            bool touches = false;
            for (int j = 0; j < ends; j++)
                touches |= e->at[j] == at;
            if (!touches || disconnected(c, e))
                continue;
            if (e->kind == NH_LOAD) {
                if (param_at(c, e->param, t) > 0)
                    return true;
                continue;
            }
            bool closed = e->kind == NH_SWITCH && param_at(c, e->param + 2, t) >= 0.5;
            if (e->kind == NH_RESISTOR || e->kind == NH_SWITCH)
                if (param_at(c, e->param + (e->kind == NH_SWITCH && !closed), t) >= LEAKS)
                    continue;
            for (int j = 0; j < ends; j++) {
                bool known = false;
                for (int m = 0; m < n; m++)
                    known |= reached[m] == e->at[j];
                if (!known)
                    reached[n++] = e->at[j];
            }
        }
    }
    return false;
}

static void note_gate(gate_state *q, nh_time from, nh_time t, bool on, double volts, double across) {
    double lasted = seconds(from, t);
    if (on < q->on || (on == q->on && lasted <= q->seconds))
        return;
    *q = (gate_state){q->changed, q->from, q->open, lasted, (double)from, volts, across, on};
}

/* Looks at what was between the last change in a cluster and the one that is about to come. */
static void follow_gates(nh_circuit *c, int k, nh_time t) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    for (int i = d->gates; i < d->gates + d->gate_count; i++) {
        gate_state *q = &gate_of(c)[i];
        const nh_element_def *e = &nh_design.element[nh_design.gate[i].element];
        if (q->changed >= t)
            continue;
        if (is_held(c, &nh_design.gate[i], t)) {
            q->from = q->open = NH_NEVER;
        } else {
            const nh_fet *m = (const nh_fet *)(card_of(c) + e->card);
            double sign = e->kind == NH_NMOS ? 1 : -1, v[3];
            for (int j = 0; j < 3; j++)
                v[j] = e->at[j] ? node_volts(c, t, k, e->at[j]) : 0;
            double volts = v[1] - v[2], across = v[0] - v[2];
            q->from = earlier(q->from, q->changed);
            note_gate(q, q->from, t, false, volts, across);
            q->open = sign * volts > m->vto ? earlier(q->open, q->changed) : NH_NEVER;
            if (q->open != NH_NEVER)
                note_gate(q, q->open, t, true, volts, across);
        }
        q->changed = t;
    }
}

/* What is known of a cluster ends at t; everything behind is computed again. */
static void interrupt(nh_circuit *c, int k, nh_time t) {
    if (cluster_of(c)[k].stale)
        return;
    follow_gates(c, k, t);
    if (is_supply(k) || cluster_of(c)[k].joined) {
        supply_to(c, nh_design.cluster[k].home, t);
    } else {
        bring(c, k, t);
        mark(c, k);
    }
}

/* Something in the cluster is about to change at once. */
static void disturb(nh_circuit *c, int k, nh_time t) {
    interrupt(c, k, t);
    jump(c, k);
}

/* A voltage behind a coil has jumped by less than SLIGHT_JUMP, or a load by what is hardly felt: everything goes on as
 * it did, with a corner too slight to see. A cluster that began anew each time would never get beyond the crude steps
 * with which it begins. */
static void go_on(nh_circuit *c, int k, nh_time t) {
    interrupt(c, k, t);
    cluster_of(c)[k].still = false;
}

/* Something has changed of which whatever follows within `most` seconds is no part, such as a mean
 * over periods within a hundredth of one: the damped formula goes to where it ends. Unless
 * something else in the cluster is still on its way. */
static void glide(nh_circuit *c, int k, nh_time t, double most) {
    cluster_state *s = &cluster_of(c)[k];
    interrupt(c, k, t);
    double h = smaller(s->order ? s->step : s->glide, most);
    jump(c, k);
    if (h > TICK && !s->joined) {
        s->glide = h;
        s->glides = 2;
    }
}

/* Whether a bridge that no pair of transistors makes up is at work and stands for the mean of its periods. */
static bool averages(const nh_circuit *c, const nh_element_def *e, nh_time t) {
    return c->averaged && e->kind == NH_BRIDGE && e->pair < 0 && e->choke >= 0 &&
           param_at(c, e->param + LEG_ON, t) >= 0.5;
}

/* V: the mean at the middle of a bridge that switches moves by so much when its duty changes by `by`. */
static double shifted(const nh_circuit *c, const nh_element_def *e, nh_time t, double by) {
    return by * (value_at(c, e->cluster, e->at[0], t) - value_at(c, e->cluster, e->at[2], t));
}

/* The mean at the middle of a bridge has moved by so many volts, and nothing else has changed. Nobody sees that for a
 * hundredth of the period, and for up to a quarter if the current of the coil hardly notices. */
static void shift_mean(nh_circuit *c, const nh_element_def *e, nh_time t, double volts, double hertz) {
    double period = 1 / at_least(hertz, 1);
    double most = STAIR_AMPS * choke_henries(c, &nh_design.element[e->choke], t) / at_least(fabs(volts), 1e-9);
    glide(c, e->cluster, t, smaller(period / 4, larger(period / 100, most)));
}

/* Whether nobody sees at once that a load takes so much more from its net: within a nanosecond the capacitors there let
 * it move by next to nothing. Only beside a motor, whose model tells what it induces and what it takes every 10 us. The
 * loop of a converter answers a load, and would get the end of a step in place of its corner. */
static bool hardly_felt(const nh_circuit *c, const nh_element_def *e, double amps) {
    const nh_cluster_def *k = &nh_design.cluster[e->cluster];
    bool motor = false;
    for (int i = k->elements; i < k->elements + k->element_count && !motor; i++)
        motor = nh_design.element[i].behind >= 0;
    double volts = 0;
    for (int i = 0; i < 2 && motor; i++)
        volts += e->at[i] ? fabs(amps) * 1e-9 / at_least(grounded(c, e->at[i], 1e-9), 1e-15) : 0;
    return motor && volts < c->band / 100;
}

static void set_part_load(nh_circuit *c, int i, nh_time t, double amps) {
    const nh_load_def *d = &nh_design.load[i];
    load_state *q = &load_of(c)[i];
    if (q->asked == amps)
        return;
    if (d->tap >= 0) {
        count_load(c, i, t);
        q->asked = amps;
        set_load(c, i, t);
    } else if (d->tie >= 0) {
        disturb(c, nh_design.pin[d->pin].cluster, t);
        q->asked = amps;
    } else {
        q->asked = amps;
    }
}

/* The side to which a pin drives its net, or NH_Z. */
static nh_out side_of(const nh_circuit *c, int pin) {
    nh_out out = (nh_out)pin_of(c)[pin].out;
    return out == NH_HIGH && nh_design.pin[pin].open_drain ? NH_Z : out;
}

/* Outputs that take turns on a wire overlap for as long as their gates take, and no datasheet promises less. */
#define TAKE_TURNS 20000 /* ps */

/* The outputs of a net have worked against each other up to now. */
static void count_fight(nh_circuit *c, int net, nh_time t) {
    fight_state *f = &fight_of(c)[net];
    if (nh_design.net[net].cluster < 0 || f->highs == 0 || f->lows == 0 || t < f->since + TAKE_TURNS)
        return;
    double seconds = (double)(t - f->since) * TICK;
    f->count++;
    f->seconds += seconds;
    if (seconds <= f->longest)
        return;
    int pins[NH_HIGH + 1] = {-1, -1, -1};
    for (int i = nh_design.pins - 1; i >= 0; i--)
        if (nh_design.pin[i].net == net)
            pins[side_of(c, i)] = i;
    const nh_pin_def *high = &nh_design.pin[pins[NH_HIGH]], *low = &nh_design.pin[pins[NH_LOW]];
    const double *x = x_of(c);
    double v = node_volts(c, t, high->cluster, high->at),
           from = high->high_volts != 0 ? high->high_volts : x[high->high];
    f->longest = seconds;
    f->began = (double)f->since;
    f->high = pins[NH_HIGH];
    f->low = pins[NH_LOW];
    f->volts = v;
    f->amps = larger(0, smaller((from - v) * high->drive, (v - x[low->low]) * low->drive));
}

/* An output of the net lets go or drives, `by` more of them to this side. */
static void change_side(nh_circuit *c, int net, nh_time t, nh_out side, int by) {
    fight_state *f = &fight_of(c)[net];
    if (side == NH_Z)
        return;
    bool fought = f->highs > 0 && f->lows > 0;
    *(side == NH_HIGH ? &f->highs : &f->lows) += by;
    if (!fought)
        f->since = t;
}

static void set_pin(nh_circuit *c, int pin, nh_time t, nh_out out, nh_out pull) {
    pin_state *p = &pin_of(c)[pin];
    if (p->out == out && p->pull == pull)
        return;
    int net = nh_design.pin[pin].net;
    if (nh_design.pin[pin].cluster >= 0)
        disturb(c, nh_design.pin[pin].cluster, t);
    if (net >= 0 && p->out != out) {
        fight_state *f = &fight_of(c)[net];
        nh_out side = side_of(c, pin);
        if (side == NH_HIGH ? f->highs == 1 : side == NH_LOW && f->lows == 1)
            count_fight(c, net, t);
        change_side(c, net, t, side, -1);
        p->out = (uint8_t)out;
        change_side(c, net, t, side_of(c, pin), 1);
    }
    p->out = (uint8_t)out;
    p->pull = (uint8_t)pull;
    rewire(c, pin);
}

static void change_element(nh_circuit *c, int element, nh_time t) {
    int k = nh_design.element[element].cluster;
    if (k < 0)
        return;
    refresh(c, element, t);
    /* Bridges with the same coil or motor share its ripple. */
    const nh_element_def *e = &nh_design.element[element];
    if (c->averaged && e->choke >= 0) {
        int first = e->kind == NH_BRIDGE ? element : e->choke, i = first;
        do
            refresh(c, i, t);
        while ((i = nh_design.element[i].mate) != first);
    }
    for (int i = first_below(e); i >= 0; i = next_below(e, i))
        refresh(c, i, t);
    examine(c, k);
}

static void set_pair(nh_circuit *c, int pair, const nh_half *how, nh_time t) {
    int element = nh_design.pair[pair].bridge, k = nh_design.element[element].cluster;
    if (!memcmp(&pair_of(c)[pair], how, sizeof *how))
        return;
    const nh_half *was = &pair_of(c)[pair];
    const nh_element_def *e = &nh_design.element[element];
    nh_half same = *how;
    memcpy(same.on, was->on, sizeof same.on);
    if (how->hertz > 0 && !memcmp(&same, was, sizeof same))
        shift_mean(c, e, t, shifted(c, e, t, (how->on[0] - how->on[1] - was->on[0] + was->on[1]) / 2), how->hertz);
    else if (how->hertz > 0 && was->hertz > 0)
        glide(c, k, t, 0.01 / how->hertz);
    else
        disturb(c, k, t);
    if (how->hertz > 0 && pair_of(c)[pair].hertz == 0)
        begin_even(c, &nh_design.pair[pair], how);
    pair_of(c)[pair] = *how;
    for (int side = 0; side < 2; side++)
        refresh(c, nh_design.pair[pair].fet[side], t);
    change_element(c, element, t);
}

/* A bridge that switches takes most new values when its next period begins. */
static void tell_leg(nh_circuit *c, int element, nh_time t) {
    const nh_element_def *e = &nh_design.element[element];
    leg_state *q = &leg_of(c)[e->slot];
    if (q->next == NH_NEVER || t % q->period == 0 || param_at(c, e->param + LEG_ON, t) < 0.5)
        turn_leg(c, element, t);
    else
        q->next = earlier(q->next, t - t % q->period + q->period);
}

static void switch_off(nh_circuit *c, int part, nh_time t) {
    const nh_part_def *d = &nh_design.part[part];
    part_state *p = &part_of(c)[part];
    p->on = false;
    p->pause = p->pause == 0 || t - p->since >= LASTING ? PAUSE : earlier(2 * p->pause, LASTING);
    p->ready = t + p->pause;
    for (int i = d->pins; i < d->pins + d->pin_count; i++) {
        set_pin(c, i, t, NH_Z, NH_Z);
        if (nh_design.pin[i].load >= 0)
            set_part_load(c, nh_design.pin[i].load, t, 0);
        if (nh_design.pin[i].watch >= 0) {
            watch_of(c)[nh_design.pin[i].watch].high = false;
            cross_of(c)[nh_design.pin[i].watch] = NH_NEVER;
        }
    }
    for (int i = d->params; i < d->params + d->param_count; i++) {
        if (!param_of(c)[i].covered)
            continue;
        int element = nh_design.param_element[i];
        const nh_element_def *e = &nh_design.element[element];
        if (e->cluster >= 0)
            disturb(c, e->cluster, t);
        param_of(c)[i].covered = false;
        if (is_switching(c, e) && e->cluster >= 0)
            tell_leg(c, element, t);
        change_element(c, element, t);
    }
    for (int i = 0; i < nh_design.pairs; i++) {
        if (nh_design.pin[nh_design.pair[i].pin[0]].part == part)
            set_pair(c, i, &(nh_half){0}, t);
    }
    look_away(c, part);
    enqueue(c, GOES_OFF, part, 0, (nh_event){NH_EV_POWER, part, false});
}

static void switch_on(nh_circuit *c, int part, nh_time t) {
    const nh_part_def *d = &nh_design.part[part];
    part_of(c)[part].on = true;
    part_of(c)[part].since = t;
    enqueue(c, COMES_ON, part, 0, (nh_event){NH_EV_POWER, part, true});
    for (int i = d->pins; i < d->pins + d->pin_count; i++) {
        int w = nh_design.pin[i].watch;
        if (w < 0)
            continue;
        const nh_watch_def *f = &nh_design.watch[w];
        watch_state *q = &watch_of(c)[w];
        levels(c, w, x_of(c), t, &q->up, &q->down);
        double v = value_at(c, f->cluster, f->at, t);
        q->high = v >= q->up;
        q->doubt = q->deep = q->back = false;
        q->sure = is_steady(c, w) && beyond(q, v) >= 0 ? v : NAN;
        if (q->high)
            enqueue(c, COMES_ON, part, 1 + i - d->pins, (nh_event){NH_EV_EDGE, i, true});
        aim_again(c, f->cluster, t);
    }
}

static void switch_regulator(nh_circuit *c, int element, bool on, nh_time t) {
    int slot = nh_design.element[element].slot;
    disturb(c, nh_design.element[element].cluster, t);
    regulator_of(c)[slot].on = on;
    regulator_of(c)[slot].since = t;
    change_element(c, element, t);
}

/* A regulator comes on once more. */
static void count_start(nh_circuit *c, int w, nh_time t) {
    const nh_watch_def *d = &nh_design.watch[w];
    watch_state *q = &watch_of(c)[w];
    if (t - q->since > RESTLESS_TIME) {
        q->since = t;
        q->times = 0;
    }
    if (++q->times < RESTLESS)
        return;
    fail(c,
         "the regulator %s goes on and off without end, %d times within the %.3g s up to %.9g s: %s keeps crossing "
         "%.3g V and %.3g V",
         nh_design.part[nh_design.element[d->index].part].name, q->times, seconds(q->since, t), (double)t * TICK,
         nh_design.node[d->at], q->down, q->up);
}

/* Regulators and parts whose level is reached now. The voltages at t are solved
 * with the charge that really was drawn, so that the moment does not depend on
 * when the clusters met the last time. */
static void flip_supplies(nh_circuit *c, int k, nh_time t) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    interrupt(c, k, t);
    int *part = switched_of(c), count = 0;
    for (int i = d->watches; i < d->watches + d->watch_count; i++) {
        const nh_watch_def *f = &nh_design.watch[i];
        watch_state *q = &watch_of(c)[i];
        if (f->kind == NH_CELL || cross_of(c)[i] > t)
            continue;
        cross_of(c)[i] = NH_NEVER;
        levels(c, i, x_of(c), t, &q->up, &q->down);
        double v = x_of(c)[f->at];
        bool turns = q->high ? v <= q->down + CLOSE_ENOUGH : v >= q->up - CLOSE_ENOUGH;
        q->high ^= turns;
        if (f->kind == NH_POWERED) {
            const part_state *p = &part_of(c)[f->index];
            if (p->on ? !q->high : q->high && t >= p->ready)
                part[count++] = f->index;
        } else if (turns) {
            if (q->high)
                count_start(c, i, t);
            switch_regulator(c, f->index, q->high, t);
        }
    }
    for (int i = 0; i < count; i++)
        if (part_of(c)[part[i]].on)
            switch_off(c, part[i], t);
        else
            switch_on(c, part[i], t);
}

/* A spark at a net cuts off what the harness has there, or gives it back. */
static void touch_harness(nh_circuit *c, int net, nh_time t) {
    weigh_nets(c);
    for (int i = 0; i < nh_design.elements; i++) {
        const nh_element_def *e = &nh_design.element[i];
        bool touches = false;
        for (int j = 0; e->harness && e->cluster >= 0 && j < TERMINALS; j++)
            touches |= e->at[j] && net_at(e->at[j]) == net;
        if (!touches)
            continue;
        disturb(c, e->cluster, t);
        change_element(c, i, t);
    }
}

static void set_injection(nh_circuit *c, int net, const nh_injection *what, nh_time t) {
    injection_state *q = &injection_of(c)[net];
    bool spark = q->what.kind == NH_INJ_DISCHARGE || what->kind == NH_INJ_DISCHARGE;
    c->injections += (what->kind != NH_INJ_NONE) - (q->what.kind != NH_INJ_NONE);
    q->what.kind = what->kind;
    q->what.volts = q->inner = what->volts;
    q->what.amplitude = what->amplitude;
    q->what.hertz = what->hertz;
    q->what.farads = what->farads;
    q->what.ohms = what->ohms;
    q->siemens = 1 / at_least(what->ohms, LEAST_OHMS);
    q->took = 0;
    q->start = t;
    q->end = what->kind == NH_INJ_DISCHARGE ? after(t, 20 * what->farads / q->siemens) : NH_NEVER;
    if (spark)
        touch_harness(c, net, t);
    examine(c, nh_design.net[net].cluster);
}

/* What ramped has arrived, or a spark is over. */
static void pass_corner(nh_circuit *c, int k) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    nh_time t = cluster_of(c)[k].at;
    jump(c, k);
    for (int i = d->elements; i < d->elements + d->element_count; i++)
        if (is_switching(c, &nh_design.element[i]) && leg_of(c)[nh_design.element[i].slot].next <= t)
            turn_leg(c, i, t);
    follow_ramps(c, k, t);
    for (int p = d->at; p < d->at + d->nodes; p++) {
        int net = nh_design.net_of[p];
        if (net >= 0 && injection_of(c)[net].what.kind == NH_INJ_DISCHARGE && injection_of(c)[net].end <= t)
            set_injection(c, net, &(nh_injection){.kind = NH_INJ_NONE}, t);
    }
    examine(c, k);
}

/* ------------------------------------------------------------- what is due */

static void run_supply(nh_circuit *c, int u, nh_time t) {
    const cluster_state *s = &cluster_of(c)[u];
    if (flip_cells(c, u, t) <= t)
        flip_supplies(c, u, t);
    if (s->eyed && !s->stale)
        watch_out(c, u, t);
    for (int i = 0; i < supply_of(c)[u].joined && !s->stale; i++) {
        int k = members_of(c, u)[i];
        if (due_at(c, cluster_leaf(k)) <= t && flip_cells(c, k, t) <= t)
            flip_supplies(c, k, t);
        if (cluster_of(c)[k].eyed && !cluster_of(c)[k].stale && due_at(c, cluster_leaf(k)) <= t) {
            watch_out(c, k, t);
            set_cluster_due(c, k, aim(c, k, t));
        }
    }
    if (s->stale)
        return;
    bool exchange = s->end <= t || (s->rest && s->nap <= t);
    for (int i = first_tap(u); i < past_tap(u); i++)
        exchange |= due_at(c, tap_leaf(i)) <= t;
    if (exchange) {
        if (!supply_of(c)[u].calm || !widen(c, u, t))
            supply_to(c, u, t);
        return;
    }
    for (int i = first_tap(u); i < past_tap(u); i++) {
        const tap_state *q = &tap_of(c)[i];
        double v = value_at(c, u, nh_design.tap[i].at, t);
        if (q->drift > t && q->stray > t)
            continue;
        if (q->drift <= t)
            publish(c, i, stair(c, i, v, t), t);
        else
            tell_fine(c, i, v, t);
        set_drift(c, i, t);
    }
    set_supply_due(c, u, aim(c, u, t));
}

static void run_signal(nh_circuit *c, int k, nh_time t) {
    cluster_state *s = &cluster_of(c)[k];
    nh_time next = flip_cells(c, k, t);
    if (next <= t) {
        flip_supplies(c, k, t);
        next = NH_NEVER;
    }
    if (s->stale)
        return;
    if (s->eyed) {
        watch_out(c, k, t);
        next = earlier(next, aim_eyes(c, k, t));
    }
    if (s->closed && s->bend <= t)
        find_bend(c, k, t);
    if (s->closed ? earlier(s->bend, s->piece) <= t : s->end <= t || (s->rest && s->nap <= t))
        interrupt(c, k, t);
    else
        /* On its way to a goal a net crosses each level once. */
        set_cluster_due(c, k, s->closed ? next : earlier(aim(c, k, t), s->rest ? s->nap : NH_NEVER));
}

/* Everything that happens at time t, the supplies first. */
static void run(nh_circuit *c, nh_time t) {
    const nh_time *due = due_of(c);
    while (first_due(c) <= t && !c->failed) {
        int leaf = c->front;
        if (due[1] <= t) {
            int i = 1;
            while (i < c->leaves)
                i = 2 * i + (due[2 * i] > t);
            i -= c->leaves;
            leaf = c->first <= t && leaf < i ? leaf : i;
        }
        if (leaf < nh_design.supplies)
            run_supply(c, leaf, t);
        else if (leaf < nh_design.supplies + nh_design.taps)
            run_supply(c, nh_design.tap[leaf - nh_design.supplies].cluster, t);
        else
            run_signal(c, leaf - nh_design.taps, t);
    }
}

/* Changes come at times up to which everything is known. Whoever did not ask before
 * is brought there now. */
static void catch_up(nh_circuit *c, nh_time t) {
    if (t < c->now)
        fail(c, "the circuit was asked to go back from %.12g s to %.12g s", (double)c->now * TICK, (double)t * TICK);
    while (!c->failed) {
        bool behind = false;
        for (int u = 0; u < nh_design.supplies; u++)
            behind |= cluster_of(c)[u].stale && cluster_of(c)[u].at < t;
        for (int i = 0; i < c->stale_count; i++)
            behind |= cluster_of(c)[stale_of(c)[i]].at < t;
        if (behind)
            plan(c);
        nh_time next = first_due(c);
        if (next >= t)
            break;
        run(c, next);
    }
    c->now = t;
}

/* A copy of a circuit that has gone on by itself, see planned_once(). It belongs to nobody's state: a snapshot has
 * none. */
static struct {
    const nh_circuit *of; /* unchanged since then, or NULL */
    nh_circuit *copy, *settled;
    int supply; /* settled at the time `at`, or -1 */
    nh_time at;
} ahead;

void nh_circuit_changed(void) {
    ahead.of = 0;
}

/* ------------------------------------------------------------------- time */

static void start_measuring(nh_circuit *c, nh_time t);

void nh_circuit_start(nh_circuit *c, nh_fidelity f, const double *param, double ambient_c) {
    nh_circuit_changed();
    memset(c, 0, nh_circuit_size());
    uint32_t at = (uint32_t)aligned(sizeof(nh_circuit));
#define X(type, name, count)                                                                                           \
    c->offset.name = at;                                                                                               \
    at += (uint32_t)aligned(sizeof(type) * (size_t)(count));
    ARRAYS(X)
#undef X
    c->band = f == NH_FAST ? 1e-3 : 0.1e-3;
    double share = f == NH_FAST ? EXACT_SHARE : EXACT_SUPPLY_SHARE;
    c->supplies = (tolerance){200e-6 * share, 0.05e-2 * share};
    c->signals = f == NH_FAST ? (tolerance){1e-3 * FAST_SHARE, 0.2e-2 * FAST_SHARE}
                              : (tolerance){200e-6 * EXACT_SHARE, 0.05e-2 * EXACT_SHARE};
    c->steep = f == NH_FAST ? FAST_CURVE : EXACT_CURVE;
    c->ambient.from = c->ambient.to = ambient_c;
    c->leaves = leaves();
    c->first = NH_NEVER;
    c->front = -1;
    c->meters = meter_count();
    for (int i = 0; i < 2 * c->leaves; i++)
        due_of(c)[i] = NH_NEVER;
    for (int i = 0; i < nh_design.params; i++)
        param_of(c)[i].given.from = param_of(c)[i].given.to = param[i];
    c->fade = c->per_fade = 1;
    for (int u = 0; u < nh_design.supplies; u++) {
        supply_of(c)[u].rests = 1;
        supply_of(c)[u].enough = WATCHED;
    }
    for (int g = 0; g < nh_design.gauges; g++)
        gauge_of(c)[g].crest = NH_NEVER;
    for (int i = 0; i < nh_design.elements; i++) {
        const nh_element_def *e = &nh_design.element[i];
        for (int n = 0; n < nh_design.taps; n++) {
            const nh_tap_def *d = &nh_design.tap[n];
            if (e->kind == NH_SUPPLY && e->at[0] == d->at)
                tap_of(c)[n].siemens += 1 / at_least(param_at(c, e->param + 1, 0), LEAST_OHMS);
            for (int j = d->copies; e->kind == NH_INDUCTOR && j < d->copies + d->copy_count; j++) {
                int p = nh_design.tap_copies[j];
                if (is_supply(nh_design.cluster_of[p]) && (e->at[0] == p || e->at[1] == p))
                    tap_of(c)[n].per_henry += 1 / at_least(param_at(c, e->param, 0), 1e-15);
            }
        }
    }
    for (int i = 0; i < nh_design.pins; i++)
        rewire(c, i);
    weigh_nets(c);
    c->averaged = f != NH_EXACT;
    c->calls = f == NH_FAST;
    for (int i = 0; i < nh_design.elements; i++) {
        const nh_element_def *e = &nh_design.element[i];
        if (e->cluster >= 0 && is_switching(c, e))
            turn_leg(c, i, 0);
        refresh(c, i, 0);
    }
    set_leeway(c);
    for (int k = 0; k < nh_design.clusters; k++) {
        cluster_state *s = &cluster_of(c)[k];
        s->end = s->bend = s->piece = NH_NEVER;
        s->closed = nh_design.cluster[k].simple;
        s->start = FIRST_STEP;
        s->cells = true;
        for (int i = 0; i < nh_design.cluster[k].watch_count; i++)
            s->cells &= nh_design.watch[nh_design.cluster[k].watches + i].kind == NH_CELL;
        examine(c, k);
        jump(c, k);
        mark(c, k);
    }
    for (int i = 0; i < nh_design.taps; i++) {
        weigh_tap(c, i);
        tap_of(c)[i].drift = tap_of(c)[i].stray = NH_NEVER;
        tap_of(c)[i].fine = fine_band(c, i);
    }
    start_measuring(c, 0);
    for (int i = 0; i < nh_design.parts; i++)
        if (nh_design.part[i].watch < 0)
            switch_on(c, i, 0);
}

nh_time nh_circuit_next(nh_circuit *c) {
    if (c->polled < c->queued)
        return c->now;
    if (!is_planned(c)) {
        nh_circuit_changed();
        plan(c);
    }
    return c->failed ? NH_NEVER : first_due(c);
}

void nh_circuit_advance(nh_circuit *c, nh_time t) {
    nh_circuit_changed();
    if (c->polled == c->queued)
        c->polled = c->queued = 0;
    catch_up(c, t);
    c->now = t;
    run(c, t);
}

bool nh_circuit_event(nh_circuit *c, nh_event *e) {
    if (c->polled == c->queued)
        return false;
    *e = queue_of(c)[c->polled++].event;
    return true;
}

/* ---------------------------------------------------------------- changes */

static const nh_pin_def *pin_named(nh_circuit *c, int pin) {
    if (pin >= 0 && pin < nh_design.pins)
        return &nh_design.pin[pin];
    fail(c, "the circuit has %d pins, there is no number %d", nh_design.pins, pin);
    return 0;
}

void nh_circuit_drive(nh_circuit *c, nh_time t, int pin, nh_out out) {
    nh_circuit_changed();
    const nh_pin_def *d = pin_named(c, pin);
    if (!d || !part_of(c)[d->part].on)
        return;
    if (d->drive == 0 && out != NH_Z) {
        fail(c, "%s is driven but has no output stage", d->name);
        return;
    }
    catch_up(c, t);
    if (!c->failed)
        set_pin(c, pin, t, out, (nh_out)pin_of(c)[pin].pull);
}

void nh_circuit_pull(nh_circuit *c, nh_time t, int pin, nh_out pull) {
    nh_circuit_changed();
    const nh_pin_def *d = pin_named(c, pin);
    if (!d || !part_of(c)[d->part].on)
        return;
    if (d->pull == 0 && pull != NH_Z) {
        fail(c, "%s is pulled but is no digital pin", d->name);
        return;
    }
    catch_up(c, t);
    if (!c->failed)
        set_pin(c, pin, t, (nh_out)pin_of(c)[pin].out, pull);
}

void nh_circuit_load(nh_circuit *c, nh_time t, int pin, double amps) {
    nh_circuit_changed();
    const nh_pin_def *d = pin_named(c, pin);
    if (!d || !part_of(c)[d->part].on)
        return;
    if (d->load < 0 || !is_number(amps)) {
        fail(c, "%s cannot draw %g A: %s", d->name, amps, d->load < 0 ? "it is no supply pin" : "that is no number");
        return;
    }
    catch_up(c, t);
    if (!c->failed)
        set_part_load(c, d->load, t, amps);
}

/* What else goes by a parameter of this element. */
static void tell_others(nh_circuit *c, nh_time t, int element) {
    for (int i = 0; i < nh_design.pairs; i++) {
        const nh_pair_def *d = &nh_design.pair[i];
        bool of = d->fet[0] == element || d->fet[1] == element || d->resistor[0] == element ||
                  d->resistor[1] == element || d->shunt == element;
        if (of && pair_of(c)[i].hertz > 0) {
            disturb(c, nh_design.element[d->bridge].cluster, t);
            change_element(c, d->bridge, t);
        }
    }
    for (int i = 0; nh_design.element[element].kind == NH_LDO && i < nh_design.watches; i++) {
        const nh_watch_def *d = &nh_design.watch[i];
        if (d->kind != NH_ENABLE || d->index != element || d->cluster < 0)
            continue;
        interrupt(c, d->cluster, t);
        drop_forms(c, d->cluster);
    }
}

void nh_circuit_param(nh_circuit *c, nh_time t, int param, double value, nh_time end, bool tuned) {
    nh_circuit_changed();
    if (param < 0 || param >= nh_design.params || !is_number(value)) {
        fail(c, "element parameter %d of %d cannot be set to %g", param, nh_design.params, value);
        return;
    }
    int element = nh_design.param_element[param];
    const nh_element_def *e = &nh_design.element[element];
    if (tuned && !part_of(c)[e->part].on)
        return;
    catch_up(c, t);
    if (c->failed)
        return;
    param_state *q = &param_of(c)[param];
    const nh_ramp *now = param_ramp(c, param);
    bool hidden = q->covered && !tuned, same = now->end <= t && now->to == value;
    nh_ramp next = {
        .from = hidden ? ramp_at(&q->given, t) : ramp_at(now, t), .to = value, .start = t, .end = end > t ? end : t};
    double by = next.to - next.from;
    bool waits =
        is_switching(c, e) && e->cluster >= 0 && leg_of(c)[e->slot].next != NH_NEVER && param - e->param != LEG_ON;
    if (!hidden && !same && e->cluster >= 0) {
        if (waits)
            interrupt(c, e->cluster, t);
        else if (c->averaged && e->behind >= 0 && param == e->param && end <= t && fabs(by) < SLIGHT_JUMP)
            go_on(c, e->cluster, t);
        else if (c->averaged && e->behind >= 0 && param == e->param && end <= t)
            glide(c, e->cluster, t, unseen(param_at(c, nh_design.element[e->behind].param, t), by));
        else if (c->averaged && e->kind == NH_LOAD && param == e->param && end <= t && hardly_felt(c, e, by))
            go_on(c, e->cluster, t);
        else if (averages(c, e, t) && param - e->param == LEG_DUTY && end <= t)
            shift_mean(c, e, t, shifted(c, e, t, by), param_at(c, e->param + LEG_HERTZ, t));
        else if (averages(c, e, t) && param - e->param <= LEG_HERTZ && end <= t)
            glide(c, e->cluster, t, 0.01 / at_least(param_at(c, e->param + LEG_HERTZ, t), 1));
        else
            disturb(c, e->cluster, t);
    }
    if (e->kind == NH_SWITCH && e->limited && e->cluster >= 0 && !hidden && next.from >= 0.5 && value < 0.5)
        part_contacts(c, e, t,
                      (e->at[0] ? node_volts(c, t, e->cluster, e->at[0]) : 0) -
                          (e->at[1] ? node_volts(c, t, e->cluster, e->at[1]) : 0));
    *(tuned ? &q->tuned : &q->given) = next;
    q->covered |= tuned;
    if (hidden || same)
        return;
    if (is_switching(c, e) && e->cluster >= 0)
        tell_leg(c, element, t);
    change_element(c, element, t);
    tell_others(c, t, element);
}

double nh_circuit_given(const nh_circuit *c, nh_time t, int param) {
    return ramp_at(&param_of(c)[param].given, t);
}

void nh_circuit_lean(nh_circuit *c, nh_time t, int param, double by) {
    nh_circuit_changed();
    if (param < 0 || param >= nh_design.params || !is_number(by)) {
        fail(c, "element parameter %d of %d cannot be moved by %g", param, nh_design.params, by);
        return;
    }
    param_state *q = &param_of(c)[param];
    if (by != 0) {
        nh_circuit_param(c, t, param, ramp_at(&q->given, t) + by, t, true);
        return;
    }
    if (!q->covered)
        return;
    int element = nh_design.param_element[param];
    const nh_element_def *e = &nh_design.element[element];
    catch_up(c, t);
    if (c->failed)
        return;
    if (e->cluster >= 0)
        disturb(c, e->cluster, t);
    q->covered = false;
    if (is_switching(c, e) && e->cluster >= 0)
        tell_leg(c, element, t);
    change_element(c, element, t);
    tell_others(c, t, element);
}

bool nh_circuit_half(nh_circuit *c, nh_time t, int high, int low, const nh_half *how) {
    nh_circuit_changed();
    int pair = pair_at(high);
    if (!pin_named(c, high) || !pin_named(c, low))
        return false;
    if (!is_sane(how)) {
        fail(c, "%s is told to switch with values that make no sense", nh_design.pin[high].name);
        return false;
    }
    if (pair < 0 || nh_design.pair[pair].pin[1] != low)
        return false;
    if (!c->averaged) {
        /* See nh_circuit_every_pulse(). The part hears of it with this answer, and takes over its gates. */
        catch_up(c, t);
        if (!c->failed)
            set_pair(c, pair, &(nh_half){0}, t);
        return false;
    }
    int element = nh_design.pair[pair].bridge;
    const nh_element_def *e = &nh_design.element[element];
    if (how->hertz > 0 && !has_mean(c, pair, t, how))
        return false;
    catch_up(c, t);
    if (c->failed || !part_of(c)[nh_design.pin[high].part].on)
        return false;
    nh_duo duo;
    bool off = how->hertz == 0;
    if (!off && !make_duo(c, e, t, how, &duo))
        return false;
    set_pair(c, pair, off ? &(nh_half){0} : how, t);
    return true;
}

bool nh_circuit_within(nh_circuit *c, nh_time t, int count, const nh_within *range) {
    (void)c, (void)t, (void)range;
    return count == 0;
}

nh_left nh_circuit_left(const nh_circuit *c, nh_time t) {
    (void)c, (void)t;
    return (nh_left){0};
}

double nh_circuit_taken(const nh_circuit *c, nh_time t, int net) {
    (void)c, (void)t, (void)net;
    return NAN;
}

void nh_circuit_every_pulse(nh_circuit *c, nh_time t) {
    nh_circuit_changed();
    catch_up(c, t);
    if (c->failed || !c->averaged)
        return;
    for (int i = 0; i < nh_design.elements; i++)
        if (nh_design.element[i].kind == NH_BRIDGE && nh_design.element[i].cluster >= 0)
            disturb(c, nh_design.element[i].cluster, t);
    c->averaged = false;
    set_leeway(c);
    for (int i = 0; i < nh_design.elements; i++) {
        const nh_element_def *e = &nh_design.element[i];
        if (e->cluster < 0 || !is_switching(c, e))
            continue;
        turn_leg(c, i, t);
        change_element(c, i, t);
    }
}

void nh_circuit_turn(nh_circuit *c, nh_time t, int param, double angle, double speed, double acceleration) {
    nh_circuit_changed();
    const nh_element_def *e = motor_named(c, param);
    if (!e || e->cluster < 0)
        return;
    if (!is_number(angle) || !is_number(speed) || !is_number(acceleration)) {
        fail(c, "a motor cannot turn at %g rad/s", speed);
        return;
    }
    catch_up(c, t);
    if (c->failed)
        return;
    motor_state *q = &motor_of(c)[e->slot];
    /* Its currents go on without a jump, whatever it induces from now on. */
    double was = speed_of(q, t), off = fabs(angle_of(q, t) - angle);
    bool still = q->acceleration == 0 && acceleration == 0;
    bool same = still && was == speed && (speed == 0 || off < 1e-9);
    if (same && speed != 0)
        return;
    if (!same)
        interrupt(c, e->cluster, t);
    /* What a shaft with some inertia induces has no jumps, only corners too slight to see. A cluster that
     * began anew each time would never get beyond the crude steps with which it begins. */
    bool slight = !same && fabs(speed - was) * param_at(c, e->param + 2, t) < SLIGHT_JUMP;
    *q = (motor_state){.since = t, .angle = angle, .speed = speed, .acceleration = acceleration, .impulse = q->impulse};
    if (slight) {
        refresh(c, nh_design.param_element[param], t);
        look_busy(c, e->cluster);
        cluster_of(c)[e->cluster].still = false;
    } else if (!same) {
        change_element(c, nh_design.param_element[param], t);
    }
}

void nh_circuit_ambient(nh_circuit *c, nh_time t, double celsius, nh_time end) {
    nh_circuit_changed();
    if (!is_number(celsius)) {
        fail(c, "the ambient temperature is no number");
        return;
    }
    catch_up(c, t);
    if (c->failed)
        return;
    for (int i = 0; i < nh_design.elements; i++)
        if (nh_design.element[i].cluster >= 0 && is_warm(c, &nh_design.element[i], t))
            disturb(c, nh_design.element[i].cluster, t);
    c->ambient = (nh_ramp){.from = ramp_at(&c->ambient, t), .to = celsius, .start = t, .end = end > t ? end : t};
    for (int i = 0; i < nh_design.elements; i++)
        if (is_warm(c, &nh_design.element[i], t))
            change_element(c, i, t);
}

void nh_circuit_inject(nh_circuit *c, nh_time t, int net, const nh_injection *what) {
    nh_circuit_changed();
    bool known = net >= 0 && net < nh_design.nets;
    bool sane = is_number(what->volts) && is_number(what->amplitude) && is_number(what->ohms);
    sane &= what->kind != NH_INJ_SINE || (what->hertz > 0 && what->hertz <= 1e10);
    sane &= what->kind != NH_INJ_DISCHARGE || (what->farads > 0 && is_number(what->farads));
    if (!known || (what->kind != NH_INJ_NONE && !sane)) {
        fail(c, "nothing can be injected into %s with these values",
             known ? nh_design.net[net].name : "a net that is not there");
        return;
    }
    int k = nh_design.net[net].cluster;
    catch_up(c, t);
    if (c->failed || k < 0)
        return;
    disturb(c, k, t);
    set_injection(c, net, what, t);
}

/* -------------------------------------------------------------- questions */

bool nh_circuit_level(const nh_circuit *c, int pin) {
    return pin >= 0 && pin < nh_design.pins && nh_design.pin[pin].watch >= 0 &&
           watch_of(c)[nh_design.pin[pin].watch].high;
}

static nh_circuit *copy_to(nh_circuit *to, const nh_circuit *c, size_t size) {
    if (!to)
        to = malloc(nh_circuit_size());
    if (!to) {
        fputs("out of memory\n", stderr);
        abort();
    }
    memcpy(to, c, size);
    to->silent = true;
    return to;
}

static nh_circuit *planned_copy(const nh_circuit *c) {
    nh_circuit *copy = copy_to(0, c, nh_circuit_size());
    nh_circuit_changed(); /* another one may have lain at this address */
    plan(copy);
    return copy;
}

/* For somebody who wants volts or amperes. What the transistors have borne is many kilobytes, and stays behind. */
static nh_circuit *looks_ahead(nh_circuit *to, const nh_circuit *c) {
    to = copy_to(to, c, c->offset.strain);
    to->ahead = true;
    return to;
}

/* Questions about what is not computed yet are answered by a copy. A machine has megabytes of state, and somebody who
 * looks at a wire asks for all nets around it at once: the copy stays until the circuit changes. */
static const nh_circuit *planned_once(const nh_circuit *c) {
    if (ahead.of == c)
        return ahead.copy;
    ahead.copy = looks_ahead(ahead.copy, c);
    plan(ahead.copy);
    ahead.of = c;
    ahead.supply = -1;
    return ahead.copy;
}

/* Where one of the supplies at rest is with what is drawn now. The windows say how far it can
 * be from where it lies; what leaves them is noticed before it has moved a supply. */
static double calm_volts(const nh_circuit *c, nh_time t, int k, int node) {
    double sag = 0, most = supply_of(c)[k].swing + SOON * c->band;
    for (int i = first_tap(k); i < past_tap(k); i++) {
        const tap_state *q = &tap_of(c)[i];
        double amps = q->amps + q->slope * seconds(q->at, t);
        sag += sag_of(c)[nh_design.tap[i].sag + node] * (amps - q->assumed);
    }
    return lie_of(c)[nh_design.cluster[k].at + node] - smaller(larger(sag, -most), most);
}

static double node_volts(const nh_circuit *c, nh_time t, int k, int p) {
    if (is_supply(k) && supply_of(c)[k].calm && cluster_of(c)[k].at < t)
        return calm_volts(c, t, k, p - nh_design.cluster[k].at);
    return value_at(c, k, p, t);
}

static double net_volts(const nh_circuit *c, nh_time t, int net) {
    int k = nh_design.net[net].cluster;
    return k < 0 ? 0 : node_volts(c, t, k, nh_design.net[net].at);
}

/* Supplies at rest hear only when time goes on that a load is more than they rest with. */
static bool has_news(const nh_circuit *c, nh_time t, int k) {
    bool news = is_supply(k) && supply_of(c)[k].calm && (!is_planned(c) || first_due(c) <= t);
    return cluster_of(c)[k].at < t && (cluster_of(c)[k].stale || news);
}

/* Supplies at rest do not know what has been drawn meanwhile. */
static void settle_up(nh_circuit *c, int k, nh_time t) {
    if (supply_of(c)[k].calm)
        supply_to(c, k, t);
}

/* The circuit as it will be at t, for somebody who asks about cluster k. What one question settles must not show in
 * the answer to the next, or the answers would hang on who asked before. */
static const nh_circuit *settled_copy(const nh_circuit *c, nh_time t, int k) {
    const nh_circuit *copy = planned_once(c);
    if (!is_supply(k) || !supply_of(copy)[k].calm)
        return copy;
    if (ahead.supply != k || ahead.at != t) {
        ahead.settled = looks_ahead(ahead.settled, copy);
        settle_up(ahead.settled, k, t);
        ahead.supply = k;
        ahead.at = t;
    }
    return ahead.settled;
}

static void settle_all(nh_circuit *c, nh_time t) {
    for (int u = 0; u < nh_design.supplies; u++)
        settle_up(c, u, t);
}

/* A net in closed form is told of a supply when that has moved by the band. Two of them on both sides
 * of a shunt hear of it at different moments, and between them would lie the band and not what the shunt
 * says. So who reads small voltages gets the net with the supplies where they are by now. */
static bool follows_supplies(const nh_circuit *c, int k) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    return !is_supply(k) && d->still < NH_STILL && d->nodes == 1 && d->rails > 0 && cluster_of(c)[k].closed &&
           !cluster_of(c)[k].several;
}

/* The supply cluster of which position p of another holds a voltage. */
static int source_of(int p) {
    return nh_design.cluster_of[nh_design.tap[nh_design.tap_of[p]].at];
}

/* s: a net that is quicker has arrived whenever somebody looks. */
#define AT_ONCE 10e-9

/* As settled_copy(), with all supplies settled that a net follows. */
static const nh_circuit *followed_copy(const nh_circuit *c, nh_time t, int k) {
    const nh_circuit *copy = planned_once(c);
    if (ahead.supply != k || ahead.at != t) {
        const nh_cluster_def *d = &nh_design.cluster[k];
        ahead.settled = looks_ahead(ahead.settled, copy);
        for (int p = d->at + 1; p < d->at + 1 + d->rails; p++)
            settle_up(ahead.settled, source_of(p), t);
        ahead.supply = k;
        ahead.at = t;
    }
    return ahead.settled;
}

static double follow_supplies(const nh_circuit *c, nh_time t, int k) {
    const nh_cluster_def *d = &nh_design.cluster[k];
    const cluster_state *s = &cluster_of(c)[k];
    const rail_state *rail = rail_of(c) + s->form * nh_design.positions;
    double tau = form_of(c)[FORMS * k + s->form].tau, more = 0;
    for (int p = d->at + 1; p < d->at + 1 + d->rails; p++) {
        if (rail[p].at_once == 0)
            continue;
        double share = 1 - rail[p].later / rail[p].at_once;
        more += share * (node_volts(c, t, source_of(p), nh_design.tap[nh_design.tap_of[p]].at) - x_of(c)[p]);
    }
    if (tau < AT_ONCE)
        return s->goal + more;
    /* The supply went there evenly, and the net comes behind. */
    double since = seconds(s->at, t), per = since / tau;
    return value_at(c, k, d->at, t) + (per > 1e-6 ? more * (1 - (1 - decay(per)) / per) : 0);
}

double nh_circuit_volts(const nh_circuit *c, nh_time t, int net) {
    if (net < 0 || net >= nh_design.nets)
        return 0;
    int k = nh_design.net[net].cluster;
    if (k < 0)
        return 0;
    bool follows = follows_supplies(c, k);
    const nh_cluster_def *d = &nh_design.cluster[k];
    bool news = has_news(c, t, k);
    for (int p = d->at + 1; follows && p < d->at + 1 + d->rails; p++)
        news |= has_news(c, t, source_of(p));
    if (!news)
        return follows ? follow_supplies(c, t, k) : net_volts(c, t, net);
    const nh_circuit *copy = follows ? followed_copy(c, t, k) : settled_copy(c, t, k);
    return follows_supplies(copy, k) ? follow_supplies(copy, t, k) : net_volts(copy, t, net);
}

static void end_reading(nh_circuit *c, int part) {
    read_state *r = &looked_of(c)[part];
    for (int i = 0; i < r->count; i++) {
        pin_state *p = &pin_of(c)[r->pin[i]];
        if (r->apart[i] > p->apart) {
            p->apart = r->apart[i];
            p->apart_from = r->other[i];
        }
    }
    r->count = 0;
}

bool nh_circuit_is_small(void) {
    return false;
}

/* V s of a net since the start, as its own cluster has them. */
static double counted_until(nh_circuit *c, int net, nh_time t) {
    int k = nh_design.net[net].cluster;
    const cluster_state *s = &cluster_of(c)[k];
    if (!s->closed)
        count_steps(c, k, earlier(t, s->end));
    else
        count_closed(c, k, t);
    for (int form = 0; form < s->forms; form++)
        settle_form(c, k, form);
    return net_of(c)[net].integral_ever + net_of(c)[net].integral;
}

double nh_circuit_volt_seconds(nh_circuit *c, nh_time t, int pin) {
    int net = nh_design.pin[pin].net, k = net < 0 ? -1 : nh_design.net[net].cluster;
    if (k < 0)
        return 0;
    const nh_cluster_def *d = &nh_design.cluster[k];
    int rails = d->at + d->nodes + d->coils, past = is_supply(k) || d->still >= NH_STILL ? rails : rails + d->rails;
    nh_circuit_changed();
    catch_up(c, t);
    if (is_supply(k))
        settle_up(c, k, t);
    for (int p = rails; p < past; p++)
        settle_up(c, source_of(p), t);
    set_clock(c, t);
    double sum = counted_until(c, net, t);
    /* As in follow_supplies(): between two words of a supply its copy stands still, and the net with it. */
    const rail_state *rail = rail_of(c) + cluster_of(c)[k].form * nh_design.positions;
    for (int p = rails; p < past; p++) {
        int from = nh_design.net_of[nh_design.tap[nh_design.tap_of[p]].at];
        if (from < 0)
            continue;
        hearsay *h = &hearsay_of(c)[p];
        double gap = counted_until(c, from, t) - h->whole - x_of(c)[p] * seconds(h->at, t);
        if (follows_supplies(c, k) && rail[p].at_once != 0)
            h->share = 1 - rail[p].later / rail[p].at_once;
        h->passed += h->share * (gap - h->gap);
        h->gap = gap;
        sum += h->passed;
    }
    return sum;
}

/* Every net is as good as the others here. */
void nh_circuit_look_at(nh_circuit *c, int net) {
    (void)c, (void)net;
}

/* Here a model that looks for itself is what everything else is judged by. */
bool nh_circuit_eye(nh_circuit *c, nh_time t, int pin, double volts) {
    const nh_pin_def *d = &nh_design.pin[pin];
    int k = d->net < 0 ? -1 : nh_design.net[d->net].cluster;
    if (k < 0)
        return true;
    /* The final word looks for itself. A signal sees its supplies `band` too high or too low. */
    if (!c->calls || volts < c->band)
        return false;
    pin_state *q = &pin_of(c)[pin];
    cluster_state *s = &cluster_of(c)[k];
    int p = nh_design.net[d->net].at;
    nh_time soon = !s->closed && !s->several && s->end != NH_NEVER ? earlier(s->end, t + UNDER_WAY) : t + UNDER_WAY;
    if (soon > t && fabs(value_at(c, k, p, soon) - value_at(c, k, p, t)) * UNDER_WAY >= volts * (double)(soon - t))
        return false;
    if (q->by == 0) {
        eyed_of(c)[c->eyes++] = pin;
        s->eyed++;
    }
    q->by = volts;
    q->from = NAN;
    aim_again(c, k, t);
    return true;
}

double nh_circuit_read(nh_circuit *c, nh_time t, int pin) {
    const nh_pin_def *d = &nh_design.pin[pin];
    /* The device asks, not somebody who watches it: what is computed for that belongs to the run, and it would be next
     * in any case. */
    int k = d->net < 0 ? -1 : nh_design.net[d->net].cluster;
    if (k >= 0 && !is_planned(c) && has_news(c, t, k)) {
        nh_circuit_changed();
        plan(c);
    }
    double v = nh_circuit_volts(c, t, d->net);
    read_state *r = &looked_of(c)[d->part];
    if (r->at != t)
        end_reading(c, d->part);
    r->at = t;
    int n = r->count;
    for (int i = 0; i < n; i++)
        if (nh_design.pin[r->pin[i]].net == d->net)
            return v;
    if (d->net < 0 || n == (int)(sizeof r->pin / sizeof *r->pin))
        return v;
    r->pin[n] = pin;
    r->volts[n] = v;
    r->apart[n] = fabs(v);
    r->other[n] = -1;
    for (int i = 0; i < n; i++) {
        double apart = fabs(v - r->volts[i]);
        if (apart < r->apart[i]) {
            r->apart[i] = apart;
            r->other[i] = pin;
        }
        if (apart < r->apart[n]) {
            r->apart[n] = apart;
            r->other[n] = r->pin[i];
        }
    }
    r->count = n + 1;
    return v;
}

/* What flows in one of the coils of a cluster at t. */
/* Coulombs that a battery has given. */
static double used_at(const nh_circuit *c, const nh_element_def *e, nh_time t) {
    const cluster_state *s = &cluster_of(c)[e->cluster];
    double used = coil_amps(c, t, e->coil + 1);
    return s->end == NH_NEVER && t > s->at ? used + battery_of(c)[e->slot].amps * seconds(s->at, t) : used;
}

double nh_circuit_charge(const nh_circuit *c, nh_time t, int param) {
    if (param < 0 || param >= nh_design.params)
        return 0;
    const nh_element_def *e = &nh_design.element[nh_design.param_element[param]];
    if (e->kind != NH_BATTERY || e->cluster < 0)
        return 0;
    const cluster_state *s = &cluster_of(c)[e->cluster];
    if (s->stale && s->at < t)
        return nh_circuit_charge(planned_once(c), t, param);
    return param_at(c, e->param + 10, t) - used_at(c, e, t) / param_at(c, e->param + 9, t);
}

double nh_circuit_torque(const nh_circuit *c, nh_time t, int param) {
    if (param < 0 || param >= nh_design.params)
        return 0;
    const nh_element_def *e = &nh_design.element[nh_design.param_element[param]];
    if ((e->kind != NH_PMSM && e->kind != NH_DCMOTOR) || e->cluster < 0)
        return 0;
    const cluster_state *s = &cluster_of(c)[e->cluster];
    if (s->stale && s->at < t)
        return nh_circuit_torque(planned_once(c), t, param);
    return torque_at(c, e, t);
}

double nh_circuit_impulse(nh_circuit *c, nh_time t, int param) {
    nh_circuit_changed();
    const nh_element_def *e = motor_named(c, param);
    if (!e || e->cluster < 0)
        return 0;
    catch_up(c, t);
    if (c->failed)
        return 0;
    set_clock(c, t);
    count_steps(c, e->cluster, earlier(t, cluster_of(c)[e->cluster].end));
    motor_state *q = &motor_of(c)[e->slot];
    double impulse = q->impulse;
    q->impulse = 0;
    return impulse;
}

double nh_circuit_ambient_now(const nh_circuit *c, nh_time t) {
    return ramp_at(&c->ambient, t);
}

double nh_circuit_param_now(const nh_circuit *c, nh_time t, int param) {
    return param < 0 || param >= nh_design.params ? 0 : param_at(c, param, t);
}

/* Current through an element between nodes at these voltages, A; of a capacitor NAN. */
static double flow_at(const nh_circuit *c, nh_time t, int element, const double *v) {
    const nh_element_def *e = &nh_design.element[element];
    const double *card = card_of(c) + e->card;
    double u = v[0] - v[1];
    switch ((nh_element_kind)e->kind) {
    case NH_INDUCTOR:
    case NH_PMSM:
    case NH_DCMOTOR:
        return coil_amps(c, t, e->coil);
    case NH_BATTERY: {
        const nh_cell *b = (const nh_cell *)card;
        nh_line held = nh_hold(b, used_at(c, e, t));
        double amps = (u - held.k + held.g * used_at(c, e, t) + coil_amps(c, t, e->coil)) / b->ohms;
        return b->both ? amps : smaller(amps, 0);
    }
    case NH_BRIDGE:
        return bridge_flow(c, t, e, v);
    case NH_OPAMP:
    case NH_SENSE: {
        const nh_amp *a = (const nh_amp *)card;
        double vee = v[e->kind == NH_SENSE ? 5 : 4], amps = (coil_amps(c, t, e->coil) - v[2] + vee) * a->per_ohm;
        return smaller(larger(amps, -a->amps), a->amps);
    }
    default:
        return nh_flow((nh_element_kind)e->kind, card, v);
    }
}

/* All voltages are from one moment and as its own cluster reckons with them: a milliohm turns a
 * fraction of a millivolt into amperes that never flowed. */
static double element_amps(const nh_circuit *c, nh_time t, int element) {
    const nh_element_def *e = &nh_design.element[element];
    double v[TERMINALS] = {0};
    for (int i = 0; i < TERMINALS; i++)
        v[i] = e->at[i] ? node_volts(c, t, e->cluster, e->at[i]) : 0;
    return flow_at(c, t, element, v);
}

/* The parts whose currents still swing when Newton's method gives up: "u1, q2". The largest and
 * those that are not much smaller. */
static void name_restless(nh_circuit *c, int k, char *out, size_t size) {
    enum { SHOWN = 3 };
    const nh_cluster_def *d = &nh_design.cluster[k];
    double swing[2 * d->nodes + 1];
    for (int i = 0; i < d->nodes; i++)
        swing[i] = swing[d->nodes + i] = x_of(c)[d->at + i];
    swing[2 * d->nodes] = 0;
    c->hunt = swing;
    solve(c, k, cluster_of(c)[k].at + 1, true, AS_FORESEEN, x_of(c) + d->at);
    c->hunt = 0;
    size_t used = 0;
    int told[SHOWN];
    double largest = 0;
    for (int n = 0; n < SHOWN; n++) {
        double most = 0;
        int part = -1;
        for (int i = d->elements; i < d->elements + d->element_count; i++) {
            const nh_element_def *e = &nh_design.element[i];
            bool known = false;
            for (int j = 0; j < n; j++)
                known |= told[j] == e->part;
            if (known)
                continue;
            double amps[2];
            for (int round = 0; round < 2; round++) {
                double v[TERMINALS] = {0};
                for (int j = 0; j < TERMINALS; j++) {
                    int at = e->at[j] - d->at;
                    v[j] = !e->at[j] ? 0 : at < d->nodes ? swing[round * d->nodes + at] : y_of(c)[e->at[j]];
                }
                amps[round] = e->kind == NH_CAPACITOR ? (v[0] - v[1]) * store_takes(c, e, TICK) / TICK
                                                      : flow_at(c, cluster_of(c)[k].at, i, v);
            }
            double off = fabs(amps[1] - amps[0]);
            if (off > most) {
                most = off;
                part = e->part;
            }
        }
        if (part < 0 || most < largest / 10 || used >= size)
            break;
        largest = larger(largest, most);
        told[n] = part;
        used += (size_t)snprintf(out + used, size - used, "%s%s", n ? ", " : "", nh_design.part[part].name);
    }
}

static void no_solution(nh_circuit *c, int k) {
    char nets[240], parts[240] = "";
    name_nets(k, nets, sizeof nets);
    name_restless(c, k, parts, sizeof parts);
    double at = (double)cluster_of(c)[k].at * TICK;
    if (parts[0])
        fail(c,
             "the circuit around %s has no solution after %.9g s: the current of %s does not settle, not even for the "
             "next picosecond",
             nets, at, parts);
    else
        fail(c,
             "the circuit around %s has no solution after %.9g s: its equations do not even hold for the next "
             "picosecond",
             nets, at);
}

double nh_circuit_amps(nh_circuit *c, nh_time t, int param) {
    if (param < 0 || param >= nh_design.params)
        return NAN;
    int element = nh_design.param_element[param], k = nh_design.element[element].cluster;
    if (k < 0) {
        const nh_element_def *e = &nh_design.element[element];
        double p[PARAMS] = {0};
        for (int i = e->param; i < nh_design.params && nh_design.param_element[i] == element; i++)
            p[i - e->param] = param_at(c, i, t);
        nh_about how = {.open = disconnected(c, e), .warmer = ramp_at(&c->ambient, t) - 25};
        return nh_flow_in_ground((nh_element_kind)e->kind, p, &how);
    }
    if (!has_news(c, t, k))
        return element_amps(c, t, element);
    return element_amps(settled_copy(c, t, k), t, element);
}

bool nh_circuit_half_now(const nh_circuit *c, nh_time t, int high, nh_half_now *now) {
    int pair = pair_at(high);
    *now = (nh_half_now){0};
    if (pair < 0 || pair_of(c)[pair].hertz == 0)
        return false;
    int k = nh_design.element[nh_design.pair[pair].bridge].cluster;
    const nh_circuit *from = cluster_of(c)[k].stale && cluster_of(c)[k].at < t ? planned_once(c) : c;
    look_at_pair(from, t, pair, now);
    return true;
}

/* ----------------------------------------------------------- measurements */

/* Counts everything up to t without touching what is computed ahead. */
static void count_all(nh_circuit *c, nh_time t) {
    set_clock(c, t);
    for (int g = 0; g < nh_design.gauges; g++)
        catch_crest(c, g, t);
    for (int k = 0; k < nh_design.clusters; k++) {
        const cluster_state *s = &cluster_of(c)[k];
        if (nh_design.cluster[k].nodes == 0)
            continue;
        if (!s->closed)
            count_steps(c, k, earlier(t, s->end));
        else
            count_closed(c, k, t);
        for (int form = 0; form < s->forms; form++)
            settle_form(c, k, form);
    }
    for (int i = 0; i < nh_design.loads; i++)
        count_load(c, i, t);
    for (int g = 0; g < nh_design.gauges; g++) {
        gauge_state *q = open_gauge(c, g);
        /* On the way to a turn it may be higher by now than it has ever been. */
        if (q->rises || q->crest != NH_NEVER)
            q->peak = larger(q->peak, fabs(shown_at(c, g, t)));
    }
    note_draw(c, t);
}

static void start_measuring(nh_circuit *c, nh_time t) {
    for (int i = 0; i < nh_design.strains; i++)
        for (int w = 0; w < NH_WIDTHS; w++)
            strain_of(c)[i].width[w].most = 0;
    for (int i = 0; i < nh_design.taps; i++) {
        tap_state *q = &tap_of(c)[i];
        q->least = q->assumed - blur(q->assumed);
        q->most = q->assumed + blur(q->assumed);
    }
    for (int m = 0; m < c->meters; m++) {
        before_of(c)[m] = ever_of(c)[m];
        /* The rows are worked through as if none of them shared its gauge. */
        bool volts = m < nh_design.meters && is_height(nh_design.meter[m].kind);
        peak_of(c)[m] = volts || meter_cluster(m) < 0 ? 0 : is_shared(m) ? ALWAYS : fabs(*low_now(c, m));
    }
    set_clock(c, t);
    for (int g = 0; g < nh_design.gauges; g++) {
        gauge_of(c)[g].peak = fabs(shown_at(c, g, t));
        close_gauge(c, g);
    }
    c->drawn = gauge_peak(c, supply_gauge());
    c->drawn_at = t;
    for (int k = 0; k < nh_design.clusters; k++)
        cluster_of(c)[k].work = 0;
    for (int i = 0; i < FORMS * nh_design.clusters; i++) {
        form_of(c)[i].sweep = NOT_SEEN;
        form_of(c)[i].plain = false;
    }
    for (int i = 0; i < nh_design.nets; i++) {
        net_state *n = &net_of(c)[i];
        double v = net_volts(c, t, i);
        n->min = n->max = n->held_min = n->held_max = v;
        n->short_for = 0;
        n->integral_ever += n->integral;
        n->integral = n->rise = n->fall = n->rises = n->falls = 0;
        n->settled_at = n->inside = NH_NEVER;
        n->lowest_high = ALWAYS;
        n->highest_low = -ALWAYS;
        n->swung_high = ALWAYS;
        n->swung_low = -ALWAYS;
        n->swings = n->flips = 0;
        n->pause = 0;
        n->edge = 0;
        const fight_state *f = &fight_of(c)[i];
        fight_of(c)[i] = (fight_state){.highs = f->highs, .lows = f->lows, .since = t};
    }
    for (int k = 0; k < nh_design.clusters; k++)
        follow_gates(c, k, t);
    for (int i = 0; i < nh_design.gates; i++) {
        gate_state *q = &gate_of(c)[i];
        *q = (gate_state){.changed = t, .from = q->from, .open = q->open};
    }
    for (int i = 0; i < nh_design.stacks; i++)
        stack_of(c)[i] = (stack_state){.amps = stack_of(c)[i].amps, .lone = t};
    for (int i = 0; i < nh_design.pins; i++) {
        pin_state *p = &pin_of(c)[i];
        p->over = -ALWAYS;
        p->clamp_amps = p->clamp_sustained = p->clamp_coulombs = p->doubtful = p->apart = 0;
    }
    for (int i = 0; i < nh_design.parts; i++)
        looked_of(c)[i].count = 0;
    for (int p = 0; p < nh_design.positions; p++)
        over_of(c)[p] = -ALWAYS;
}

void nh_circuit_reset_stats(nh_circuit *c, nh_time t) {
    nh_circuit_changed();
    catch_up(c, t);
    if (c->failed)
        return;
    settle_all(c, t);
    count_all(c, t);
    start_measuring(c, t);
}

static nh_circuit *counted_copy(const nh_circuit *c, nh_time t) {
    nh_circuit *copy = planned_copy(c);
    settle_all(copy, t);
    count_all(copy, t);
    for (int i = 0; i < nh_design.nets; i++)
        count_fight(copy, i, t);
    for (int i = 0; i < nh_design.parts; i++)
        end_reading(copy, i);
    return copy;
}

int nh_circuit_strained(void) {
    return nh_design.strains;
}

void nh_circuit_strains(const nh_circuit *live, nh_time t, nh_strain *out) {
    if (nh_design.strains == 0)
        return;
    nh_circuit *c = counted_copy(live, t);
    for (int i = 0; i < nh_design.strains; i++) {
        strain_state *s = &strain_of(c)[i];
        /* The window that ends at the next edge is the worst of a pulse that has just ended. */
        strain(s, t, t + (((nh_time)NH_NARROWEST / SLICES) << NH_WIDTHS), 0, 0);
        out[i].part = nh_design.element[nh_design.strain[i].element].part;
        out[i].element = nh_design.strain[i].index;
        for (int w = 0; w < NH_WIDTHS; w++) {
            out[i].worst[w].joules = s->width[w].most;
            out[i].worst[w].volts = s->width[w].volts;
            out[i].worst[w].from = s->width[w].from;
        }
    }
    free(c);
}

static double or_never(double x) {
    return fabs(x) < ALWAYS ? x : NAN;
}

static void net_stats(const nh_circuit *c, nh_time t, int i, nh_net_stats *out) {
    net_state last = net_of(c)[i];
    const net_state *n = &last;
    const fight_state *f = &fight_of(c)[i];
    bool settled = n->settled_at != NH_NEVER;
    int cluster = nh_design.net[i].cluster;
    if (last.flips > 0)
        end_swings(&last, last.after != cluster_of(c)[cluster].changed ? cluster_of(c)[cluster].changed : t);
    *out = (nh_net_stats){.min = n->min,
                          .max = n->max,
                          .held_min = n->held_min,
                          .held_max = n->held_max,
                          .volt_seconds = n->integral,
                          .last = net_volts(c, t, i),
                          .settled_at = settled ? (double)n->settled_at * TICK : NAN,
                          .settled_min = settled ? n->settled_min : 0,
                          .settled_max = settled ? n->settled_max : 0,
                          .lowest_high = or_never(n->lowest_high),
                          .highest_low = or_never(n->highest_low),
                          .rise = n->rise,
                          .fall = n->fall,
                          .rises = n->rises,
                          .falls = n->falls,
                          .swings = n->swings,
                          .work = cluster < 0 ? 0 : (double)cluster_of(c)[cluster].work,
                          .fights = f->count,
                          .fought = f->seconds,
                          .fight_seconds = f->longest,
                          .fight_from = f->began,
                          .fight_high = f->high,
                          .fight_low = f->low,
                          .fight_volts = f->volts,
                          .fight_amps = f->amps};
}

static void pin_stats(const nh_circuit *c, int i, nh_pin_stats *out) {
    const nh_pin_def *d = &nh_design.pin[i];
    const pin_state *p = &pin_of(c)[i];
    const net_state *n = &net_of(c)[d->net];
    double over = d->supplied ? larger(p->over, over_of(c)[d->high]) : 0;
    *out = (nh_pin_stats){.min = n->min,
                          .max = n->max,
                          .over_supply = over > -ALWAYS ? over : 0,
                          .drive_amps = gauge_peak(c, supply_gauge() + 1 + i),
                          .clamp_amps = p->clamp_amps,
                          .clamp_sustained_amps = p->clamp_sustained,
                          .clamp_coulombs = p->clamp_coulombs,
                          .doubtful = d->lenient ? 0 : p->doubtful,
                          .apart = p->apart,
                          .apart_from = p->apart_from};
}

/* Integral of a quantity made of several meters. */
static double total(const nh_circuit *c, int gauge, bool ever) {
    const nh_gauge_def *d = &nh_design.gauge[gauge];
    double sum = 0;
    for (int i = d->meters; i < d->meters + d->meter_count; i++) {
        int m = nh_design.gauge_meters[i];
        sum += ever_of(c)[m] - (ever ? 0 : before_of(c)[m]);
    }
    /* In a mean a transistor shows the most that it carries, for its peak, but carries it in its pulse only. */
    for (int i = 0; i < 2 * nh_design.pairs; i++) {
        const nh_pair_def *pair = &nh_design.pair[i / 2];
        if (pair->idle[i % 2] >= 0 && gauge == pair->gauge[i % 2])
            sum -= ever_of(c)[pair->idle[i % 2]] - (ever ? 0 : before_of(c)[pair->idle[i % 2]]);
    }
    return sum;
}

void nh_circuit_stats(const nh_circuit *live, nh_time t, nh_net_stats *nets, nh_pin_stats *pins, nh_part_stats *parts,
                      nh_supply_stats *supply) {
    nh_circuit *c = counted_copy(live, t);
    for (int i = 0; nets && i < nh_design.nets; i++)
        net_stats(c, t, i, &nets[i]);
    for (int i = 0; pins && i < nh_design.pins; i++)
        pin_stats(c, i, &pins[i]);
    for (int i = 0; parts && i < nh_design.parts; i++)
        parts[i] = (nh_part_stats){.coulombs = total(c, 2 * i, false),
                                   .peak_amps = gauge_peak(c, 2 * i),
                                   .peak_volts = nh_design.part[i].volts < 0 ? 0 : peak_of(c)[nh_design.part[i].volts],
                                   .joules = total(c, 2 * i + 1, false),
                                   .peak_watts = gauge_peak(c, 2 * i + 1)};
    for (int m = 0; parts && m < nh_design.meters; m++)
        if (nh_design.meter[m].kind == NH_GATE) {
            nh_part_stats *p = &parts[nh_design.meter[m].part];
            p->gate_volts = larger(p->gate_volts, peak_of(c)[m]);
        }
    for (int i = 0; parts && i < nh_design.besides; i++) {
        const nh_beside_def *d = &nh_design.beside[i];
        nh_part_stats *p = &parts[d->part];
        p->beside_coulombs = larger(p->beside_coulombs, total(c, d->gauge, false));
        p->beside_amps = larger(p->beside_amps, gauge_peak(c, d->gauge));
        p->beside_volts = larger(p->beside_volts, d->volts < 0 ? 0 : peak_of(c)[d->volts]);
    }
    for (int k = 0; parts && k < nh_design.clusters; k++)
        follow_gates(c, k, t);
    for (int i = 0; parts && i < nh_design.gates; i++) {
        const gate_state *q = &gate_of(c)[i];
        nh_part_stats *p = &parts[nh_design.element[nh_design.gate[i].element].part];
        if (q->seconds == 0 || (double)q->on < p->loose_on ||
            (q->on == (p->loose_on > 0) && q->seconds <= p->loose_seconds))
            continue;
        p->loose_seconds = q->seconds;
        p->loose_from = q->began;
        p->loose_volts = q->volts;
        p->loose_across = q->across;
        p->loose_on = q->on;
    }
    for (int i = 0; parts && i < nh_design.stacks; i++) {
        const stack_state *s = &stack_of(c)[i];
        const int *fet = nh_design.stack[i].fet;
        nh_part_stats *p = &parts[nh_design.element[fet[0]].part];
        if (s->joules <= p->together_joules)
            continue;
        p->together = s->count;
        p->together_with = nh_design.element[fet[1]].part;
        p->together_seconds = s->longest;
        p->together_amps = s->amps_then;
        p->together_joules = s->joules;
    }
    if (supply) {
        *supply = (nh_supply_stats){.coulombs = total(c, supply_gauge(), false),
                                    .peak_amps = gauge_peak(c, supply_gauge()),
                                    .peak_at = c->drawn_at};
        for (int m = 0; m < nh_design.meters; m++)
            supply->joules += nh_design.meter[m].kind == NH_POWER ? ever_of(c)[m] - before_of(c)[m] : 0;
        for (int m = nh_design.meters; m < c->meters; m += 2) {
            supply->coulombs += ever_of(c)[m] - before_of(c)[m];
            supply->joules += ever_of(c)[m + 1] - before_of(c)[m + 1];
        }
    }
    free(c);
}

double nh_circuit_coulombs(const nh_circuit *live, nh_time t, int part) {
    if (part < 0 || part >= nh_design.parts)
        return 0;
    nh_circuit *c = counted_copy(live, t);
    double sum = total(c, 2 * part, true);
    free(c);
    return sum;
}

double nh_circuit_joules(const nh_circuit *live, nh_time t, int part) {
    if (part < 0 || part >= nh_design.parts)
        return 0;
    nh_circuit *c = counted_copy(live, t);
    double sum = total(c, 2 * part + 1, false);
    free(c);
    return sum;
}

void nh_circuit_count(const nh_circuit *c, int net, double *rises, double *falls) {
    bool known = net >= 0 && net < nh_design.nets;
    *rises = known ? net_of(c)[net].rises_ever : 0;
    *falls = known ? net_of(c)[net].falls_ever : 0;
}

void nh_circuit_open(nh_circuit *c, nh_time t, int slot, int net) {
    nh_circuit_changed();
    if (slot < 0 || slot >= NH_WINDOWS || net < 0 || net >= nh_design.nets) {
        fail(c, "there is no window %d on net %d", slot, net);
        return;
    }
    window_state *w = &c->window[slot];
    if (w->open)
        net_of(c)[w->net].windows--;
    net_of(c)[net].windows++;
    w->open = true;
    w->net = net;
    w->since = t;
    w->min = w->max = nh_circuit_volts(c, t, net);
}

void nh_circuit_close(nh_circuit *c, nh_time t, int slot, double *min, double *max) {
    nh_circuit_changed();
    *min = *max = NAN;
    if (slot < 0 || slot >= NH_WINDOWS || !c->window[slot].open)
        return;
    window_state *w = &c->window[slot];
    double v = nh_circuit_volts(c, t, w->net);
    *min = smaller(w->min, v);
    *max = larger(w->max, v);
    w->open = false;
    net_of(c)[w->net].windows--;
    nh_circuit_changed();
}

void nh_circuit_trace(nh_circuit *c, nh_time t, int net, bool on) {
    nh_circuit_changed();
    if (net < 0 || net >= nh_design.nets || net_of(c)[net].traced == on)
        return;
    int k = nh_design.net[net].cluster;
    catch_up(c, t);
    if (c->failed)
        return;
    if (!on && k >= 0 && cluster_of(c)[k].closed)
        count_closed(c, k, t);
    else if (!on && k >= 0)
        count_steps(c, k, earlier(t, cluster_of(c)[k].end));
    net_of(c)[net].traced = on;
    if (on)
        net_of(c)[net].traced_until = NH_NEVER;
    send_point(c, net, t, nh_circuit_volts(c, t, net));
}

void nh_circuit_rest(const nh_circuit *c, nh_time t, int net, void (*point)(void *to, nh_time t, double volts),
                     void *to) {
    if (c->failed || net < 0 || net >= nh_design.nets || !net_of(c)[net].traced)
        return;
    nh_circuit *copy = planned_copy(c);
    rest.net = net;
    rest.point = point;
    rest.to = to;
    nh_circuit_trace(copy, t, net, false);
    rest.point = 0;
    free(copy);
}

uint64_t nh_circuit_solves(const nh_circuit *c) {
    return c->solves;
}

uint64_t nh_circuit_work(const nh_circuit *c) {
    return c->work;
}

const char *nh_circuit_error(const nh_circuit *c) {
    return c->failed ? c->error : 0;
}
