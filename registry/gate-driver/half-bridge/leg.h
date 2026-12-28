/* What the file of a part fills in before it includes half.c. */
#include <math.h>

enum { GROUNDED = -1, SIDES = 2 }; /* the upper one first */

typedef struct leg {
    int in[SIDES];              /* pins; with SINGLE the input and the shutdown */
    int up[SIDES], down[SIDES]; /* parameters of the switches of an output */
    int boot, source;           /* pins of the floating supply, or GROUNDED */
} leg;

typedef struct timing {
    double on[SIDES], off[SIDES]; /* ns from the input to the output */
    double dead;                  /* ns from one output going low to the other going high */
    bool locks;                   /* both inputs high: both outputs low */
    double boot_on, boot_off;     /* V of the floating supply; 0: nobody watches it */
    double most;                  /* V that the floating supply bears */
} timing;
