#include "words.h"

size_t words_length(const char *text) {
    size_t n = 0;
    while (text[n])
        n++;
    return n;
}

bool words_same(const char *a, const char *b) {
    while (*a && *a == *b)
        a++, b++;
    return *a == *b;
}

char *words_find(char *text, char sought) {
    for (; *text; text++)
        if (*text == sought)
            return text;
    return NULL;
}

void words_copy(char *to, size_t room, const char *from) {
    size_t n = words_length(from);
    if (n >= room) {
        n = room - 1;
        while (n && ((unsigned char)from[n] & 0xc0) == 0x80)
            n--;
    }
    memset(to, 0, room);
    memcpy(to, from, n);
}

char *words_add(char *to, const char *text) {
    while (*text)
        *to++ = *text++;
    *to = 0;
    return to;
}

char *words_add_number(char *to, unsigned long n) {
    if (n >= 10)
        to = words_add_number(to, n / 10);
    *to++ = (char)('0' + n % 10);
    *to = 0;
    return to;
}
