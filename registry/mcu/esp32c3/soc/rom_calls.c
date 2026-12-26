/* rom_calls.c - functions of the ROM that set registers of the pins and of the interrupts, and the one that calls the
 * program back. Names and arguments are those of ESP-IDF's headers esp32c3/rom/gpio.h, ets_sys.h, uart.h and efuse.h
 * and of its interrupt_deprecated.h. What they do is held against the true ROM in Espressif's emulator, but for what
 * that leaves out: the matrix of the pins, their drive, and the kind of an interrupt. */

/* ---------------------------------------------------------------- setting */

static void rom_changes(nh_part *p, chip *c, uint32_t at, uint32_t clear, uint32_t set) {
    bus_write(p, c, at, (bus_read(p, c, at, 4) & ~clear) | set, 4);
}

static bool rom_sets(nh_part *p, chip *c, uint32_t at, uint64_t *cycles) {
    enum { GPIO = 0x60004000, MUX = 0x60009000, MATRIX = 0x600c2000 };
    enum { ENABLE = MATRIX + 4 * MATRIX_ENABLE, KIND = MATRIX + 4 * MATRIX_TYPE };
    if (rom_cache(p, c, at))
        return true;
    *cycles = 20; /* an estimate, for all of them */
    switch (at) {
    case 0x400005a0: /* gpio_matrix_in: pad, signal, inverted */
        bus_write(p, c, GPIO + 4 * (GPIO_IN_SEL + (A(1) & 127)), BIT(6) | (A(2) ? BIT(5) : 0) | (A(0) & 31), 4);
        return true;
    case 0x400005a4: /* gpio_matrix_out: pad, signal, inverted, enable inverted. That it switches the pad on is in
                        ESP-IDF's uart.c. */
        if (A(0) >= PADS)
            return true;
        bus_write(p, c, GPIO + 4 * (GPIO_OUT_SEL + A(0)), (A(1) & 0xff) | (A(2) ? BIT(8) : 0) | (A(3) ? BIT(10) : 0),
                  4);
        bus_write(p, c, GPIO + 4 * GPIO_ENABLE_SET, BIT(A(0)), 4);
        return true;
    case 0x400005cc: /* gpio_pad_set_drv */
        if (A(0) < PADS)
            rom_changes(p, c, MUX + 4 * (MUX_PAD + A(0)), 3u << 10, (A(1) & 3) << 10);
        return true;
    case 0x400005e0: /* esprv_intc_int_set_priority */
        bus_write(p, c, MATRIX + 4 * (MATRIX_PRIORITY + (A(0) & 31)), A(1) & 15, 4);
        return true;
    case 0x400005e4: /* esprv_intc_int_set_threshold */
        bus_write(p, c, MATRIX + 4 * MATRIX_THRESHOLD, A(0) & 15, 4);
        return true;
    case 0x400005e8: /* esprv_intc_int_enable */
        rom_changes(p, c, ENABLE, 0, A(0));
        return true;
    case 0x400005ec: /* esprv_intc_int_disable */
        rom_changes(p, c, ENABLE, A(0), 0);
        return true;
    case 0x400005f0: /* esprv_intc_int_set_type: 1 for an edge */
        rom_changes(p, c, KIND, BIT(A(0) & 31), A(1) ? BIT(A(0) & 31) : 0);
        return true;
    case 0x400005f4: /* intr_matrix_set: core, source, interrupt */
        if (!A(0) && A(1) < SOURCES)
            bus_write(p, c, MATRIX + 4 * A(1), A(2) & 31, 4);
        return true;
    case 0x40000060: /* ets_apb_backup_init_lock_func: for copies of registers that the radio makes */
        bus_write(p, c, ROM_BACKUP_LOCKS, A(0), 4);
        bus_write(p, c, ROM_BACKUP_LOCKS + 4, A(1), 4);
        return true;
    case 0x40000070: /* uart_rx_one_char */
        if (c->uarts[0].rx_count) {
            bus_write(p, c, A(0), uart_reads(p, c, 0, UART_FIFO), 1);
            A(0) = 0;
        } else {
            A(0) = 1;
        }
        return true;
    case 0x40000134: /* esp_rom_spiflash_config_param */
        for (uint32_t i = 0; i < 6; i++)
            bus_write(p, c, ROM_FLASH_CHIP + 4 * i, A(i), 4);
        A(0) = 0;
        return true;
    case 0x40000350: /* esp_rom_newlib_init_common_mutexes: nothing here takes one */
        return true;
    case 0x4000071c: /* ets_efuse_get_spiconfig: the pins are the usual ones */
        A(0) = 0;
        return true;
    case 0x4000072c: /* ets_efuse_get_wp_pad: none is burnt */
        A(0) = 0x3f;
        return true;
    }
    *cycles = 0;
    return false;
}

