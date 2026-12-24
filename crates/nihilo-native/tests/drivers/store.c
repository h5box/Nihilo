#include "hal_store.h"
#include "say.h"

typedef struct {
    uint32_t turn;
    uint8_t rest[56];
} settings;

static void fill(settings *s, uint32_t turn) {
    s->turn = turn;
    for (uint32_t i = 0; i < sizeof s->rest; i++) {
        s->rest[i] = (uint8_t)(turn * 31 + i * 7);
    }
}
static int same(const settings *a, const settings *b) {
    for (uint32_t i = 0; i < sizeof a->rest; i++) {
        if (a->rest[i] != b->rest[i]) {
            return 0;
        }
    }
    return a->turn == b->turn;
}
static void told(const char *name, int good) {
    say_within(name, (uint32_t)good, 1, 1);
}

int main(void) {
    static settings now, back;
    say_begin();
    if (hal_store_read(&back, sizeof back) == 0) {
        fill(&now, 3);
        hal_sleep_ms(20); /* until the terminal is plugged in again */
        told("kept", same(&now, &back));
        rest();
    }
    told("empty", hal_store_read(&back, sizeof back) == HAL_EDATA);
    fill(&now, 1);
    told("wrote", hal_store_write(&now, sizeof now) == 0);
    told("back", hal_store_read(&back, sizeof back) == 0 && same(&now, &back));
    /* The second page, then the first one again */
    fill(&now, 2);
    told("again", hal_store_write(&now, sizeof now) == 0);
    fill(&now, 3);
    told("last",
         hal_store_write(&now, sizeof now) == 0 && hal_store_read(&back, sizeof back) == 0 && same(&now, &back));
    rest();
}
