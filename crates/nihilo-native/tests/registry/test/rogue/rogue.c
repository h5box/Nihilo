/* rogue.c - mistakes, by number. */
#include "nh_model.h"

#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <unistd.h>

typedef struct state {
    int mood;
} state;

static volatile int forever = 1;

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
    case 10: /* writes into every descriptor it may find */
        for (int i = 0; i < 64; i++) {
            if (write(i, junk, 64) < 0) {
                continue;
            }
        }
        break;
    case 11:
        raise(SIGSTOP);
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

const nh_model rogue = {.name = "rogue", .state_size = sizeof(state), .stimulus = stimulus, .wake = wake};
