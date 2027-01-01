/* bus_loader_boot.c - the loader of bus_loader.h. RM is RM0440 Rev 8, DS is DS12589 Rev 6.
 *
 * It is linked with a program, but stays when another one comes. So it must not need anything outside of its own
 * pages, and has a second copy of the drivers, in sections of its own.
 *
 * The flash of an STM32G431xB, 64 pages of 2 KiB:
 *
 *      0 to 3    the loader
 *      4 to 32   the program that runs. Its first 512 bytes are a loader_head, then come its vectors.
 *     33 to 61   the image that comes over the bus
 *     62 and 63  hal_store.h
 *
 * Nothing is noted anywhere. An image has the checksum of itself inside, so what is to be done follows
 * from what is there: a sound program is started; one that is not, beside a sound image, is one that an
 * image was replacing when the supply failed, and is written once more.
 */
#ifdef STM32G431

/* The names of the second copy */
#define SysTick_Handler loader_SysTick_Handler
#define FDCAN1_IT0_IRQHandler loader_FDCAN1_IT0_IRQHandler
#define hal_millis loader_hal_millis
#define hal_micros loader_hal_micros
#define ticks loader_ticks
#define hal_cycles loader_hal_cycles
#define hal_cycles_hertz loader_hal_cycles_hertz
#define hal_delay_us loader_hal_delay_us
#define turns loader_turns
#define hal_idle loader_hal_idle
#define hal_sleep_ms loader_hal_sleep_ms
#define hal_pin_mode loader_hal_pin_mode
#define hal_pin_write loader_hal_pin_write
#define hal_pin_read loader_hal_pin_read
#define pin_signal loader_pin_signal
#define hal_reset_reason loader_hal_reset_reason
#define start_clock loader_start_clock
#define hal_init loader_hal_init
#define stand_still loader_stand_still
#define time_now loader_time_now
#define time_set loader_time_set
#define hal_can_get loader_hal_can_get
#define hal_can_send loader_hal_can_send
#define hal_can_accept loader_hal_can_accept
#define hal_can_status loader_hal_can_status
#define hal_can_init loader_hal_can_init
#pragma clang section text = ".loader.text" rodata = ".loader.rodata" bss = ".loader.bss" data = ".loader.data"
#include "stm32.h"
#undef IN_RAM
#define IN_RAM /* the RAM is the program's */
#ifdef __arm__
/* What clang calls by itself for structs. The names are local, so these are meant and not those of the program. */
#define MEMORY(suffix)                                                                                                 \
    __attribute__((used)) static void __aeabi_memcpy##suffix(void *restrict to, const void *restrict from, size_t n) { \
        for (size_t i = 0; i < n; i++)                                                                                 \
            ((uint8_t *)to)[i] = ((const uint8_t *)from)[i];                                                           \
    }                                                                                                                  \
    __attribute__((used)) static void __aeabi_memclr##suffix(void *to, size_t n) {                                     \
        for (size_t i = 0; i < n; i++)                                                                                 \
            ((uint8_t *)to)[i] = 0;                                                                                    \
    }
MEMORY()
MEMORY(4)
MEMORY(8)
#endif
#include "hal_system.c"

#include "hal_can.c"

#include "bus_loader_chip.h"

/* ------------------------------------------------------------- the flash */

typedef struct {
    uint32_t crc, bytes, version;
    bool sound;
} finding;

static struct {
    uint32_t serial, flags, error;
    uint32_t next, bytes, crc; /* of the image that comes in; bytes is 0 before BEGIN */
    uint32_t blank;            /* up to here its pages are erased */
    uint32_t heard;            /* ms */
    bool astray;               /* a frame that did not follow has been answered */
    finding program;
} l;

static const char *const names = (const char *)&loader_has.is_for;

static void sum_begins(void) {
    io_put(CRC_CR, CRC_BYTES_FIRST_LOWEST); /* the polynomial and the first value are those of a reset */
}

/* What stands at the beginning of a half of the flash. A double word with two wrong bits, which a write
 * without a supply can leave, raises an NMI, see below; the sum is wrong then. */
static finding look(uint32_t at) {
    finding f = {.crc = io_get(at + 4), .bytes = io_get(at + 8), .version = io_get(at + 12), .sound = false};
    if (io_get(at) != LOADER_MAGIC || f.bytes <= VECTORS_AT || f.bytes > AREA || f.bytes % 8)
        return f;
    for (uint32_t i = 0; i < LOADER_NAMES; i += 4) {
        uint32_t word = io_get(at + 16 + i);
        for (uint32_t k = 0; k < 4; k++)
            if ((uint8_t)(word >> 8 * k) != (uint8_t)names[i + k])
                return f;
    }
    sum_begins();
    for (uint32_t i = 8; i < f.bytes; i += 4)
        io_put(CRC_DR, io_get(at + i));
    f.sound = ~io_get(CRC_DR) == f.crc;
    return f;
}

static void flash_ready(void) {
    while (io_get(FLASH_SR) & FLASH_BSY) {
    }
}

