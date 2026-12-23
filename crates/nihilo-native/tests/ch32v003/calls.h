/* calls.h - lets the firmware puppet.c on the rig call functions of hal.h. */
#ifndef CALLS_H
#define CALLS_H

#include "puppet.h"
#include "rig.h"

/* From the command line: the firmware for a board without remapping and for others, and the
 * package.nhl from which boards get their pins. */
extern const char *firmware[4], *package;
void calls_begin(int argc, char **argv);

/* Switches the chip on and waits until main() runs. */
void board_on(const char *elf);

/* Orders a call: the firmware begins with it when it wakes up, after a millisecond at the
 * latest. */
void order(int function, uint32_t a, uint32_t b, uint32_t c, uint32_t d);
bool is_done(void);
/* The same, and waits for the end, at most ten seconds. Returns what the function did. */
uint32_t call(int function, uint32_t a, uint32_t b, uint32_t c, uint32_t d);
/* Runs until the core is about to enter a function. Returns the time. */
nh_time reaches(const char *name);

/* `data` of the firmware, which buffers of the calls are. */
void put_data(const void *bytes, int n);
void get_data(void *bytes, int n);
void put_word_of(const char *name, uint32_t value);

/* The numbers of hal_mcu.h for a pin of nihilo_native::names. */
uint32_t pin_code(int pin);
/* The number of nihilo_native::names for the name of a pin. */
int pin_named(const char *name);

/* An output of a timer, and the remapping it needs. */
typedef struct output {
    int pin, timer, channel, complementary, remap;
} output;
/* All those of package.nhl. Returns how many there are. */
int all_outputs(const output **list);
/* The second argument of the calls that take an output. */
uint32_t output_code(output o);

/* The other end of a serial line, 8N1; `bit` is the length of a bit in ps. line_sends() returns
 * at once and sends the bytes one after the other from now on. */
void line_sends(int pin, double bit, const void *bytes, int n);
bool line_is_idle(void);
/* What a pin has sent since `from`: the bytes, or 256 for a broken frame. Returns how many. No
 * edge of the frames may be further from its place than `error` bits. */
int line_heard(int pin, nh_time from, double bit, double error, int *bytes, int room);

#endif
