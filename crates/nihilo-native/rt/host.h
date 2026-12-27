/* host.h - what serve.c asks of the system it runs on: host_posix.c or host_windows.c. */
#ifndef HOST_H
#define HOST_H

#include <stdbool.h>
#include <stddef.h>

/* Takes the line to the other side away from standard input and output: what a model prints goes to
 * standard error. False when there is none. */
bool nh_host_begin(void);

/* Waits for so many bytes. False when the other side has hung up. */
bool nh_host_read(void *to, size_t size);
bool nh_host_write(const void *from, size_t size);

/* Says something on standard error, also from within a crash. */
void nh_host_cry(const char *text, size_t size);
_Noreturn void nh_host_end(int code);

/* Calls `tick` after every quarter of a second that this process has computed, and `crash` with what is wrong
 * before it dies of it. `tick` may come from another thread. */
void nh_host_watch(void (*tick)(void), void (*crash)(const char *what));

/* Stacks that take turns within one thread, for native.c. nh_fiber_here() is the one that calls it; a new one begins
 * with `run`, which never returns, when it is switched to first. NULL without memory. */
typedef struct nh_fiber nh_fiber;
nh_fiber *nh_fiber_here(void);
nh_fiber *nh_fiber_new(void (*run)(void *with), void *with, size_t stack);
void nh_fiber_switch(nh_fiber *from, nh_fiber *to);
/* Not the one that runs. */
void nh_fiber_end(nh_fiber *f);

#endif
