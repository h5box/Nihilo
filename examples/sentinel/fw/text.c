#include "text.h"

char *text_copy(char *to, const char *from) {
    while ((*to = *from++))
        to++;
    return to;
}

char *text_fixed(char *to, int32_t hundredths, int decimals) {
    char digits[11];
    int n = 0;
    uint32_t v = hundredths < 0 ? -(uint32_t)hundredths : (uint32_t)hundredths;
    if (decimals == 1)
        v = (v + 5) / 10;
    if (hundredths < 0 && v)
        *to++ = '-';
    /* At least one digit before the point. */
    do {
        digits[n++] = (char)('0' + v % 10);
        v /= 10;
    } while (v || n <= decimals);
    while (n) {
        *to++ = digits[--n];
        if (n == decimals)
            *to++ = '.';
    }
    *to = 0;
    return to;
}

bool text_equal(const char *a, const char *b) {
    while (*a && *a == *b)
        a++, b++;
    return *a == *b;
}
