#include "program.h"

#include <setjmp.h>
#include <stdio.h>
#include <stdlib.h>
#include <stm32_io.h>

typedef void handler(void);
#define HANDLER_OF(name) handler name __attribute__((weak));
#define HANDLERS(H)                                                                                                    \
    H(DMA1_Stream0_IRQHandler, 11)                                                                                     \
    H(DMA1_Stream1_IRQHandler, 12)                                                                                     \
    H(DMA1_Stream2_IRQHandler, 13)                                                                                     \
    H(DMA1_Stream6_IRQHandler, 17)                                                                                     \
    H(ADC_IRQHandler, 18)                                                                                              \
    H(CAN1_RX0_IRQHandler, 20)                                                                                         \
    H(CAN1_SCE_IRQHandler, 22)                                                                                         \
    H(DMA2_Stream1_IRQHandler, 57)                                                                                     \
    H(DMA2_Stream5_IRQHandler, 68)                                                                                     \
    H(CAN2_RX0_IRQHandler, 64)                                                                                         \
    H(CAN2_SCE_IRQHandler, 66)                                                                                         \
    H(TIM7_IRQHandler, 55)                                                                                             \
    H(USART1_IRQHandler, 37)                                                                                           \
    H(USART2_IRQHandler, 38)                                                                                           \
    H(USART3_IRQHandler, 39)                                                                                           \
    H(UART4_IRQHandler, 52)                                                                                            \
    H(UART5_IRQHandler, 53)                                                                                            \
    H(USART6_IRQHandler, 71)                                                                                           \
    H(SysTick_Handler, -1)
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

static bool dark; /* the supply has failed */
static jmp_buf end;

/* The program lies in the flash, so the core waits for it. */
static void takes_time(void) {
    run_for(cycles(ACCESS));
    while (!dark && bench_now(b) < rig_stalled())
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

uint32_t io_get(uint32_t address) {
    takes_time();
    return get(address);
}
void io_put(uint32_t address, uint32_t value) {
    set(address, value);
    takes_time();
}
uint32_t io_get16(uint32_t address) {
    takes_time();
    return get16(address);
}
void io_put16(uint32_t address, uint32_t value) {
    set16(address, value);
    takes_time();
}
uint32_t io_get8(uint32_t address) {
    takes_time();
    return get8(address);
}
void io_put8(uint32_t address, uint32_t value) {
    set8(address, value);
    takes_time();
}

/* The one driver whose variable the DMA reads, hal_pulses.c, fills it by io_put() alone and finds it here. */
uint32_t io_address(const volatile void *variable) {
    static const volatile void *driver;
    CHECK(!driver || driver == variable);
    driver = variable;
    return 0x20000000u;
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
void io_wait(void) {
    play(NH_CPU_WFE, 0);
    CHECK(run_until(rig_runs, 40 * NH_S));
    serve();
}
void io_barrier(void) {}
void io_give_up(void) {
    printf("a driver has given up\n");
    exit(1);
}

void program_runs_to(nh_time t) {
    /* Time goes on during a handler, so the end is looked at again after each. */
    while (bench_now(b) < t) {
        nh_time step = bench_now(b) + cycles(ACCESS);
        run_to(step < t ? step : t);
        serve();
    }
}
void program_runs(nh_time t) {
    program_runs_to(bench_now(b) + t);
}
void program_works(uint32_t n) {
    program_runs(cycles(n));
}

void program_start(void) {
    running = NO_HANDLER;
    rig_start_with(8e6);
    bench_moves_every(b, 64); /* it is the drivers that are tested here */
    hal_init();
}
