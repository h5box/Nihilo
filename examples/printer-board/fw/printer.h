/* What the files of this firmware share. Lengths are millimetres, speeds millimetres in a second, temperatures C. */
#ifndef PRINTER_H
#define PRINTER_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

enum { AXES = 4, X = 0, Y = 1, Z = 2, E = 3 };

/* -------- main.c */
/* All that has to go on while something else waits. */
void serve(void);
/* Ends everything that heats or moves until the board is started again, and tells why. */
void fail(const char *why);
bool failed(void);

/* -------- motion.c */
void motion_init(void);
/* To `to`, in a straight line. Waits while sixteen lines are still to be drawn. */
void motion_line(const float to[AXES], float speed);
bool motion_moves(void);
void motion_finish(void);
/* All stands at once, and nobody knows any more where. */
void motion_abort(void);
/* Until its switch closes, or `far` millimetres are gone: false. */
bool motion_seek(int axis, float far, float speed);
/* Where it is taken to be from now on; it stands. */
void motion_set(int axis, float where);
/* Where the carriage is just now. */
float motion_where(int axis);

/* -------- drivers.c */
/* NULL, or what is wrong. */
const char *drivers_init(void);
/* Asks one of the four each time. NULL, or what is wrong. */
const char *drivers_look(void);

/* -------- heat.c */
typedef enum { NOZZLE, BED, HEATERS } heater;
/* Tries the switch that the guard holds. NULL, or what is wrong. */
const char *heat_init(void);
void heat_want(heater which, float celsius);
float heat_wanted(heater which);
float heat_is(heater which);
bool heat_reached(heater which);
/* Often: NULL, or what is wrong. */
const char *heat_serve(void);
void heat_end(void);

#endif
