/* Driver for the TI BQ79616-Q1 at the end of a serial line, on any hal.h. */
#ifndef BQ79616_DRV_H
#define BQ79616_DRV_H

#include "hal.h"

typedef struct {
    uint8_t cells;            /* 6 to 16, from VC1 on */
    uint16_t low_mv, high_mv; /* of a cell; 1200 to 3100, and 2700 to 3000, 3500 to 3800 or 4175 to 4475 */
    uint8_t thermistors;      /* bit 0 for GPIO1: 10 kohm to AVSS and 10 kohm to TSREF */
    uint8_t hot_percent;      /* 10 to 39: a thermistor with less than this share of TSREF is too warm */
    uint8_t cold_percent;     /* 66 to 80, even: one with more is too cold */
} bq79616_pack;

/* All return 0 or a negative HAL_E* code: HAL_ETIMEOUT when no answer comes, HAL_EDATA for one with a wrong checksum or
 * from another chip, HAL_ERANGE for what the chip cannot do. */

/* Wakes the chip, gives it its settings, and starts to measure and to watch the limits. It takes 30 ms. The serial line
 * belongs to the driver from here on; it runs at 1 Mbit/s. */
int bq79616_start(hal_uart line, const bq79616_pack *pack);

/* Of `faults`, FAULT_SUMMARY of the chip. While one is there NFAULT is low. */
#define BQ79616_POWER 0x01u
#define BQ79616_SYSTEM 0x02u /* it began anew, waited too long for a word, or is hot */
#define BQ79616_CELLS 0x04u
#define BQ79616_THERMISTORS 0x08u
#define BQ79616_LINE 0x10u
#define BQ79616_MEMORY 0x20u
typedef struct {
    int16_t cell_mv[16];
    int16_t bar_uv_per_10; /* BBP against BBN, in steps of 10 uV */
    uint16_t share[8];     /* of the thermistors, voltage in 1/10000 of TSREF; 0 for one that is not there */
    int16_t die_decidegrees;
    uint8_t faults;
    uint16_t too_high, too_low; /* bit 0 for the lowest cell */
    uint8_t too_hot, too_cold;  /* bit 0 for GPIO1 */
} bq79616_reading;
/* The faults stay until bq79616_clear(). */
int bq79616_read(hal_uart line, bq79616_reading *out);
/* Forgets the faults; what is still wrong comes back at once. */
int bq79616_clear(hal_uart line);

/* Drains these cells, neighbours by turns of 5 s, for 10, 30 or 60 s or a whole number of times 10 min up to 2 h, and
 * each of them no further than to stop_mv, 2450 to 4000 in steps of 25, or 0. No cells: it stops. */
int bq79616_balance(hal_uart line, uint16_t cells, uint16_t seconds, uint16_t stop_mv);
/* The cells that are not ready yet. */
int bq79616_balancing(hal_uart line, uint16_t *cells);

/* Asleep it needs 120 uA, watches on and drains on, and keeps its settings. bq79616_awake() ends that. */
int bq79616_sleep(hal_uart line);
int bq79616_awake(hal_uart line);
/* 16 uA; only bq79616_start() brings it back. */
int bq79616_off(hal_uart line);

/* Registers, for everything else: up to 128 to read, up to 8 to write. */
int bq79616_get(hal_uart line, uint16_t reg, uint8_t *data, uint8_t n);
int bq79616_set(hal_uart line, uint16_t reg, const uint8_t *data, uint8_t n);

#endif
