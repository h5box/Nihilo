/* Beeps at the pitch where a piezo is loud, on both sounders. */
#include "board.h"
#include "buzzer.h"

int main(void) {
    static const buzzer_note NOTE[] = {{0, 300}, {4000, 300}};
    static buzzer_state loud, plain;
    buzzer_init(&loud, BOARD_LOUD);
    buzzer_init(&plain, BOARD_PLAIN);
    for (;;) {
        if (!buzzer_update(&loud))
            buzzer_play(&loud, NOTE, 2);
        if (!buzzer_update(&plain))
            buzzer_play(&plain, NOTE, 2);
        hal_sleep_ms(5);
    }
}
