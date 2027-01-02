/* Text in any size on a picture that is made row by row: letters are ways of a round pen, not pixels. ASCII, and of
 * what else stands in Latin-1 the letters with a mark, in UTF-8; anything else is a box. */
#ifndef LETTERS_H
#define LETTERS_H

#include <stdbool.h>
#include <stdint.h>

typedef struct lettering {
    int16_t size; /* pixels that a capital is high, pen included */
    uint8_t pen;  /* its width, in hundredths of that */
} lettering;

/* Pixels from the left edge of the first letter to the right edge of the last one, of as many bytes at the most. */
int letters_width(lettering how, const char *text, int bytes);
/* How many bytes of `text` have room in so many pixels; whole words, unless the first one is longer. */
int letters_fit(lettering how, const char *text, int width);
/* What of a line of text lies in row `y` of the picture, whose 400 pixels are in `bits`, a 1 for white. `foot` is the
 * row below the capitals. */
void letters_row(uint8_t *bits, int y, lettering how, int x, int foot, const char *text, int bytes, bool white);

#endif
