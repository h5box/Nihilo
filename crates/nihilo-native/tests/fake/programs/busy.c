/* busy.c - counts and never sleeps. */
#include "program.h"

static const instruction code[] = {ADDI(3, 3, 1), XOR(4, 4, 3), ADDI(5, 4, 7), J(0)};

PROGRAM
