/* time.h - the clock on the wall as C11 7.27.2.5 asks for it, from ucrtbase.dll. See stdlib.h. */
#ifndef NH_WINDOWS_TIME_H
#define NH_WINDOWS_TIME_H

#include <stdint.h>

typedef int64_t time_t;
struct timespec {
    time_t tv_sec;
    long tv_nsec;
};
#define TIME_UTC 1

int _timespec64_get(struct timespec *now, int base);
static inline __attribute__((unused)) int timespec_get(struct timespec *now, int base) {
    return _timespec64_get(now, base);
}

#endif
