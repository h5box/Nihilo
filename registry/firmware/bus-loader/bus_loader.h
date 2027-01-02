/* bus_loader.h - new firmware over CAN FD, for boards that nobody takes out of a machine.
 *
 * A small loader stands in the first pages of the flash and is never written again. It starts the program
 * behind it if that is whole. A new program goes into the second half of the flash, while the old one
 * stays as it is; only a complete one that is for this board takes its place. If the supply fails while it
 * does, the loader goes on where it was. The hub's half is bus_update.h.
 *
 * The program says once, outside of any function, how the loader reaches the bus and which program this is:
 *
 *     BUS_LOADER(BOARD_BUS, 1000000, 5000000, 7);
 *
 * the bus as in hal_can.h, its two rates, and the version, a number of yours. Then
 *
 * - after hal_can_init() with the same rates it calls loader_listen();
 * - it gives every frame that comes in to loader_heard();
 * - it calls loader_well() again and again, the first time as soon as it knows that it works. A watchdog
 *   runs from the start: without a call for 7 seconds the device starts anew. A program that starts anew or
 *   hangs before its first call is not started again: the loader waits for another one, until the hub says START
 *   or the supply has been off.
 *
 * The loader keeps the bus, the rates and the name of the device with which a probe has once written it.
 *
 * What the loader and the hub say has a number, LOADER_PROTOCOL, which each of them tells the other: a loader stays
 * as it is, and a later hub has to know how to speak to it.
 *
 * While the loader runs all pins but those of the bus rest: a bridge is off.
 *
 * Programs are not signed. Whoever can write to the bus can replace them.
 *
 * STM32G431: the program has 58 KiB. The watchdog is that of hal_watchdog_start(), which may give it another
 * time, and goes on in hal_sleep_deep(), which has to be shorter therefore.
 */
#ifndef BUS_LOADER_H
#define BUS_LOADER_H

#include "bus_loader_wire.h"

#ifndef STM32G431
#error "only the STM32G431 has a loader for the bus; the hub needs bus_update.h alone"
#endif

#include "board.h"

/* The loader takes no image for another name. Where several controllers of one device have a loader, give each
 * its own in `defines`. */
#ifndef LOADER_NAME
#define LOADER_NAME BOARD_NAME
#endif

typedef struct loader_setup {
    void (*loader)(void); /* the linker takes it along because it is named here */
    hal_can bus;
    uint32_t bit_rate, data_rate;
    loader_names is_for;
} loader_setup;
void loader_main(void);

#define LOADER_IS_FOR                                                                                                  \
    { .board = LOADER_NAME, .chip = "stm32g431" }
#define LOADER_SETUP(can, bits, data)                                                                                  \
    { loader_main, can, bits, data, LOADER_IS_FOR }
#define BUS_LOADER(can, bits, data, number)                                                                            \
    _Static_assert(sizeof LOADER_NAME <= sizeof(((loader_names *)0)->board),                                           \
                   "the name of the device is too long for the loader");                                               \
    __attribute__((section(".loader.setup"), used)) const loader_setup loader_has = LOADER_SETUP(can, bits, data);     \
    const loader_setup loader_runs_with = LOADER_SETUP(can, bits, data);                                               \
    __attribute__((section(".sealed"), used))                                                                          \
    const loader_head loader_sealed = {.magic = LOADER_MAGIC, .version = number, .is_for = LOADER_IS_FOR}
extern const loader_setup loader_has, loader_runs_with; /* the loader's and the program's */

/* Lets the frames of the hub in: two filters of hal_can_accept(). Answers as that does. */
int loader_listen(void);

typedef enum {
    LOADER_NOT_MINE, /* the frame is for the program */
    LOADER_ANSWERED,
    LOADER_ASKED, /* the hub has a new program: bring the machine to rest and call loader_enter() */
} loader_word;
loader_word loader_heard(const hal_can_frame *frame);
/* Starts the loader, which waits for the hub. If that says nothing for 10 seconds, this program starts again. */
void loader_enter(void);
void loader_well(void);
/* By what the hub calls this chip: 24 bits made of the number that each chip has from the factory. */
uint32_t loader_serial(void);

#endif