/* ---------------------------------------------------------------- qsort() */

/* The method is that of J. L. Bentley and M. D. McIlroy, "Engineering a Sort Function", 1993, in the form that newlib
 * has: the order in which it compares, and so the one in which equal elements end up, is that of the true ROM.
 *
 * The program compares, and may be interrupted at it or go to another task. So all that is known in between lies on
 * its stack, as in the true one. */
typedef struct sort {
    uint32_t back;                       /* to where it was called from */
    uint32_t base, count, size, compare; /* of the part that is being sorted */
    uint32_t pa, pb, pc, pd, pl, pm, pn;
    uint32_t x, y, z;       /* three of which the middle one is sought */
    uint32_t round, before; /* which three, and whether x comes before y */
    uint32_t swapped;
    uint32_t place;   /* where sort_runs() goes on */
    uint32_t waiting; /* parts that are still to be sorted */
    struct {
        uint32_t base, count;
    } parts[16];
} sort;

static void sort_swaps(nh_part *p, chip *c, uint32_t a, uint32_t b, uint32_t n) {
    for (uint32_t i = 0; i < n; i++) {
        uint32_t x = rom_load(p, c, a + i), y = rom_load(p, c, b + i);
        bus_write(p, c, a + i, y, 1);
        bus_write(p, c, b + i, x, 1);
    }
}

/* The program compares two elements, and this function begins anew here with `is`, what it found. */
#define COMPARED(place_, a, b)                                                                                         \
    s->place = place_;                                                                                                 \
    A(0) = (a);                                                                                                        \
    A(1) = (b);                                                                                                        \
    return true;                                                                                                       \
    case place_:

