/* The display: carbon dioxide on top, temperature and humidity below, one line of words at the bottom. */
#ifndef SCREEN_H
#define SCREEN_H

#include <stdbool.h>
#include <stdint.h>

#include "air.h"

typedef enum { SCREEN_PREPARING, SCREEN_NUMBERS, SCREEN_BROKEN } screen_mode;

typedef struct {
    screen_mode mode;
    air_level air;
    uint16_t ppm;
    bool climate; /* temperature and humidity are known */
    int16_t tenths_celsius;
    uint8_t percent;
    uint8_t minutes_dark; /* so long the lamp stays off, 0 if it is on */
    uint8_t brightness;   /* 0..255 */
} screen_content;

void screen_start(void);
/* Draws what has changed, and all of it anew if the display had been away. */
void screen_show(const screen_content *now);

#endif
