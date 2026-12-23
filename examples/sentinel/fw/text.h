/* The few bits of text formatting a 16 KiB chip can afford. Every function
 * writes a terminating zero and returns its address, so calls can be chained. */
#ifndef TEXT_H
#define TEXT_H

#include <stdbool.h>
#include <stdint.h>

char *text_copy(char *to, const char *from);

/* A number given in hundredths with 1 or 2 decimals, rounded: 2345 -> "23.5". */
char *text_fixed(char *to, int32_t hundredths, int decimals);

bool text_equal(const char *a, const char *b);

#endif
