/* What the file of a part fills in before it includes half.c. */
#include <math.h>

enum { GROUNDED = -1, SIDES = 2 }; /* the upper one first */

typedef struct leg {
    int in[SIDES];                        /* pins; with SINGLE the input and the shutdown, or GROUNDED */
    int up[SIDES], down[SIDES];           /* parameters of the switches of an output: closed */
    int up_ohms[SIDES], down_ohms[SIDES]; /* and their resistance */
    int holds[SIDES];                     /* the elements that hold an output low */
    int boot, source;                     /* pins of the floating supply, or GROUNDED */
    int out[SIDES];                       /* pins, with a floating supply */
    int takes;                            /* parameter: what the driver draws from that */
} leg;

/* The switches of an output are called `<side>_up` and `<side>_down`. */
#define SWITCHES(H, L)                                                                                                 \
    .up = {ELEM_##H##_UP_CLOSED, ELEM_##L##_UP_CLOSED}, .down = {ELEM_##H##_DOWN_CLOSED, ELEM_##L##_DOWN_CLOSED},      \
    .up_ohms = {ELEM_##H##_UP_RON, ELEM_##L##_UP_RON}, .down_ohms = {ELEM_##H##_DOWN_RON, ELEM_##L##_DOWN_RON},        \
    .holds = {ELEMENT_##H##_DOWN, ELEMENT_##L##_DOWN}

typedef struct timing {
    double on[SIDES], off[SIDES]; /* ns from the input to the output */
    double dead;                  /* ns from one output going low to the other going high */
    bool locks;                   /* both inputs high: both outputs low */
    double boot_on, boot_off;     /* V of the floating supply; 0: nobody watches it */
    double most;                  /* V that the floating supply bears */
} timing;