/* False: everything is in order. */
static bool sort_runs(nh_part *p, chip *c, sort *s, int32_t is) {
    uint32_t n, d, left, right;
    switch (s->place) {
    default:
        for (;;) {
            s->swapped = 0;
            if (s->count >= 7) {
                s->pl = s->base;
                s->pm = s->base + s->count / 2 * s->size;
                s->pn = s->base + (s->count - 1) * s->size;
                /* 0 to 2: the middle of three in each third of many, 3: that of the ones found */
                for (s->round = s->count > 40 ? 0 : 3; s->count > 7 && s->round < 4; s->round++) {
                    d = s->count / 8 * s->size;
                    s->x = s->round == 1 ? s->pm - d : s->round == 2 ? s->pn - 2 * d : s->pl;
                    s->y = s->round == 0 ? s->pl + d : s->round == 2 ? s->pn - d : s->pm;
                    s->z = s->round == 0 ? s->pl + 2 * d : s->round == 1 ? s->pm + d : s->pn;
                    COMPARED(1, s->x, s->y)
                    s->before = is < 0;
                    COMPARED(2, s->y, s->z)
                    if (s->before ? is >= 0 : is <= 0) {
                        COMPARED(3, s->x, s->z)
                        s->y = (is < 0) == (s->before != 0) ? s->z : s->x;
                    }
                    *(s->round == 0 ? &s->pl : s->round == 2 ? &s->pn : &s->pm) = s->y;
                }
                /* What is like the first one goes to both ends, what is smaller before what is greater. */
                sort_swaps(p, c, s->base, s->pm, s->size);
                s->pa = s->pb = s->base + s->size;
                s->pc = s->pd = s->base + (s->count - 1) * s->size;
                for (;;) {
                    while (s->pb <= s->pc) {
                        COMPARED(4, s->pb, s->base)
                        if (is > 0)
                            break;
                        if (!is) {
                            s->swapped = 1;
                            sort_swaps(p, c, s->pa, s->pb, s->size);
                            s->pa += s->size;
                        }
                        s->pb += s->size;
                    }
                    while (s->pb <= s->pc) {
                        COMPARED(5, s->pc, s->base)
                        if (is < 0)
                            break;
                        if (!is) {
                            s->swapped = 1;
                            sort_swaps(p, c, s->pc, s->pd, s->size);
                            s->pd -= s->size;
                        }
                        s->pc -= s->size;
                    }
                    if (s->pb > s->pc)
                        break;
                    sort_swaps(p, c, s->pb, s->pc, s->size);
                    s->swapped = 1;
                    s->pb += s->size;
                    s->pc -= s->size;
                }
            }
            if (s->swapped) {
                s->pn = s->base + s->count * s->size;
                left = s->pb - s->pa, right = s->pd - s->pc;
                d = s->pa - s->base < left ? s->pa - s->base : left;
                sort_swaps(p, c, s->base, s->pb - d, d);
                n = s->pn - s->pd - s->size;
                d = right < n ? right : n;
                sort_swaps(p, c, s->pb, s->pn - d, d);
                /* The smaller part first, so that few of them wait; of two alike the right one */
                bool first = left < right;
                uint32_t bytes = first ? right : left;
                if (bytes > s->size) {
                    s->parts[s->waiting].base = first ? s->pn - right : s->base;
                    s->parts[s->waiting++].count = bytes / s->size;
                }
                s->base = first ? s->base : s->pn - right;
                s->count = (first ? left : right) / s->size;
            } else {
                for (s->pm = s->base + s->size; s->pm < s->base + s->count * s->size; s->pm += s->size)
                    for (s->pl = s->pm; s->pl > s->base; s->pl -= s->size) {
                        COMPARED(6, s->pl - s->size, s->pl)
                        if (is <= 0)
                            break;
                        sort_swaps(p, c, s->pl, s->pl - s->size, s->size);
                    }
                s->count = 0;
            }
            if (s->count > 1)
                continue;
            if (!s->waiting)
                return false;
            s->waiting--;
            s->base = s->parts[s->waiting].base;
            s->count = s->parts[s->waiting].count;
        }
    }
}

static void sort_step(nh_part *p, chip *c, sort *s, int32_t is) {
    enum { CYCLES = 60 /* from one comparison to the next: an estimate */ };
    uint32_t at = c->cpu.x[SP];
    if (sort_runs(p, c, s, is)) {
        rom_gives_out(p, c, at, s, sizeof *s);
        c->cpu.x[RA] = SORT_COMPARED;
        c->cpu.pc = s->compare & ~1u;
    } else {
        c->cpu.x[RA] = s->back;
        c->cpu.x[SP] = at + sizeof *s;
        c->cpu.pc = s->back & ~1u;
    }
    nh_core_resume(p, CYCLES * c->period);
}
_Static_assert(sizeof(sort) % 16 == 0, "the stack stays at a multiple of 16");

/* qsort(base, count, size, compare) */
static void sort_begins(nh_part *p, chip *c) {
    sort s = {.back = c->cpu.x[RA], .base = A(0), .count = A(1), .size = A(2), .compare = A(3)};
    c->cpu.x[SP] -= sizeof s;
    sort_step(p, c, &s, 0);
}

static void sort_goes_on(nh_part *p, chip *c) {
    sort s;
    rom_takes_in(p, c, (uint8_t *)&s, c->cpu.x[SP], sizeof s);
    sort_step(p, c, &s, (int32_t)A(0));
}
