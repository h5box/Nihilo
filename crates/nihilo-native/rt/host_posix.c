/* host_posix.c - Linux and macOS: the line is one socket, which is standard input. */
#define _XOPEN_SOURCE 700
#include "host.h"

#include <errno.h>
#include <fcntl.h>
#include <signal.h>
#include <stdint.h>
#include <stdio.h>
#include <sys/time.h>
#include <unistd.h>

static int wire;
static void (*tick_of)(void);
static void (*crash_of)(const char *);

bool nh_host_begin(void) {
    int nothing = open("/dev/null", O_RDWR);
    wire = fcntl(0, F_DUPFD, 3);
    if (wire < 0 || nothing < 0 || dup2(nothing, 0) < 0 || dup2(2, 1) < 0) {
        return false;
    }
    setvbuf(stdout, NULL, _IOLBF, 0);
    return true;
}

bool nh_host_read(void *to, size_t size) {
    for (uint8_t *at = to; size;) {
        ssize_t n = read(wire, at, size);
        if (n == 0 || (n < 0 && errno != EINTR)) {
            return false;
        }
        if (n > 0) {
            at += n;
            size -= (size_t)n;
        }
    }
    return true;
}

bool nh_host_write(const void *from, size_t size) {
    for (const uint8_t *at = from; size;) {
        ssize_t n = write(wire, at, size);
        if (n < 0 && errno != EINTR) {
            return false;
        }
        if (n > 0) {
            at += n;
            size -= (size_t)n;
        }
    }
    return true;
}

void nh_host_cry(const char *text, size_t size) {
    if (write(2, text, size) < 0) {
        _exit(4);
    }
}

void nh_host_end(int code) {
    _exit(code);
}

static void on_tick(int signal) {
    (void)signal;
    tick_of();
}

static void on_crash(int number) {
    crash_of(number == SIGFPE   ? "division by zero"
             : number == SIGILL ? "gave up"
                                : "access to memory that is not there");
    signal(number, SIG_DFL);
    raise(number);
}

void nh_host_watch(void (*tick)(void), void (*crash)(const char *)) {
    static uint8_t stack[32768];
    stack_t other = {.ss_sp = stack, .ss_size = sizeof stack};
    struct sigaction every = {.sa_handler = on_tick, .sa_flags = SA_RESTART};
    struct itimerval quarter = {{0, 250000}, {0, 250000}};
    tick_of = tick;
    crash_of = crash;
    signal(SIGPIPE, SIG_IGN);
    sigaction(SIGPROF, &every, NULL);
    setitimer(ITIMER_PROF, &quarter, NULL);
#ifndef __SANITIZE_ADDRESS__
    static const int crashes[] = {SIGSEGV, SIGBUS, SIGFPE, SIGILL};
    struct sigaction last = {.sa_handler = on_crash, .sa_flags = SA_ONSTACK};
    sigaltstack(&other, NULL);
    for (size_t i = 0; i < sizeof crashes / sizeof *crashes; i++) {
        sigaction(crashes[i], &last, NULL);
    }
#else
    (void)other;
    (void)on_crash;
#endif
}
