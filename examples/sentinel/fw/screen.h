#ifndef SCREEN_H
#define SCREEN_H

#include <stdbool.h>
#include <stdint.h>

/* The display is a convenience: if it is missing, everything else goes on. */
void screen_start(void);
void screen_show(int16_t centi_celsius, uint16_t centi_percent, bool alarm);
void screen_error(void);

#endif
