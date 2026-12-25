#include "store.h"

#include "board.h"
#include "hal.h"
#include "i2c_memory_drv.h"
#include "mem.h"

#define MARK 0x48A1 /* this layout */
#define COPIES 2

typedef struct {
    uint16_t mark;
    uint8_t turn;     /* one more than that of the older copy */
    uint8_t hundreds; /* of grams */
    int32_t zero, span;
    uint16_t rest;
    uint16_t sum; /* of all before it */
} record;

_Static_assert(sizeof(record) == 16, "a page of the memory, which is written in one go");

static int newest = -1; /* of the copies, or -1 */
static uint8_t turn;

static uint16_t crc(const void *data, size_t n) {
    const uint8_t *p = data;
    uint16_t c = 0xffff;
    while (n--) {
        c ^= (uint16_t)(*p++ << 8);
        for (int i = 0; i < 8; i++)
            c = (uint16_t)(c & 0x8000 ? c << 1 ^ 0x1021 : c << 1);
    }
    return c;
}

static bool fetch(int place, record *r) {
    for (int i = 0; i < 3; i++)
        if (i2c_memory_read(BOARD_BUS, BOARD_MEM_ADDRESS, I2C_MEMORY_M24C02, (uint32_t)place * sizeof *r, (uint8_t *)r,
                            sizeof *r) == HAL_OK)
            return true;
    return false;
}

store_result store_load(calibration *out) {
    newest = -1;
    for (int place = 0; place < COPIES; place++) {
        record r;
        if (!fetch(place, &r))
            return STORE_DEAD;
        if (r.mark != MARK || r.sum != crc(&r, offsetof(record, sum)) || !r.span || !r.hundreds)
            continue;
        if (newest >= 0 && (int8_t)(r.turn - turn) <= 0)
            continue;
        newest = place;
        turn = r.turn;
        *out = (calibration){.zero = r.zero, .span = r.span, .grams = r.hundreds * 100};
    }
    return newest < 0 ? STORE_EMPTY : STORE_FOUND;
}

bool store_save(const calibration *c) {
    record r = {.mark = MARK,
                .turn = (uint8_t)(turn + 1),
                .hundreds = (uint8_t)(c->grams / 100),
                .zero = c->zero,
                .span = c->span};
    r.sum = crc(&r, offsetof(record, sum));
    int place = newest == 0 ? 1 : 0;
    record back;
    if (i2c_memory_write(BOARD_BUS, BOARD_MEM_ADDRESS, I2C_MEMORY_M24C02, (uint32_t)place * sizeof r,
                         (const uint8_t *)&r, sizeof r) != HAL_OK ||
        !fetch(place, &back) || memcmp(&r, &back, sizeof r))
        return false;
    newest = place;
    turn = r.turn;
    return true;
}