static void flash_opens(void) {
    io_put(FLASH_SR, FLASH_ERRORS);
    if (io_get(FLASH_CR) & FLASH_LOCK) {
        io_put(FLASH_KEYR, 0x45670123); /* RM 5.7.3 */
        io_put(FLASH_KEYR, 0xcdef89ab);
    }
}

/* RM 5.3.6. The core stands still for 22 ms. */
static void erase(uint32_t at) {
    feed();
    flash_opens();
    io_put(FLASH_CR, FLASH_REST | FLASH_PER | (at - FLASH_BASE) / PAGE_BYTES << 3);
    io_put(FLASH_CR, io_get(FLASH_CR) | FLASH_STRT);
    flash_ready();
    io_put(FLASH_CR, FLASH_REST);
    /* RM 5.3.7: the cache still has what was there. It can only be emptied while it is off. */
    io_clear(FLASH_ACR, DCEN);
    io_set(FLASH_ACR, DCRST);
    io_clear(FLASH_ACR, DCRST);
    io_set(FLASH_ACR, DCEN);
}

/* RM 5.3.7: a double word of a page that is erased */
static bool program(uint32_t at, uint32_t low, uint32_t high) {
    flash_opens();
    io_put(FLASH_CR, FLASH_REST | FLASH_PG);
    io_put(at, low);
    io_put(at + 4, high);
    io_barrier();
    flash_ready();
    io_put(FLASH_CR, FLASH_REST);
    return io_get(at) == low && io_get(at + 4) == high;
}

/* The image takes the place of the program. Whatever ends this early: the image is still there, and the
 * program is not sound until its last double word is. */
static bool install(uint32_t bytes) {
    bool good = true;
    for (uint32_t i = 0; good && i < bytes; i += 8) {
        if (i % PAGE_BYTES == 0)
            erase(PROGRAM + i);
        good = program(PROGRAM + i, io_get(IMAGE + i), io_get(IMAGE + i + 4));
    }
    return good;
}

/* ------------------------------------------------------------- the bus */

static void answer(void) {
    hal_can_frame f;
    status_frame(&f, &loader_has.is_for, l.serial, LOADER_RUNS | l.flags | (l.program.sound ? LOADER_SOUND : 0),
                 l.error, l.next, l.program.version, l.program.crc);
    hal_can_send(loader_has.bus, &f); /* if there is no room the hub asks again */
}

/* The pages that the next frames go to, so that no page is erased while they come in: three fit into the
 * controller. */
static void make_room(void) {
    uint32_t end = l.next + LOADER_WINDOW * LOADER_CHUNK;
    for (; l.blank < end && l.blank < l.bytes; l.blank += PAGE_BYTES)
        erase(IMAGE + l.blank);
}

static void begin(const uint8_t *data) {
    uint32_t bytes = get32(data + 4), crc = get32(data + 8);
    bool same = l.bytes == bytes && l.crc == crc && l.error != LOADER_FLASH_BAD;
    l.error = bytes <= VECTORS_AT || bytes > AREA || bytes % 8 ? LOADER_TOO_LARGE : LOADER_FINE;
    for (int i = 0; i < LOADER_NAMES; i++)
        if ((char)data[16 + i] != names[i])
            l.error = LOADER_WRONG_BOARD;
    if (l.error)
        bytes = 0;
    l.bytes = bytes;
    l.crc = crc;
    if (!same || l.error)
        l.next = l.blank = 0;
    make_room();
}

/* True if an answer is due. */
static bool data(const uint8_t *data) {
    if (!l.bytes || get32(data + 4) != l.next) {
        bool first = !l.astray;
        l.astray = true;
        return first;
    }
    l.astray = false;
    for (uint32_t i = 0; i < LOADER_CHUNK && l.next < l.bytes; i += 8, l.next += 8) {
        if (!program(IMAGE + l.next, get32(data + 8 + i), get32(data + 12 + i))) {
            l.error = LOADER_FLASH_BAD;
            l.bytes = l.next = l.blank = 0;
            return true;
        }
    }
    if (l.next < l.bytes && l.next / LOADER_CHUNK % LOADER_WINDOW)
        return false;
    make_room();
    return true;
}

static void replace(void) {
    if (!l.bytes || l.next < l.bytes) {
        l.error = LOADER_INCOMPLETE;
        return;
    }
    finding image = look(IMAGE);
    l.error = !image.sound || image.bytes != l.bytes || image.crc != l.crc ? LOADER_DAMAGED : LOADER_FINE;
    if (l.error) {
        l.next = l.bytes = l.blank = 0;
        return;
    }
    if (!l.program.sound || l.program.crc != image.crc || l.program.bytes != image.bytes) {
        bool good = install(image.bytes);
        l.program = look(PROGRAM);
        if (!good || !l.program.sound)
            l.error = LOADER_FLASH_BAD;
    }
    if (!l.error)
        l.flags = 0;
}

