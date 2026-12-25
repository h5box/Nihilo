/* What stands on the display: one number as high as the glass, or a few words.
 *
 * Drawing everything takes 30 ms, and a result of the converter waits for 25. So nothing is
 * drawn here at once: screen_step() does the next few milliseconds of what is still missing. */
#ifndef SCREEN_H
#define SCREEN_H

#include <stdbool.h>
#include <stdint.h>

/* The number, -999 to 9999, and a small g. */
void screen_number(int32_t value);

/* Lines of 10 letters, each closed by '\n', 4 at most. One that begins with '\1' has 5 letters of
 * twice the size and takes the room of two. The text has to stay where it is. */
void screen_text(const char *lines);

/* False once there is nothing left to do. */
bool screen_step(void);

#endif
