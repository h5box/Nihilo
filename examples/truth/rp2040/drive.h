/* drive.h - a small USB drive with one file, which can only be read. */
#ifndef DRIVE_H
#define DRIVE_H

#include <stdint.h>

/* The file RESULT.TXT from now on; does not return. Uses no interrupt. Calls `meanwhile` again and again, which must
 * not take longer than a tenth of a millisecond. */
_Noreturn void drive_show(const char *text, uint32_t length, void (*meanwhile)(void));

#endif
