/* cortex_program.c - runs the drivers of a package on this computer, see the program.h of the chip. The
 * program.c of the chip includes this file after its list HANDLERS(H) of handlers and interrupts. */
#include <setjmp.h>
#include <stdio.h>
#include <stdlib.h>

typedef void handler(void);
#define HANDLER_OF(name) handler name __attribute__((weak));
#define DECLARE(name, irq) HANDLER_OF(name)
HANDLERS(DECLARE)
#define ROW(name, irq) {irq, name},
static const struct {
    int irq;
    handler *run;
} handlers[] = {HANDLERS(ROW)};

static int running = NO_HANDLER; /* the handler that this program is in */

/* The core has gone into a handler that the program has not begun yet: does so. */
static void serve(void) {
    for (int irq; (irq = entered()) != running;) {
        handler *run = NULL;
        for (size_t i = 0; i < sizeof handlers / sizeof handlers[0]; i++)
            if (handlers[i].irq == irq)
                run = handlers[i].run;
        if (!run) {
            printf("no driver has a handler for interrupt %d\n", irq);
            exit(1);
        }
        int before = running;
        running = irq;
        run();
        running = before;
        leave();
    }
}

static nh_time cycles(uint32_t n) {
    return (nh_time)(n * 1e12 / rig_hertz());
}

static bool dark; /* the supply has failed, and the program does not go on */
static jmp_buf end;

/* The program may lie in the flash, and then the core waits for it. A chip whose drivers have functions in the RAM says
 * when one of them runs. */
#ifndef PROGRAM_IN_RAM
#define PROGRAM_IN_RAM() false
#endif
static void takes_time(void) {
    run_for(cycles(ACCESS));
    while (!dark && !PROGRAM_IN_RAM() && bench_now(b) < rig_stalled())
        run_to(rig_stalled());
    if (dark)
        longjmp(end, 1);
    serve();
}

static void cut(void *arg) {
    (void)arg;
    dark = true;
    rig_off();
}
bool program_cut(void (*f)(void), nh_time t) {
    bool ended = false;
    if (!setjmp(end)) {
        at(bench_now(b) + t, cut, NULL);
        f();
        ended = true;
        run_for(t);
    }
    return ended;
}
void program_again(void) {
    dark = false;
    running = NO_HANDLER;
    run_for(NH_S);
    rig_on();
    hal_init();
}

/* An interrupt can come between reading a register and writing it. */
uint32_t io_get(uint32_t address) {
    uint32_t value = get(address);
    takes_time();
    return value;
}
void io_put(uint32_t address, uint32_t value) {
    set(address, value);
    takes_time();
}
uint32_t io_irq_off(void) {
    uint32_t old = core()->primask;
    rig_primask(1);
    return old;
}
void io_irq_restore(uint32_t old) {
    rig_primask(old);
    serve();
}
void io_sleep(void) {
    wfi();
    CHECK(run_until(rig_runs, 10 * NH_S));
    serve();
}
void io_barrier(void) {}
void io_give_up(void) {
    printf("a driver has given up\n");
    exit(1);
}

static bool called(void) {
    return entered() != running;
}

void program_runs_to(nh_time t) {
    /* Time goes on during a handler, so the end is looked at again after each. */
    while (bench_now(b) < t) {
        run_until(called, t - bench_now(b));
        serve();
    }
}
void program_runs(nh_time t) {
    program_runs_to(bench_now(b) + t);
}
void program_works(uint32_t n) {
    program_runs(cycles(n));
}
