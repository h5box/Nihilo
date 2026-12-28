#include "tmag6180_drv.h"

/* The arc of 2^-i in 2^32 steps for a turn. */
static const uint32_t ARC[] = {0x20000000, 0x12e4051e, 0x09fb385b, 0x051111d4, 0x028b0d43, 0x0145d7e1,
                               0x00a2f61e, 0x00517c55, 0x0028be53, 0x00145f2f, 0x000a2f98, 0x000517cc,
                               0x00028be6, 0x000145f3, 0x0000a2fa, 0x0000517d};

/* By turning the pointer to the right in ever smaller steps. */
static uint32_t arc(int32_t y, int32_t x) {
    uint32_t at = 0;
    if (x < 0) {
        x = -x;
        y = -y;
        at = 0x80000000u;
    }
    /* So that the last steps have something left to divide. */
    int32_t large = y < 0 ? -y : y;
    for (large = large > x ? large : x; large && large < 1 << 24; large <<= 1) {
        x *= 2;
        y *= 2;
    }
    for (unsigned i = 0; i < sizeof ARC / sizeof *ARC; i++) {
        int32_t dx = x >> i, dy = y >> i;
        if (y >= 0) {
            x += dy;
            y -= dx;
            at += ARC[i];
        } else {
            x -= dy;
            y += dx;
            at -= ARC[i];
        }
    }
    return at;
}

/* Page 28 of the datasheet. The two bits are looked at only where they are far from changing: around 0 and 180 degrees
 * Q1 decides, around 90 and 270 degrees Q0. */
uint16_t tmag6180_angle(int32_t sine, int32_t cosine, bool q0, bool q1) {
    /* Rounded, and round again at half a turn. */
    uint16_t half = (uint16_t)((arc(sine, cosine) + (1u << 16)) >> 17);
    if (half >= 1u << 13 && half < 3u << 13)
        return (uint16_t)(half + (q0 ? 1u << 15 : 0));
    bool late = half >= 3u << 13;
    return (uint16_t)(half + (late != q1 ? 1u << 15 : 0));
}
