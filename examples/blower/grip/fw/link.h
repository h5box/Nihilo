/* link.h - the wires to the motor board: `v 12000` there, `s 11987 a 2.31 v 11.42 t 41 e 0` back. */
#ifndef LINK_H
#define LINK_H

#include <stdbool.h>
#include <stdint.h>

/* CMD stays low while the motor board has no supply: nothing of ours feeds it. */
void link_close(void);
/* Right after its supply has come: it listens as soon as it is awake. */
void link_open(void);

/* Every few ms: says the speed every 50 ms, and hears what comes. */
void link_work(uint16_t rpm);
/* Only hears, which goes on after link_close(). */
void link_listen(void);

/* What the motor board calls wrong, as far as it matters here. */
enum { DRIVE_TOO_FEW_VOLTS = 4 };

typedef struct {
    bool any;          /* a line has come since link_open() */
    uint32_t heard_at; /* hal_millis() of the last one */
    uint16_t rpm;
    int32_t takes_ma; /* out of the pack, as it reckons it from the currents of the motor: up to 5 % beside the truth */
    uint8_t error;    /* 0, or what the motor board says is wrong */
} link_state;
extern link_state drive;

#endif
