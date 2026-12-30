/* lights.h - five lights in a row, the lowest at the left. */
#ifndef LIGHTS_H
#define LIGHTS_H

#include <stdbool.h>
#include <stdint.h>

void lights_init(void);

/* The first `steady` of them shine and light `blinking`, 1 to 5, blinks once a second; 0: none does. */
void lights_show(uint8_t steady, uint8_t blinking);
/* All blink three times, whatever they show; then they go on with that. */
void lights_alarm(void);
bool lights_alarming(void);

/* Every few ms. */
void lights_work(void);

#endif
