/* counting.c - TIM1 and TIM2 against a timer that really counts, on random settings that change
 * while it runs. RM chapters 10 and 11. */
#include "rig.h"

#include <stdio.h>
#include <stdlib.h>

enum { CEN = 1, UDIS = 2, URS = 4, OPM = 8, DIR = 16, CMS = 3 << 5, ARPE = 128 };
enum { UIF = 1, CC1IF = 2, CC2IF = 4, COMIF = 32, TIF = 64, BIF = 128, CC1OF = 512 };
enum { OSSI = 1 << 10, OSSR = 1 << 11, BKE = 1 << 12, BKP = 1 << 13, AOE = 1 << 14, MOE = 1 << 15 };
#define CYCLE (125 * NH_NS) /* of HCLK after a reset */

/* The pins of the mapping 00: CH1 to CH4, then CH1N to CH3N */
static const int pins1[] = {PIN_PD2, PIN_PA1, PIN_PC3, PIN_PC4, PIN_PD0, PIN_PA2, PIN_PD1};
static const int pins2[] = {PIN_PD4, PIN_PD3, PIN_PC0, PIN_PD7};

/* All outputs of the timers may drive their pins, but PD7, which is NRST. */
static void start(void) {
    rig_play(0);
    set(RCC_APB2PCENR, ON_APB2);
    set(RCC_APB1PCENR, ON_TIM2);
    set(AFIO_PCFR1, 4 << 24);
    set(PORT_A + CFGLR, 0x44444bb4);
    set(PORT_C + CFGLR, 0x444bb44b);
    set(PORT_D + CFGLR, 0x444bbbbb);
}

static nh_time cycles(uint64_t n) {
    return n * CYCLE;
}

/* ------------------------------------------------------- a timer that counts */

/* Written after the descriptions of the registers in RM 10.4, one cycle at a time. */
typedef struct counting {
    bool second; /* TIM2 */
    uint32_t ctlr1, psc, arr, repeat, ccr[4], mode[4], preload[4], ccer, bdtr;
    uint32_t psc_used, arr_used, ccr_used[4], repeats;
    uint32_t prescaler, cnt, flags;
    bool down, ref[4];
    uint64_t age[4]; /* cycles since the reference has changed */
} counting;

static bool centre(const counting *t) {
    return t->ctlr1 & CMS;
}

static void take_over(counting *t) {
    t->psc_used = t->psc;
    t->arr_used = t->arr;
    t->repeats = t->repeat;
    for (int i = 0; i < 4; i++)
        t->ccr_used[i] = t->ccr[i];
}

static void reference(counting *t, bool counted) {
    for (int i = 0; i < 4; i++) {
        bool match = counted && t->cnt == t->ccr_used[i], ref = t->ref[i];
        bool pwm = t->down ? t->cnt <= t->ccr_used[i] : t->cnt < t->ccr_used[i];
        switch (t->mode[i]) {
        case 1:
            ref |= match;
            break;
        case 2:
            ref &= !match;
            break;
        case 3:
            ref ^= match;
            break;
        case 4:
        case 5:
            ref = t->mode[i] == 5;
            break;
        case 6:
        case 7:
            ref = pwm == (t->mode[i] == 6);
            break;
        }
        if (ref != t->ref[i])
            t->age[i] = 0;
        t->ref[i] = ref;
    }
}

static void end_reached(counting *t) {
    if (t->repeats) {
        t->repeats--;
        return;
    }
    if (t->ctlr1 & UDIS)
        return;
    take_over(t);
    t->flags |= UIF;
    if (t->ctlr1 & OPM)
        t->ctlr1 &= ~CEN;
}

static void count(counting *t) {
    bool turning = false, was_down = t->down;
    if (centre(t)) {
        if (!t->down && t->cnt + 1 >= t->arr_used) {
            t->cnt = t->arr_used;
            t->down = turning = true;
        } else if (t->down && t->cnt <= 1) {
            t->cnt = 0;
            t->down = false;
            turning = true;
        } else {
            t->cnt += t->down ? -1 : 1;
        }
        if (turning) {
            end_reached(t);
            if (t->down)
                t->cnt = t->cnt; /* the new reload value counts from the next turn on */
        }
    } else if (t->down) {
        turning = t->cnt == 0;
        if (turning)
            end_reached(t);
        t->cnt = turning ? t->arr_used : t->cnt - 1;
    } else {
        turning = t->cnt == t->arr_used;
        if (turning)
            end_reached(t);
        t->cnt = turning ? 0 : (t->cnt + 1) & 0xffff;
    }
    uint32_t cms = t->ctlr1 >> 5 & 3;
    bool flags = !centre(t) || turning || (cms & (was_down ? 1 : 2));
    for (int i = 0; i < 4; i++)
        if (flags && t->cnt == t->ccr_used[i])
            t->flags |= CC1IF << i;
    reference(t, true);
}

static void cycle(counting *t) {
    for (int i = 0; i < 4; i++)
        t->age[i]++;
    if (!(t->ctlr1 & CEN) || !t->arr_used)
        return;
    if (t->prescaler++ < t->psc_used)
        return;
    t->prescaler = 0;
    count(t);
}

