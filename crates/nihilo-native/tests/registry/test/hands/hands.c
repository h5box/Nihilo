/* hands.c - does what it is told. */
#include "nh_model.h"

static void console(nh_part *p, void *memory, uint8_t byte) {
    (void)memory;
    nh_drive(p, PIN_A, byte & 16 ? NH_HIGH : byte & 1 ? NH_Z : NH_LOW);
    nh_drive(p, PIN_B, byte & 2 ? NH_Z : NH_LOW);
    nh_drive(p, PIN_C, byte & 4 ? NH_HIGH : NH_LOW);
    nh_drive(p, PIN_D, byte & 8 ? NH_HIGH : NH_LOW);
}

const nh_model hands = {.name = "hands", .console = console};
