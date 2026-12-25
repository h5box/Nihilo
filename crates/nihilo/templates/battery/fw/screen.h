#ifndef SCREEN_H
#define SCREEN_H

#include <stdbool.h>
#include <stdint.h>

/* 2150 is 21.50 C, 4000 is 40.00 %. */
void screen_climate(int16_t centi_celsius, uint16_t centi_percent);
void screen_no_sensor(void);
void screen_cell(uint32_t mv, bool low, bool charges);

#endif
