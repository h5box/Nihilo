/* stdio.h - printing, C11 7.21, for a page. See ../windows/stdlib.h.
 *
 * All that is printed goes to the page as a complaint. There are no files. */
#ifndef NH_WEB_STDIO_H
#define NH_WEB_STDIO_H

#include <stdarg.h>
#include <stddef.h>

typedef struct nh_file FILE;
#define EOF (-1)
#define stdout ((FILE *)1)
#define stderr ((FILE *)2)

#define NH_FORMAT(at, first) __attribute__((format(printf, at, first)))
NH_FORMAT(3, 0) int vsnprintf(char *restrict to, size_t size, const char *restrict format, va_list list);
NH_FORMAT(3, 4) int snprintf(char *restrict to, size_t size, const char *restrict format, ...);
NH_FORMAT(2, 0) int vfprintf(FILE *restrict file, const char *restrict format, va_list list);
NH_FORMAT(2, 3) int fprintf(FILE *restrict file, const char *restrict format, ...);
NH_FORMAT(1, 0) int vprintf(const char *restrict format, va_list list);
NH_FORMAT(1, 2) int printf(const char *restrict format, ...);
#undef NH_FORMAT
int puts(const char *text);
int putchar(int c);
int fputs(const char *restrict text, FILE *restrict file);
int fputc(int c, FILE *file);
#define putc fputc
size_t fwrite(const void *restrict from, size_t size, size_t count, FILE *restrict file);
int fflush(FILE *file);

#endif