static void hear(const hal_can_frame *f) {
    if (f->length < 1)
        return;
    l.heard = hal_millis();
    if (f->data[0] != LOADER_HELLO && f->data[0] != LOADER_ENTER && f->data[1] != LOADER_PROTOCOL) {
        if (f->data[0] != LOADER_DATA) {
            uint32_t was = l.error;
            l.error = LOADER_OTHER_PROTOCOL;
            answer();
            l.error = was;
        }
        return;
    }
    switch (f->data[0]) {
    case LOADER_HELLO:
    case LOADER_ENTER:
        break;
    case LOADER_BEGIN:
        if (f->length < 64)
            return;
        begin(f->data);
        break;
    case LOADER_DATA:
        if (f->length < 64 || !data(f->data))
            return;
        break;
    case LOADER_INSTALL:
        replace();
        break;
    case LOADER_START:
        if (l.program.sound)
            start_anew();
        break;
    default:
        return;
    }
    answer();
}

/* ------------------------------------------------------------- the start */

/* 8 s with LSI, which is up to 6 % faster or slower (DS table 44): RM 35.4 */
static void watch(void) {
    io_put(IWDG_KR, 0xcccc);
    io_put(IWDG_KR, 0x5555);
    io_put(IWDG_PR, 6); /* of 256 */
    io_put(IWDG_RLR, 1000);
}

/* The program finds the chip as a reset leaves it, but for the watchdog. */
static void start_program(void) {
    letter_write(STARTED);
    watch();
    io_put(CRC_CR, 0);
    io_clear(RCC_AHB1ENR, CRC_CLOCK);
    io_put(VTOR, PROGRAM + VECTORS_AT);
    io_barrier();
    io_launch(PROGRAM + VECTORS_AT);
}

void loader_main(void) {
#ifdef __arm__
    /* No instruction: who has the setup of the loader names this function, and it takes the vectors along. */
    __asm__ volatile(".reloc ., R_ARM_NONE, loader_vectors");
#endif
    uint32_t said = letter();
    /* The program before has never said that it is well, and has neither lost its supply nor been reset from outside:
     * a watchdog or it itself did it. */
    bool hung = said == STARTED && io_get(RCC_CSR) & BY_ITSELF;
    letter_write(0);
    l.next = l.bytes = l.crc = l.blank = l.error = 0;
    l.astray = false;
    l.flags = hung ? LOADER_HUNG : 0;
    l.serial = serial_of_chip();
    clocks_on(RCC_AHB1ENR, CRC_CLOCK);
    l.program = look(PROGRAM);
    if (!l.program.sound) {
        finding image = look(IMAGE);
        if (image.sound && install(image.bytes))
            l.program = look(PROGRAM);
    }
    if (l.program.sound && !hung && !(said & ENTER)) {
        start_program();
        return; /* only where a test plays the chip */
    }
    hal_init();
    watch();
    if (hal_can_init(loader_has.bus, loader_has.bit_rate, loader_has.data_rate))
        start_anew();
    hal_can_accept(loader_has.bus, LOADER_TO_NODE | l.serial, 0x1fffffff, true);
    hal_can_accept(loader_has.bus, LOADER_TO_NODE, 0x1fffffff, true);
    l.heard = hal_millis();
    answer();
    /* Without a hub a program that is well goes on. */
    while (!l.program.sound || l.flags & LOADER_HUNG || hal_millis() - l.heard < 10000) {
        hal_can_frame f;
        while (hal_can_get(loader_has.bus, &f))
            hear(&f);
        feed();
        hal_idle();
    }
    start_anew();
}

#ifdef __arm__
/* Two wrong bits in a double word of the flash: see look(). A second reason is a crystal that has stopped. */
static void loader_nmi(void) {
    if (!(io_get(FLASH_ECCR) & ECCD))
        start_anew();
    io_put(FLASH_ECCR, ECCD);
    io_barrier();
}

/* From the linker script */
extern uint32_t _loader_bss[], _loader_ebss[], _loader_stack[];

static void loader_reset(void) {
    io_set(SCB_CPACR, 0xfu << 20); /* clang moves bytes with the floating-point registers, too */
    __asm__ volatile("dsb\n isb");
    for (uint32_t *to = _loader_bss; to < _loader_ebss;)
        *to++ = 0;
    loader_main();
}

typedef union {
    void (*code)(void);
    void *stack;
} loader_vector;
__attribute__((section(".loader.vectors"), used)) static const loader_vector loader_vectors[16 + 22] = {
#pragma clang diagnostic push
#pragma clang diagnostic ignored "-Winitializer-overrides" /* the first line is for the gaps */
    [1 ... 16 + 21] = {.code = start_anew}, [0] = {.stack = _loader_stack},
    [1] = {.code = loader_reset},           [2] = {.code = loader_nmi},
    [15] = {.code = SysTick_Handler},       [16 + 21] = {.code = FDCAN1_IT0_IRQHandler},
#pragma clang diagnostic pop
};
#endif
#endif
