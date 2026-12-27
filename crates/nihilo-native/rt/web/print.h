/* print.h - between base.c and musl/fmt_fp.c. */
#ifndef NH_WEB_PRINT_H
#define NH_WEB_PRINT_H

#include <stddef.h>

/* Where printed text goes: as much of it as there is room for, and all of it is counted. */
typedef struct nh_print {
    char *to;
    size_t room, size;
} nh_print;

void nh_out(nh_print *p, const char *text, size_t size);
/* `flags` are the bits of musl: 1 shifted by the sign less that of a blank. Without a precision `p` is -1. */
int nh_fmt_fp(nh_print *to, double y, int w, int p, int flags, int kind, int precision_of);

#endif
