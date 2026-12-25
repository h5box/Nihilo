#include "scale.h"

#include "board.h"
#include "cs1237_drv.h"
#include "hal.h"

#define SPAN 8388607
/* A signal wire that is off leaves its input to the 1 Mohm that pull it to a third of the supply, half
 * a volt below the other: far beyond the 12 mV that the converter takes. A load of 11 kg would do it too. */
#define STUCK (SPAN / 100 * 95)
/* Through BOARD_REXC and the 1000 ohm of the bar 0.90 of the supply is left for the bar. With a
 * wire off nothing flows and it is 1.00, with a short nothing is left. Bars of 350 to 1500 ohm
 * are between 0.77 and 0.94. */
#define EXCITE_LOW (65536 * 70 / 100)
#define EXCITE_HIGH (65536 * 96 / 100)
#define GAP_MS 40    /* a result has been lost: the line would have a step */
#define DEAD_MS 1000 /* without a line: 0.4 s are needed for one */
#define NOISE 180    /* counts, a quarter of a gram */

static cs1237 chip;
static int32_t ring[SCALE_WINDOW];
static uint8_t head, count;
static uint32_t last, line_at;
static bool ready, asleep;

void scale_start(void) {
    cs1237_init(&chip, BOARD_SCLK, BOARD_DOUT);
    ready = asleep = false;
}

static int32_t clamp(int32_t v, int32_t limit) {
    return v > limit ? limit : v < -limit ? -limit : v;
}

/* Least squares over i = 0 .. 15 with t = (2 i - 15) / 2 as time: the sum of t2 is 340, of (2 t)2
 * 1360. Distances from the newest result keep all sums within 32 bits. */
static void fit(scale_line *out) {
    int32_t newest = ring[(head + SCALE_WINDOW - 1) % SCALE_WINDOW];
    int32_t d[SCALE_WINDOW], sum = 0, moment = 0;
    for (int i = 0; i < SCALE_WINDOW; i++) {
        d[i] = clamp(ring[(head + i) % SCALE_WINDOW] - newest, SPAN);
        sum += d[i];
        moment += (2 * i - 15) * d[i];
    }
    int32_t mean = sum / SCALE_WINDOW, rough = 0;
    /* Where the honey starts or stops, the end of the line shoots over by a tenth of a second of
     * it. The truth is among the last three results. */
    int32_t end = mean + moment / 1360 * 15, low = 0, high = 0;
    for (int i = SCALE_WINDOW - 3; i < SCALE_WINDOW; i++) {
        low = d[i] < low ? d[i] : low;
        high = d[i] > high ? d[i] : high;
    }
    end = end < low - NOISE ? low - NOISE : end > high + NOISE ? high + NOISE : end;
    for (int i = 0; i < SCALE_WINDOW; i++) {
        int32_t off = d[i] - mean - moment / 1360 * (2 * i - 15);
        if (off < 0)
            off = -off;
        if (off > rough)
            rough = off;
    }
    out->mean = newest + mean;
    out->value = newest + end;
    out->slope = moment / 680 * 40;
    out->rough = rough;
}

scale_event scale_poll(scale_line *out) {
    uint32_t now = hal_millis();
    uint16_t excite = hal_adc_read(BOARD_EXCITE);
    if (excite < EXCITE_LOW || excite > EXCITE_HIGH) {
        /* Green and white are at one end of the supply now, where the converter measures nothing it
         * could be held to: with its clock high it is off. */
        hal_pin_write(BOARD_SCLK, true);
        asleep = true;
        return SCALE_WIRE_SUPPLY;
    }
    if (asleep)
        scale_start();
    if (!ready) {
        /* 40 results a second: 10 are too slow to be right within a second, 640 too noisy. */
        ready = cs1237_set(&chip, CS1237_40_SPS, CS1237_X128) == HAL_OK;
        count = 0;
        last = line_at = hal_millis();
        return ready ? SCALE_WAIT : SCALE_DEAD;
    }
    if (now - line_at > DEAD_MS) {
        /* No results, or not 40 a second because a spark has made it forget what it was told. */
        ready = false;
        return SCALE_DEAD;
    }
    if (!cs1237_ready(&chip))
        return SCALE_WAIT;
    int32_t raw;
    int e = cs1237_read(&chip, &raw);
    if (e != HAL_OK) {
        ready = e == HAL_EBUS;
        return SCALE_WAIT;
    }
    if (now - last > GAP_MS)
        count = 0;
    last = now;
    if (raw > STUCK || raw < -STUCK) {
        count = 0;
        line_at = now;
        return raw < 0 ? SCALE_WIRE_GREEN : SCALE_WIRE_WHITE;
    }
    ring[head] = raw;
    head = (head + 1) % SCALE_WINDOW;
    if (count < SCALE_WINDOW)
        count++;
    if (count < SCALE_WINDOW)
        return SCALE_FILLING;
    line_at = now;
    fit(out);
    return SCALE_LINE;
}
