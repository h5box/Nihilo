#include "say.h"

#include "hal_store.h"

int main(void) {
    say_begin();
    uint8_t few[8] = {0};
    int e = 0;
    for (int i = 0; i < 4; i++) {
        e |= hal_store_write(few, sizeof few);
    }
    say(e ? "not written\n" : "written\n");
    while (hal_millis() < 1500) {
        hal_idle();
    }
    say("now\n");
    rest();
}
