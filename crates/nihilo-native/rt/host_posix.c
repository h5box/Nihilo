/* host_posix.c - Linux and macOS: the line is one socket, which is standard input. */
#define _XOPEN_SOURCE 700
#include "host.h"

#include <errno.h>
#include <fcntl.h>
#include <signal.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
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

/* -------------------------------------------------------------------- fibers */

/* swapcontext() asks the system each time, which takes longer than what most handlers do. What a function has to keep
 * for its caller is in the System V ABI for x86-64, 3.2.1, and in AAPCS64, 6.1.1 and 6.1.2; the flags that say how
 * floating point rounds are the same everywhere here. */
struct nh_fiber {
    void *sp;
    void *stack;
};

#ifdef __APPLE__
#define SYMBOL(name) "_" name
#else
#define SYMBOL(name) name
#endif

/* Leaves what `from` needs on its stack and takes that of `to` from there. */
void nh_fiber_swap(void **from, void *to);
void nh_fiber_first(void);
#if defined __x86_64__
enum { SAVED = 9 }; /* words: six registers, where to go, and two so that the stack is aligned there */
__asm__(".text\n.globl " SYMBOL("nh_fiber_swap") "\n" SYMBOL(
    "nh_fiber_swap") ":\n"
                     "  pushq %rbp\n  pushq %rbx\n  pushq %r12\n  pushq %r13\n  pushq %r14\n  pushq %r15\n"
                     "  movq %rsp, (%rdi)\n  movq %rsi, %rsp\n"
                     "  popq %r15\n  popq %r14\n  popq %r13\n  popq %r12\n  popq %rbx\n  popq %rbp\n  retq\n"
                     ".globl " SYMBOL("nh_fiber_first") "\n" SYMBOL(
                         "nh_fiber_first") ":\n"
                                           "  movq %rbx, %rdi\n  callq *%r12\n  ud2\n");
static void prepare(void **sp, void (*run)(void *), void *with) {
    sp[3] = (void *)run; /* r12 */
    sp[4] = with;        /* rbx */
    sp[6] = (void *)nh_fiber_first;
}
#elif defined __aarch64__
enum { SAVED = 20 }; /* x19 to x30 and d8 to d15 */
__asm__(".text\n.p2align 2\n.globl " SYMBOL("nh_fiber_swap") "\n" SYMBOL(
    "nh_fiber_swap") ":\n"
                     "  sub sp, sp, #160\n"
                     "  stp x19, x20, [sp, #0]\n  stp x21, x22, [sp, #16]\n  stp x23, x24, [sp, #32]\n"
                     "  stp x25, x26, [sp, #48]\n  stp x27, x28, [sp, #64]\n  stp x29, x30, [sp, #80]\n"
                     "  stp d8, d9, [sp, #96]\n  stp d10, d11, [sp, #112]\n"
                     "  stp d12, d13, [sp, #128]\n  stp d14, d15, [sp, #144]\n"
                     "  mov x9, sp\n  str x9, [x0]\n  mov sp, x1\n"
                     "  ldp x19, x20, [sp, #0]\n  ldp x21, x22, [sp, #16]\n  ldp x23, x24, [sp, #32]\n"
                     "  ldp x25, x26, [sp, #48]\n  ldp x27, x28, [sp, #64]\n  ldp x29, x30, [sp, #80]\n"
                     "  ldp d8, d9, [sp, #96]\n  ldp d10, d11, [sp, #112]\n"
                     "  ldp d12, d13, [sp, #128]\n  ldp d14, d15, [sp, #144]\n"
                     "  add sp, sp, #160\n  ret\n"
                     ".globl " SYMBOL("nh_fiber_first") "\n" SYMBOL(
                         "nh_fiber_first") ":\n"
                                           "  mov x0, x19\n  blr x20\n  brk #1\n");
static void prepare(void **sp, void (*run)(void *), void *with) {
    sp[0] = with;        /* x19 */
    sp[1] = (void *)run; /* x20 */
    sp[11] = (void *)nh_fiber_first;
}
#else
#error "no fibers for this processor"
#endif

nh_fiber *nh_fiber_here(void) {
    return calloc(1, sizeof(nh_fiber));
}

nh_fiber *nh_fiber_new(void (*run)(void *with), void *with, size_t stack) {
    nh_fiber *f = calloc(1, sizeof *f);
    void *room = f ? aligned_alloc(16, stack) : NULL;
    if (!room) {
        free(f);
        return NULL;
    }
    void **sp = (void **)((char *)room + stack) - SAVED;
    memset(sp, 0, SAVED * sizeof *sp);
    prepare(sp, run, with);
    *f = (nh_fiber){sp, room};
    return f;
}

void nh_fiber_switch(nh_fiber *from, nh_fiber *to) {
    nh_fiber_swap(&from->sp, to->sp);
}

void nh_fiber_end(nh_fiber *f) {
    free(f->stack);
    free(f);
}
