/* Datasheet: AOS, revision 10, April 2012. Highest voltage of the gate, lowest and highest threshold. */
#define TRANSISTORS                                                                                                    \
    P_CHANNEL(ELEMENT_P, PIN_D1, PIN_G1, PIN_S1, 20, 1.3, 2.4),                                                        \
        N_CHANNEL(ELEMENT_N, PIN_D2, PIN_G2, PIN_S2, 20, 1.2, 2.4)
#include "gate.c"
