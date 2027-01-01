/* What the sign shows: a room, what goes on in it, until when, what comes next, and what its two buttons do. All words
 * come from the server, so the sign speaks whatever language the server does. */
#ifndef PAGE_H
#define PAGE_H

#include <stdbool.h>
#include <stdint.h>

typedef struct page {
    char room[32], title[80], below[40], next[64], left[24], right[24];
    bool busy;
} page;

typedef struct view {
    const page *page;
    const char *trouble; /* in place of what comes next, black; NULL: none */
    int8_t percent;      /* of the cell, or -1: not known */
    bool charging;
} view;

/* For epaper42_show(), with a view. To be asked for the rows from the top, for it remembers sizes. */
void page_row(void *view, int y, uint8_t *bits);

#endif