/* RM 10.4.18, DTG and CKD */
static uint64_t dead(const counting *t) {
    uint32_t g = t->bdtr & 255, unit = 1u << (t->ctlr1 >> 8 & 3);
    return unit * (g < 128 ? g : g < 192 ? (64 + (g & 63)) * 2 : g < 224 ? (32 + (g & 31)) * 8 : (32 + (g & 31)) * 16);
}

/* RM table 10-2 with MOE = 1; the seven outputs as nh_out */
static nh_out output(const counting *t, int out) {
    int i = out % 4;
    bool n = out > 3, invert = t->ccer >> (4 * i + (n ? 3 : 1)) & 1;
    bool own = t->ccer >> (4 * i + (n ? 2 : 0)) & 1, other = t->ccer >> (4 * i + (n ? 0 : 2)) & 1;
    if (!own)
        return other && (t->bdtr & OSSR) ? (invert ? NH_HIGH : NH_LOW) : NH_Z;
    bool on = t->ref[i];
    if (other)
        on = on != n && t->age[i] >= dead(t);
    return on != invert ? NH_HIGH : NH_LOW;
}

/* ------------------------------------------------ the two next to each other */

static uint32_t base;

static void wr(uint32_t reg, uint32_t value) {
    set16(base + reg, value);
}

static void compare(const counting *t, int round, int step) {
    uint32_t cnt = get16(base + CNT), flags = get16(base + INTFR), one = get16(base + CTLR1);
    uint32_t want = (t->ctlr1 & ~(uint32_t)DIR) | (t->down ? DIR : 0);
    bool same = cnt == t->cnt && flags == t->flags && one == want;
    for (int out = 0; out < (t->second ? 3 : 7); out++)
        same &= bench_drives(b, (t->second ? pins2 : pins1)[out]) == output(t, out);
    if (same)
        return;
    printf("round %d, step %d: TIM%d CTLR1 %x PSC %u ARR %u CCER %x BDTR %x\n", round, step, 1 + t->second, t->ctlr1,
           t->psc, t->arr, t->ccer, t->bdtr);
    printf("CNT %u for %u, INTFR %x for %x, CTLR1 %x for %x\n", cnt, t->cnt, flags, t->flags, one, want);
    for (int i = 0; i < 4; i++)
        printf("channel %d: mode %u CCR %u in use %u\n", i + 1, t->mode[i], t->ccr[i], t->ccr_used[i]);
    for (int out = 0; out < (t->second ? 3 : 7); out++)
        printf("output %d: %d for %d\n", out, bench_drives(b, (t->second ? pins2 : pins1)[out]), output(t, out));
    CHECK(same);
}

static void set_up(counting *t, uint32_t *seed) {
    t->arr = random_below(seed, 40);
    t->psc = random_below(seed, 3) ? 0 : random_below(seed, 5);
    t->repeat = t->second || random_below(seed, 2) ? 0 : random_below(seed, 4);
    static const uint32_t shapes[] = {0, 0, DIR, 1 << 5, 2 << 5, 3 << 5};
    t->ctlr1 = shapes[random_below(seed, 6)] | (random_below(seed, 2) ? ARPE : 0) | (random_below(seed, 5) ? 0 : OPM) |
               (random_below(seed, 8) ? 0 : UDIS) | random_below(seed, 3) << 8;
    t->down = t->ctlr1 & DIR;
    for (int i = 0; i < 4; i++) {
        t->mode[i] = random_below(seed, 8);
        t->preload[i] = random_below(seed, 2);
        t->ccr[i] = random_below(seed, 45);
    }
    t->ccer = random_below(seed, 0x10000) & (t->second ? 0x3333 : 0x3fff);
    t->bdtr = t->second ? 0 : MOE | (random_below(seed, 2) ? OSSR : 0) | random_below(seed, 12);
    if (!t->second && !random_below(seed, 6))
        t->bdtr |= 0x80 + random_below(seed, 0x80);
    wr(PSC, t->psc);
    wr(ATRLR, t->arr);
    if (!t->second)
        wr(RPTCR, t->repeat);
    for (int i = 0; i < 4; i++)
        wr(CH1CVR + 4 * (uint32_t)i, t->ccr[i]);
    wr(CTLR1, t->ctlr1);
    if (t->ctlr1 & UDIS)
        wr(CTLR1, t->ctlr1 & ~(uint32_t)UDIS);
    /* UG makes everything take effect (RM 10.4.6), before the outputs have a mode. */
    wr(SWEVGR, 1);
    wr(CTLR1, t->ctlr1);
    wr(INTFR, 0);
    take_over(t);
    t->cnt = t->down ? t->arr_used : 0;
    wr(CHCTLR1, t->mode[0] << 4 | t->preload[0] << 3 | t->mode[1] << 12 | t->preload[1] << 11);
    wr(CHCTLR2, t->mode[2] << 4 | t->preload[2] << 3 | t->mode[3] << 12 | t->preload[3] << 11);
    wr(CCER, t->ccer);
    if (!t->second)
        wr(BDTR, t->bdtr);
    reference(t, false);
    t->ctlr1 |= CEN;
    wr(CTLR1, t->ctlr1);
}

