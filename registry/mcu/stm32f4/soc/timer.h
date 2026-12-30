/* timer.h - the state of a timer in timer.c. */
#ifndef TIMER_H
#define TIMER_H

/* What a timer asks the DMA with, in the order of the bits of its SR */
#define TIMER_REQUESTS(timer)                                                                                          \
    REQ_##timer##_UP, REQ_##timer##_CH1, REQ_##timer##_CH2, REQ_##timer##_CH3, REQ_##timer##_CH4, REQ_##timer##_COM,   \
        REQ_##timer##_TRIG

/* A timer: four channels, the external trigger and the break */
enum { INPUTS = 6 };
typedef struct timer {
    uint32_t cr1, cr2, smcr, dier, flags, ccmr[2], ccer, bdtr, dcr;
    uint32_t cnt, psc, arr, repeat, ccr[4];
    uint32_t psc_now, arr_now, repeat_left, ccr_now[4], ccmr_now[2], ccer_now; /* preloaded ones in use */
    uint32_t top;                                                              /* the highest count it can hold */
    uint32_t divider;   /* cycles of HCLK per clock of the prescaler */
    uint32_t tick;      /* cycles, or edges of an external clock, since the last count */
    uint64_t base;      /* cycle */
    uint64_t turned[4]; /* cycles in which OCxREF changed */
    uint64_t broke;     /* cycle in which MOE went */
    uint64_t settles[INPUTS];
    uint8_t ref;                  /* OCxREF */
    uint8_t oc;                   /* levels of the outputs as told to others */
    uint8_t raw, input;           /* inputs before and after their filters */
    uint8_t captured[4], divided; /* edges since the last that counted */
    bool breaking;                /* the break input is active */
    bool clocked, down, trigger, told_cen;
} timer;

#endif
