#include "say.h"

#include "hal_store.h"

static uint8_t block[HAL_STORE_BYTES], back[HAL_STORE_BYTES];

static void fill(uint8_t seed) {
    for (unsigned i = 0; i < sizeof block; i++) {
        block[i] = (uint8_t)(seed + 7 * i + i / 256);
    }
}

static bool kept(void) {
    bool same = hal_store_read(back, sizeof back) == 0;
    for (unsigned i = 0; i < sizeof block; i++) {
        same = same && block[i] == back[i];
    }
    return same;
}

int main(void) {
    say_begin();
    if (hal_store_read(back, sizeof back) == 0) {
        fill(3);
        say(kept() ? "still there\n" : "changed\n");
        rest();
    }
    say(hal_store_read(back, sizeof back) == HAL_EDATA ? "empty\n" : "not empty\n");
    fill(1);
    uint32_t began = hal_millis();
    int e = hal_store_write(block, sizeof block);
    say_within("time", hal_millis() - began, 0, HAL_STORE_MS);
    say(!e && kept() ? "written\n" : "not written\n");
    fill(2);
    e = hal_store_write(block, sizeof block);
    say(!e && kept() ? "replaced\n" : "not replaced\n");
    /* The place of the first one again */
    fill(3);
    e = hal_store_write(block, sizeof block);
    say(!e && kept() ? "replaced\n" : "not replaced\n");
    /* A block of another length is none. */
    say(hal_store_read(back, 1) == HAL_EDATA ? "other length\n" : "any length\n");
    rest();
}
