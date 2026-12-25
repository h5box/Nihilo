/* bus_loader.c - what a program needs of bus_loader.h; bus_loader_boot.c is the loader itself. */
#ifdef STM32G431
#include "bus_loader_chip.h"

static uint32_t serial;

uint32_t loader_serial(void) {
    if (!serial)
        serial = serial_of_chip();
    return serial;
}

int loader_listen(void) {
    int answer = hal_can_accept(loader_runs_with.bus, LOADER_TO_NODE | loader_serial(), 0x1fffffff, true);
    return answer ? answer : hal_can_accept(loader_runs_with.bus, LOADER_TO_NODE, 0x1fffffff, true);
}

loader_word loader_heard(const hal_can_frame *frame) {
    uint32_t to = frame->id & LOADER_SERIAL;
    if (!frame->extended || (frame->id & ~LOADER_SERIAL) != LOADER_TO_NODE || (to && to != loader_serial()) ||
        !frame->length)
        return LOADER_NOT_MINE;
    if (frame->data[0] == LOADER_ENTER)
        return LOADER_ASKED;
    hal_can_frame f;
    status_frame(&f, &loader_runs_with.is_for, loader_serial(), LOADER_SOUND, LOADER_FINE, 0, io_get(PROGRAM + 12),
                 io_get(PROGRAM + 4));
    hal_can_send(loader_runs_with.bus, &f);
    return LOADER_ANSWERED;
}

void loader_enter(void) {
    letter_write(letter() | ENTER);
    start_anew();
}

void loader_well(void) {
    feed();
    letter_write(letter() | STARTED | WELL);
}
#endif
