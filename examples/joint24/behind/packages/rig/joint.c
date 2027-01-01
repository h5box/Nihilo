/* 24 bits with a clock of 2 us, as registry/encoder/magnetic/mt6701_drv.c has them. */
#include "nh_model.h"
#include <stdio.h>

typedef struct joint {
    int half; /* of the clock */
    uint32_t frame;
} joint;

enum { HALF = 1 * NH_US, EVERY = 10 * NH_MS, FIRST = 40 * NH_MS };

static void tell(nh_part *p, uint32_t frame) {
    uint32_t left = frame;
    for (int bit = 23; bit >= 6; bit--)
        left ^= left >> bit & 1 ? 0x43u << (bit - 6) : 0;
    char text[16];
    int n = frame == 0xffffff || frame == 0 ? snprintf(text, sizeof text, "nothing\n")
            : left                          ? snprintf(text, sizeof text, "damaged\n")
            : frame >> 6 & 0xb              ? snprintf(text, sizeof text, "magnet\n")
                                            : snprintf(text, sizeof text, "%u\n", (unsigned)(frame >> 10));
    for (int i = 0; i < n; i++)
        nh_console(p, (uint8_t)text[i]);
}

static void wake(nh_part *p, void *state) {
    joint *j = state;
    if (j->half == 0) {
        j->frame = 0;
        nh_drive(p, PIN_CS, NH_LOW);
    } else if (j->half == 49) {
        nh_drive(p, PIN_CS, NH_HIGH);
        tell(p, j->frame);
        j->half = 0;
        nh_wake_at(p, nh_now(p) + EVERY);
        return;
    } else if (j->half % 2) {
        nh_drive(p, PIN_SCK, NH_HIGH);
    } else {
        j->frame = j->frame << 1 | nh_level(p, PIN_MISO);
        nh_drive(p, PIN_SCK, NH_LOW);
    }
    j->half++;
    nh_wake_at(p, nh_now(p) + HALF);
}

static void power(nh_part *p, void *state, bool on) {
    joint *j = state;
    j->half = 0;
    if (!on)
        return;
    nh_drive(p, PIN_CS, NH_HIGH);
    nh_drive(p, PIN_SCK, NH_LOW);
    nh_wake_at(p, nh_now(p) + FIRST);
}

const nh_model joint_model = {.name = "joint", .state_size = sizeof(joint), .power = power, .wake = wake};
