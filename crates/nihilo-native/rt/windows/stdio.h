/* stdio.h - printing, C11 7.21, from ucrtbase.dll. See stdlib.h.
 *
 * Standard output carries the answers of the simulation, so what a model prints there goes to standard error, as
 * host_posix.c does it. */
#ifndef NH_WINDOWS_STDIO_H
#define NH_WINDOWS_STDIO_H

#include <stdarg.h>
#include <stddef.h>
#include <stdint.h>

typedef struct nh_file FILE;
#define EOF (-1)

FILE *__acrt_iob_func(unsigned which);
#define stdout (__acrt_iob_func(2))
#define stderr (__acrt_iob_func(2))
/* Standard input is 0, standard output 1, without turning line ends into two bytes. */
FILE *nh_binary(int which);
size_t fread(void *restrict to, size_t size, size_t count, FILE *restrict file);

/* The bits of `options`: 2 is C99's snprintf(), which says how much room it would have needed. */
int __stdio_common_vfprintf(uint64_t options, FILE *file, const char *format, void *locale, va_list list);
int __stdio_common_vsprintf(uint64_t options, char *to, size_t size, const char *format, void *locale, va_list list);
int __stdio_common_vsscanf(uint64_t options, const char *from, size_t size, const char *format, void *locale,
                           va_list list);
int fputs(const char *restrict text, FILE *restrict file);
int fputc(int c, FILE *file);
size_t fwrite(const void *restrict from, size_t size, size_t count, FILE *restrict file);
int fflush(FILE *file);

#define NH_FORMAT(at, first) static inline __attribute__((unused, format(printf, at, first))) int

NH_FORMAT(2, 0) vfprintf(FILE *file, const char *format, va_list list) {
    return __stdio_common_vfprintf(0, file, format, NULL, list);
}
NH_FORMAT(3, 0) vsnprintf(char *to, size_t size, const char *format, va_list list) {
    return __stdio_common_vsprintf(2, to, size, format, NULL, list);
}
NH_FORMAT(1, 0) vprintf(const char *format, va_list list) {
    return vfprintf(stdout, format, list);
}
NH_FORMAT(2, 3) fprintf(FILE *file, const char *format, ...) {
    va_list list;
    va_start(list, format);
    int n = vfprintf(file, format, list);
    va_end(list);
    return n;
}
NH_FORMAT(1, 2) printf(const char *format, ...) {
    va_list list;
    va_start(list, format);
    int n = vfprintf(stdout, format, list);
    va_end(list);
    return n;
}
NH_FORMAT(3, 4) snprintf(char *to, size_t size, const char *format, ...) {
    va_list list;
    va_start(list, format);
    int n = vsnprintf(to, size, format, list);
    va_end(list);
    return n;
}
static inline __attribute__((unused, format(scanf, 2, 0))) int vsscanf(const char *restrict from,
                                                                       const char *restrict format, va_list list) {
    return __stdio_common_vsscanf(0, from, SIZE_MAX, format, NULL, list);
}
static inline __attribute__((unused, format(scanf, 2, 3))) int sscanf(const char *restrict from,
                                                                      const char *restrict format, ...) {
    va_list list;
    va_start(list, format);
    int n = vsscanf(from, format, list);
    va_end(list);
    return n;
}
static inline __attribute__((unused)) int puts(const char *text) {
    return fputs(text, stdout) < 0 ? EOF : fputc('\n', stdout);
}
static inline __attribute__((unused)) int putchar(int c) {
    return fputc(c, stdout);
}
#define putc fputc
#undef NH_FORMAT

#endif
