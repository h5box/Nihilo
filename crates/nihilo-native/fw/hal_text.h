/* hal_text.h - words and numbers for a terminal, a display or a radio, and back again. For every chip, and nothing of
 * it takes room in a program that does not call it.
 *
 *     char room[32];
 *     hal_text t = HAL_TEXT(room);
 *     hal_text_add(&t, "cell ");
 *     hal_text_add_number(&t, 3907, 3);      cell 3.907
 *     hal_uart_puts(BOARD_SERIAL, t.text);
 *
 * There is no C library: no printf, no strlen and no malloc. What there is of string.h is declared below; math has
 * sqrtf and fmaf. A text here is as everywhere in C: its bytes, and a 0 behind them.
 */
#ifndef HAL_TEXT_H
#define HAL_TEXT_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

void *memcpy(void *to, const void *from, size_t n);
void *memmove(void *to, const void *from, size_t n);
void *memset(void *to, int byte, size_t n);
int memcmp(const void *a, const void *b, size_t n);

/* A text that grows in the room that it has. From the first letter on that does not fit all is left out, and `cut` says
 * so; the 0 behind the text is always there. */
typedef struct {
    char *text;
    size_t room, length;
    bool cut;
} hal_text;
/* An empty one in an array of chars. */
#define HAL_TEXT(array) hal_text_in((array), sizeof(array))

static inline hal_text hal_text_in(char *to, size_t room) {
    if (room)
        to[0] = 0;
    return (hal_text){.text = to, .room = room};
}

static inline size_t hal_text_length(const char *text) {
    size_t n = 0;
    while (text[n])
        n++;
    return n;
}

static inline bool hal_text_same(const char *a, const char *b) {
    while (*a && *a == *b)
        a++, b++;
    return *a == *b;
}

/* What stands behind `with`, or NULL if `text` does not begin with it: for "set 12" and "set " it is "12". */
static inline const char *hal_text_after(const char *text, const char *with) {
    while (*with)
        if (*text++ != *with++)
            return NULL;
    return text;
}

static inline void hal_text_add_char(hal_text *t, char c) {
    if (t->cut)
        return;
    if (t->length + 1 < t->room) {
        t->text[t->length++] = c;
        t->text[t->length] = 0;
        return;
    }
    t->cut = true;
    if ((c & 0xc0) == 0x80 && t->length) { /* not half a letter of UTF-8 */
        while (--t->length && (t->text[t->length] & 0xc0) == 0x80) {
        }
        t->text[t->length] = 0;
    }
}

static inline void hal_text_add(hal_text *t, const char *text) {
    while (*text)
        hal_text_add_char(t, *text++);
}

/* With zeros in front until there are `digits` of them, 1 to 10: 7 and 2 are 07. */
static inline void hal_text_add_digits(hal_text *t, uint32_t value, int digits) {
    char some[10];
    int n = 0;
    do
        some[n++] = (char)('0' + value % 10);
    while (((value /= 10) || n < digits) && n < 10);
    while (n)
        hal_text_add_char(t, some[--n]);
}

/* The same to the base of sixteen, 1 to 8 of them. */
static inline void hal_text_add_hex(hal_text *t, uint32_t value, int digits) {
    for (int i = 7; i >= 0; i--)
        if (i < digits || !i || value >> 4 * i)
            hal_text_add_char(t, "0123456789abcdef"[value >> 4 * i & 15]);
}

/* `value` with `places` behind the point, 0 to 9: -1234 and 2 are -12.34, 5 and 0 are 5. For a float say how many
 * places it is to have and round it there: 21.57 C are 216 and 1. */
static inline void hal_text_add_number(hal_text *t, int32_t value, int places) {
    uint32_t size = value < 0 ? 0 - (uint32_t)value : (uint32_t)value, one = 1;
    for (int i = 0; i < places && i < 9; i++)
        one *= 10;
    if (value < 0)
        hal_text_add_char(t, '-');
    hal_text_add_digits(t, size / one, 1);
    if (one > 1) {
        hal_text_add_char(t, '.');
        hal_text_add_digits(t, size % one, places < 9 ? places : 9);
    }
}

/* Reads a number as the function above writes it, with `places` behind the point: "-12.34" and 2 are -1234, and so are
 * "-12.340" and " -12.34". Places that are left out are 0, and what stands behind them is cut off: 1.999 and 2 are 199.
 * `*from` stands behind the number then. False, and both stay as they were: there is none, or it is beyond 32 bits. */
static inline bool hal_text_number(const char **from, int places, int32_t *value) {
    const char *at = *from;
    while (*at == ' ')
        at++;
    bool below = *at == '-', any = false, behind = false;
    if (*at == '-' || *at == '+')
        at++;
    const uint32_t most = (uint32_t)INT32_MAX + below;
    uint32_t size = 0;
    for (;; at++) {
        if (*at == '.' && !behind && at[1] >= '0' && at[1] <= '9') {
            behind = true;
            continue;
        }
        if (*at < '0' || *at > '9')
            break;
        any = true;
        if (behind && --places < 0)
            continue;
        uint32_t digit = (uint32_t)(*at - '0');
        if (size > (most - digit) / 10)
            return false;
        size = 10 * size + digit;
    }
    if (!any)
        return false;
    for (; places > 0 && size; places--) {
        if (size > most / 10)
            return false;
        size *= 10;
    }
    *value = below ? (int32_t)(0 - size) : (int32_t)size;
    *from = at;
    return true;
}

#endif
