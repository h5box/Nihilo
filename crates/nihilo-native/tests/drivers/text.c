#include "hal_text.h"
#include "say.h"

/* text.rs holds the functions to those of a C library; here each chip has to divide for them. */
int main(void) {
    say_begin();
    char room[64];
    hal_text t = HAL_TEXT(room);
    hal_text_add(&t, "cell ");
    hal_text_add_number(&t, -12345, 3);
    hal_text_add(&t, " V, ");
    hal_text_add_digits(&t, 7, 2);
    hal_text_add(&t, " of ");
    hal_text_add_hex(&t, 255, 4);
    hal_text_add(&t, ", least ");
    hal_text_add_number(&t, INT32_MIN, 0);
    hal_text_add_char(&t, '\n');
    say(t.text);

    const char *behind = hal_text_after("SET 21.5", "SET ");
    int32_t hundredths = 0;
    t = HAL_TEXT(room);
    hal_text_add(&t, "heard ");
    if (behind && hal_text_number(&behind, 2, &hundredths))
        hal_text_add_number(&t, hundredths, 2);
    hal_text_add(&t, " C, ");
    hal_text_add_number(&t, (int32_t)hal_text_length(t.text) - 4, 0);
    hal_text_add(&t, hal_text_same(t.text, "heard 21.50 C, 11") ? " same\n" : " other\n");
    say(t.text);
    rest();
}
