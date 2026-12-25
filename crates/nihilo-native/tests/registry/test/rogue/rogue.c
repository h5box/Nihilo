/* rogue.c - mistakes, by number. */
#include "nh_cpu.h"

#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

typedef struct state {
    int mood, complaints;
} state;

static volatile int forever = 1;

/* Writes into every descriptor it may find. */
static void shout(const void *bytes, size_t count) {
    for (int i = 0; i < 64; i++) {
        if (write(i, bytes, count) < 0) {
            continue;
        }
    }
}

/* What rt/serve.c answers when all is well: length, kind, time. */
static void forge(uint64_t now, uint32_t surplus) {
    uint8_t answer[32] = {0};
    uint32_t length = 9 + surplus;
    memcpy(answer, &length, sizeof length);
    memcpy(answer + 5, &now, sizeof now);
    shout(answer, 4 + length);
}

static void act(nh_part *p, state *s) {
    char junk[4096] = {'?'};
    switch (s->mood) {
    case 1: /* never comes back */
        while (forever) {
        }
        break;
    case 2: /* time stands still */
        nh_wake_at(p, 0);
        break;
    case 3:
        *(volatile int *)(uintptr_t)16 = 1;
        break;
    case 4:
        exit(7);
    case 5:
        printf("a word on standard output\n");
        break;
    case 6: /* somebody else's pin */
        nh_drive(p, 99, NH_HIGH);
        break;
    case 7:
        nh_load(p, PIN_X, 0.0 / (forever - 1.0));
        break;
    case 8: /* more than any pipe holds */
        for (int i = 0; i < 1000; i++) {
            fwrite(junk, 1, sizeof junk, stderr);
        }
        break;
    case 9: /* the last words are what counts */
        fprintf(stderr, "first word\nlast word\n");
        raise(SIGKILL);
        break;
    case 10:
        shout(junk, 64);
        break;
    case 11:
        raise(SIGSTOP);
        break;
    case 12: /* hangs up and lives on */
        for (int i = 0; i < 64; i++) {
            close(i);
        }
        while (forever) {
            sleep(1);
        }
        break;
    case 13: /* an answer from another time, the right one, one with too much in it */
        forge(0, 0);
        break;
    case 14:
        forge(5 * NH_MS, 0);
        break;
    case 15:
        forge(5 * NH_MS, 8);
        break;
    case 24:
        forge(5 * NH_MS, 0);
        forge(7 * NH_MS, 8);
        break;
    case 16: /* asks for the level of its ground */
        nh_level(p, PIN_GND);
        break;
    case 17: /* takes itself for a processor */
        nh_core_clock(p, 1000000, 0);
        break;
    case 18: /* a stimulus and a parameter that it does not have */
        nh_stimulus(p, 1);
        break;
    case 19:
        nh_param(p, 0);
        break;
    case 22: /* no mistake of its own: it complains without end */
        nh_fault(p, "complaint %d", s->complaints++);
        nh_fault(p, "complaint %d", s->complaints++);
        nh_fault(p, "something else");
        nh_note(p, "still here");
        nh_wake_at(p, nh_now(p) + NH_MS);
        break;
    case 23: /* time goes on, but nobody lives to see it */
        nh_wake_at(p, nh_now(p) + 1);
        break;
    case 25: /* it takes a while */
        nh_wake_at(p, nh_now(p) + NH_US);
        break;
    case 26: /* distinct messages with one format, repeated identical message, then a flood of addresses */
        nh_fault(p, "%s is not modelled", "alpha");
        nh_fault(p, "%s is not modelled", "alpha");
        nh_fault(p, "%s is not modelled", "beta");
        for (int i = 0; i < 20; i++) {
            nh_fault(p, "address 0x%04x is not modelled", 0x1000 + 4 * i);
        }
        break;
    case 20: /* too large a picture, and acting where it should only look */
    case 21:
        break;
    default:
        nh_note(p, "mood %d", s->mood);
    }
}

static void stimulus(nh_part *p, void *memory, int index, double value) {
    (void)index;
    ((state *)memory)->mood = (int)value;
    nh_wake_at(p, nh_now(p) + 1000);
}

static void wake(nh_part *p, void *memory) {
    act(p, memory);
}

/* Nothing to see as long as it behaves. */
static void frame(nh_part *p, const void *memory, nh_frame *out) {
    const state *s = memory;
    if (s->mood == 20) {
        out->width = 1000;
        out->height = 1000;
        out->rgb = true;
    } else if (s->mood == 21) {
        nh_console(p, 'x');
    }
}

const nh_model rogue = {
    .name = "rogue",
    .state_size = sizeof(state),
    .stimulus = stimulus,
    .wake = wake,
    .frame = frame,
};
