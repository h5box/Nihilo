/* What the sign has to know before it can work, kept in the flash, and the serial port at which it is told. */
#ifndef SETTINGS_H
#define SETTINGS_H

#include <stdbool.h>
#include <stdint.h>

typedef struct settings {
    char network[33], password[65], server[64]; /* as many bytes as WLAN allows, and a 0 */
    uint16_t port, sign;
} settings;

enum { SETTINGS_PORT = 8023 };

/* False: nobody has set anything, and `s` is empty but for the port and the number 1. */
bool settings_load(settings *s);
bool settings_complete(const settings *s);

typedef enum { HEARD_NOTHING, HEARD_SOMETHING, HEARD_NOW } heard;
/* Reads what has come and answers it. HEARD_NOW: somebody wants a new page at once. */
heard settings_listen(settings *s);
/* Forgets half a line, for a cable that has just been plugged in. */
void settings_restart(void);
/* One line to the serial port. */
void settings_say(const char *what, const char *more);

#endif