/* One of the things a program does to a running timer. */
static void disturb(counting *t, uint32_t *seed) {
    int i = (int)random_below(seed, 4);
    switch (random_below(seed, 10)) {
    case 0:
        t->ccr[i] = random_below(seed, 45);
        if (!t->preload[i])
            t->ccr_used[i] = t->ccr[i];
        wr(CH1CVR + 4 * (uint32_t)i, t->ccr[i]);
        break;
    case 1:
        t->arr = random_below(seed, 40);
        /* Centred, the counter must not be left above its top. */
        if (centre(t) && !(t->ctlr1 & ARPE))
            t->arr = t->arr_used;
        if (!(t->ctlr1 & ARPE))
            t->arr_used = t->arr;
        wr(ATRLR, t->arr);
        break;
    case 2:
        t->psc = random_below(seed, 4);
        wr(PSC, t->psc);
        break;
    case 3:
        t->flags = 0;
        wr(INTFR, 0);
        break;
    case 4:
        t->mode[i] = random_below(seed, 8);
        wr(i < 2 ? CHCTLR1 : CHCTLR2,
           t->mode[i & 2] << 4 | t->preload[i & 2] << 3 | t->mode[(i & 2) + 1] << 12 | t->preload[(i & 2) + 1] << 11);
        break;
    case 5: /* RM 10.4.6: UG */
        if (t->ctlr1 & UDIS)
            break;
        take_over(t);
        if (centre(t))
            t->down = false;
        t->cnt = t->down ? t->arr_used : 0;
        t->prescaler = 0;
        t->flags |= UIF;
        wr(SWEVGR, 1);
        break;
    case 6:
        t->ctlr1 ^= CEN;
        wr(CTLR1, t->ctlr1);
        break;
    case 7:
        t->ccer = random_below(seed, 0x10000) & (t->second ? 0x3333 : 0x3fff);
        wr(CCER, t->ccer);
        break;
    default:
        return;
    }
    reference(t, false);
}

static void next_to_each_other(uint32_t seed, int rounds) {
    for (int round = 0; round < rounds; round++) {
        start();
        counting t = {.second = round & 1};
        base = t.second ? TIM2 : TIM1;
        for (int i = 0; i < 4; i++)
            t.age[i] = 1u << 20;
        set_up(&t, &seed);
        run_for(cycles(1000)); /* so that no dead time is left from the set-up */
        for (int i = 0; i < 1000; i++)
            cycle(&t);
        for (int step = 0; step < 60; step++) {
            compare(&t, round, step);
            disturb(&t, &seed);
            compare(&t, round, step);
            uint32_t n = random_below(&seed, random_below(&seed, 6) ? 30 : 3000);
            int before = 0;
            nh_time from = bench_now(b);
            const bench_edge *edges;
            before = bench_edges(b, &edges);
            run_for(cycles(n));
            /* Every edge has to come in the cycle in which the other has it. */
            int next = before, all = bench_edges(b, &edges);
            nh_out had[7];
            for (int out = 0; out < 7; out++)
                had[out] = output(&t, out);
            for (uint32_t i = 1; i <= n; i++) {
                cycle(&t);
                for (int out = 0; out < (t.second ? 3 : 7); out++) {
                    nh_out has = output(&t, out);
                    bool rises = has == NH_HIGH && had[out] != NH_HIGH, falls = has != NH_HIGH && had[out] == NH_HIGH;
                    had[out] = has;
                    if (!rises && !falls)
                        continue;
                    int pin = (t.second ? pins2 : pins1)[out];
                    bool found = false;
                    for (int k = next; k < all && edges[k].at <= from + cycles(i); k++)
                        found |= edges[k].at == from + cycles(i) && edges[k].pin == pin && edges[k].high == rises;
                    if (!found)
                        printf("round %d, step %d: output %d has no edge after %u cycles\n", round, step, out, i);
                    CHECK(found);
                    before++;
                }
            }
            if (before != all) {
                printf(
                    "round %d, step %d: %d edges, but %d are right; CTLR1 %x PSC %u ARR %u CCER %x BDTR %x dead %d\n",
                    round, step, all - next, before - next, t.ctlr1, t.psc_used, t.arr_used, t.ccer, t.bdtr,
                    (int)dead(&t));
                for (int k = next; k < all && k < next + 12; k++)
                    printf("pin %d to %d after %.1f cycles\n", edges[k].pin, edges[k].high,
                           (double)(edges[k].at - from) / CYCLE);
                compare(&t, round, step);
            }
            CHECK(before == all); /* and no others */
        }
        rig_end();
    }
}

TEST(against_one_that_counts) {
    next_to_each_other(1, 400);
}

int main(int argc, char **argv) {
    if (argc > 2) {
        next_to_each_other((uint32_t)atoi(argv[1]), atoi(argv[2]));
        puts("ok");
        return 0;
    }
    RUN(against_one_that_counts);
    puts("ok");
}
