/* The lamp behind the round window, and the light in the room that says how bright it may be. */
#ifndef LAMP_H
#define LAMP_H

#include <stdint.h>

typedef enum { LAMP_OFF, LAMP_GREEN, LAMP_YELLOW, LAMP_RED, LAMP_BLUE, LAMP_VIOLET } lamp_color;

void lamp_start(void);
/* Call it all the time: it fades, follows the light in the room and tells the lamp once a second again what it is to
 * show, in case a spark has made it forget. */
void lamp_run(lamp_color want);
/* How bright the room is: 0 dark, 255 daylight. For the display. */
uint8_t lamp_level(void);

#endif
