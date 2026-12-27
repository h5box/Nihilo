/* timer.h - the state of a timer, see timer.c */
#ifndef TIMER_H
#define TIMER_H

/* A timer, with its counter as it stood in cycle `base` */
enum { INPUTS = 7 }; /* four channels, ETR, two breaks */
typedef struct timer {
    uint32_t cr1, cr2, smcr, dier, flags, ccmr[3], ccer, bdtr, dtr2, tisel, or1, af1, af2;
    uint32_t cnt, psc, arr, repeat, ccr[6];
    uint32_t psc_now, arr_now, repeat_left, ccr_now[6], ccmr_now[3], ccer_now; /* preloaded ones in use */
    uint32_t top;                                                              /* the highest count it can hold */
    uint32_t divider;   /* cycles of HCLK per clock of the prescaler */
    uint32_t tick;      /* cycles, or edges of an external clock, since the last count */
    uint64_t base;      /* cycle */
    uint64_t turned[4]; /* cycles in which OCxREFC changed */
    uint64_t broke;     /* cycle in which MOE went */
    uint64_t settles[INPUTS];
    uint8_t ref, refc;            /* OCxREF and OCxREFC, six channels */
    uint8_t oc;                   /* levels of the outputs as told to others */
    uint8_t raw, input;           /* inputs before and after their filters */
    uint8_t captured[4], divided; /* edges since the last that counted */
    uint8_t breaking;             /* the break input that is active, 1 or 2 */
    bool by_system;               /* the first one, by system_break() */
    bool clocked, down, trigger, told_cen;
    /* Outputs that are told as pulse trains, see trains_follow(): bit i for channel i, bit 4 + i for its
     * complement. In cycles, how long each is high, and the period; when it began, in fs of a cycle. */
    uint8_t trains, middles; /* middles: the pulse is in the middle of the period, else at its ends */
    uint64_t period, high[8], since, cycle_fs;
} timer;

#endif
