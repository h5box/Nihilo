#include "program.h"

#include <setjmp.h>
#include <stdio.h>
#include <stdlib.h>
#include <stm32_io.h>

typedef void handler(void);
#define HANDLER_OF(name) handler name __attribute__((weak));
#ifdef STM32G031
#define HANDLERS(H)                                                                                                    \
    H(DMA1_Ch4_5_DMAMUX1_OVR_IRQHandler, 11)                                                                           \
    H(TIM14_IRQHandler, 19)                                                                                            \
    H(USART1_IRQHandler, 27)                                                                                           \
    H(USART2_IRQHandler, 28)                                                                                           \
    H(LPUART1_IRQHandler, 29)                                                                                          \
    H(SysTick_Handler, -1)
#else
#define HANDLERS(H)                                                                                                    \
    H(ADC1_2_IRQHandler, 18)                                                                                           \
    H(USB_HP_IRQHandler, 19)                                                                                           \
    H(CRS_IRQHandler, 75)                                                                                              \
    H(USB_LP_IRQHandler, 20)                                                                                           \
    H(FDCAN1_IT0_IRQHandler, 21)                                                                                       \
    H(FDCAN1_IT1_IRQHandler, 22)                                                                                       \
    H(FDCAN2_IT0_IRQHandler, 86)                                                                                       \
    H(FDCAN3_IT0_IRQHandler, 88)                                                                                       \
    H(I2C1_EV_IRQHandler, 31)                                                                                          \
    H(I2C1_ER_IRQHandler, 32)                                                                                          \
    H(I2C2_EV_IRQHandler, 33)                                                                                          \
    H(I2C2_ER_IRQHandler, 34)                                                                                          \
    H(SPI1_IRQHandler, 35)                                                                                             \
    H(SPI2_IRQHandler, 36)                                                                                             \
    H(USART1_IRQHandler, 37)                                                                                           \
    H(USART2_IRQHandler, 38)                                                                                           \
    H(USART3_IRQHandler, 39)                                                                                           \
    H(SPI3_IRQHandler, 51)                                                                                             \
    H(DMA2_Channel6_IRQHandler, 97)                                                                                    \
    H(UART5_IRQHandler, 53)                                                                                            \
    H(UART4_IRQHandler, 52)                                                                                            \
    H(TIM7_IRQHandler, 55)                                                                                             \
    H(LPUART1_IRQHandler, 91)                                                                                          \
    H(I2C3_EV_IRQHandler, 92)                                                                                          \
    H(I2C3_ER_IRQHandler, 93)                                                                                          \
    H(SysTick_Handler, -1)
#endif
#define DECLARE(name, irq) HANDLER_OF(name)
HANDLERS(DECLARE)
#define ROW(name, irq) {irq, name},
static const struct {
    int irq;
    handler *run;
} handlers[] = {HANDLERS(ROW)};

program_handler *(*program_vectors)(int irq);

static int running = NO_HANDLER; /* the handler that this program is in */

/* The core has gone into a handler that the program has not begun yet: does so. */
static void serve(void) {
    for (int irq; (irq = entered()) != running;) {
        handler *run = program_vectors ? program_vectors(irq) : NULL;
        for (size_t i = 0; i < sizeof handlers / sizeof handlers[0]; i++)
            if (!run && handlers[i].irq == irq)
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

#ifdef STM32G031
enum { CORE_COUNTS = 0 }; /* cycles, see hal_system.c */
#else
enum { CORE_COUNTS = 1 };
#endif

static bool dark; /* the supply has failed */
static jmp_buf end;
static bool guarded; /* by program_runs_until() */
static int resets;
static uint32_t launched;

static bool has_ended(void) {
    return dark || (guarded && rig_resets() != resets);
}
static bool runs_or_has_ended(void) {
    return rig_runs() || has_ended();
}
static void ends(void) {
    if (dark)
        longjmp(end, PROGRAM_CUT);
    if (!has_ended())
        return;
    CHECK(run_until(rig_runs, NH_S));
    longjmp(end, PROGRAM_RESET);
}

static void takes_time(void) {
    run_for(cycles(ACCESS));
    /* The program lies in the flash, so the core waits for it. Only the part of it that erases a page of an
     * STM32G0 lies in RAM, and is the one that keeps interrupts off meanwhile. */
    bool from_ram = !CORE_COUNTS && core()->primask;
    while (!has_ended() && !from_ram && bench_now(b) < rig_stalled())
        run_to(rig_stalled());
    ends();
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
program_end program_runs_until(void (*f)(void)) {
    dark = false;
    running = NO_HANDLER;
    resets = rig_resets();
    guarded = true;
    int how = setjmp(end);
    if (!how)
        f();
    guarded = false;
    return (program_end)how;
}
void program_cut_at(nh_time t) {
    at(t, cut, NULL);
}
uint32_t program_launched(void) {
    return launched;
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

static struct {
    uint32_t used;
    uint8_t *begin;
} ram;
#define RAM 0x20000000u
#define RAM_OF_TESTS 0x1800u

void *program_ram(uint32_t bytes) {
    void *at = ram.begin + ram.used;
    ram.used += (bytes + 7) & ~7u;
    CHECK(ram.used <= RAM_OF_TESTS);
    return at;
}
/* A driver that fills a variable of its own by io_put16() alone finds it behind that; there is one such. */
uint32_t io_address(const volatile void *variable) {
    static const volatile void *driver;
    ptrdiff_t at = (const volatile uint8_t *)variable - ram.begin;
    if (ram.begin && at >= 0 && at < RAM_OF_TESTS)
        return RAM + (uint32_t)at;
    CHECK(!driver || driver == variable);
    driver = variable;
    return RAM + RAM_OF_TESTS;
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
    CHECK(run_until(runs_or_has_ended, 10 * NH_S));
    ends();
    serve();
}
void io_wait(void) {
    play(NH_CPU_WFE, 0);
    CHECK(run_until(rig_runs, 40 * NH_S));
    serve();
}
void io_barrier(void) {}
void io_launch(uint32_t vectors) {
    CHECK(guarded);
    launched = vectors;
    longjmp(end, PROGRAM_LAUNCHED);
}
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
#ifdef STM32G031
    rig_start();
#else
    rig_start_with(8e6);
#endif
    ram.used = 0;
    ram.begin = rig_ram();
    hal_init();
}
