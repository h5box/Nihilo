/* rom.c - functions in the ROM that programs call instead of having their own.
 *
 * Nothing of the ROM is here. When the core arrives at the address of a function the model does what that function
 * does. What that is was tried out with the true ROM in Espressif's emulator and in a chip: examples/truth/rom.
 * The cycles that stand in examples/truth/records/rom-revision-0.4.txt are the chip's; those of the other functions are
 * an estimate from them.
 *
 * What takes long is left for interrupts, as in the true one. The core then stands at the function's address + 2, where
 * no function begins, with what it needs to go on in the registers t0 to t2, which a function may change and an
 * interrupt has to keep. So a function may be called while others, below an interrupt, are not yet done. */

#define A(n) (c->cpu.x[10 + (n)])
enum { ROM_CYCLES = 6 /* to get in and out */, ROM_AT_ONCE = 64 /* longer than that an interrupt does not wait */ };

/* Variables of the ROM in the RAM: the addresses of the first two are in ESP-IDF's esp32c3.rom.ld, the others were
 * found by calling the functions that set them. */
enum {
    ROM_PRINT_USB = 0x3fcdffd0,
    ROM_PRINT_UART,
    ROM_PUTC1 = 0x3fcdf638,
    ROM_PUTC2 = 0x3fcdf63c,
    ROM_TICKS = 0x3fcdf64c,
    ROM_BACKUP_LOCKS = 0x3fcdf654, /* two functions, see ets_apb_backup_init_lock_func() */
    ROM_TABLE = 0x3fcdfffc         /* ets_ops_table_ptr: through this the ROM calls its own ets_delay_us() */
};
/* Where a comparison of the program for qsort() comes back to: the ROM has no function there. */
enum { SORT_COMPARED = ROM_FIRST + 2 };
enum { OWN_PUTC = 0x400481e2, OWN_TABLE = 0x3ff1b788 /* read in a chip that waited for a program */ };

/* Constants in the ROM that programs read: ESP-IDF looks at 0x3ff1fffc for the address of a table with the places of
 * what the ROM keeps in the RAM, rom_layout.h, to give the rest to malloc(). Of these one is known: where its variables
 * begin. Each program says so at its start: "heap_init: At 3FCDC710 len 00002950". Where the table lies is ours. */
#define ROM_DATA 0x3ff00000u
enum { ROM_DATA_BYTES = 128 << 10 }; /* TRM table 3.3-1 */
#define ROM_LAYOUT 0x3ff1fe00u
static uint32_t rom_constant(nh_part *p, uint32_t addr) {
    if (addr == 0x3ff1fffc)
        return ROM_LAYOUT;
    if (addr == ROM_LAYOUT + 4)
        return 0x3fcdf060;
    nh_fault(p,
             "the program reads 0x%08x among the constants of the ROM, which are not modelled: only the "
             "place of dram0_rtos_reserved_start (rom_layout.h) is",
             (unsigned)addr);
    return 0;
}

/* As the ROM leaves them for the program */
static void rom_variables(nh_part *p, chip *c) {
    bus_write(p, c, ROM_PRINT_USB, 1, 1);
    bus_write(p, c, ROM_PRINT_UART, 1, 1);
    bus_write(p, c, ROM_PUTC1, OWN_PUTC, 4);
    bus_write(p, c, ROM_PUTC2, 0, 4);
    bus_write(p, c, ROM_TICKS, (uint32_t)(NH_US / c->period), 4);
    bus_write(p, c, ROM_TABLE, OWN_TABLE, 4);
    static const uint32_t flash[] = {FLASH_ID, 2 << 20, 0x10000, 4096, 256, 0xffff}; /* as the ROM assumes it */
    bus_write(p, c, ROM_FLASH_DATA, ROM_FLASH_CHIP, 4);
    for (uint32_t i = 0; i < 16; i++) /* what follows are clocks of pause that it would add: none */
        bus_write(p, c, ROM_FLASH_CHIP + 4 * i, i < 6 ? flash[i] : 0, 4);
}

static uint32_t rom_load(nh_part *p, chip *c, uint32_t at) {
    return bus_read(p, c, at, 1);
}
static uint32_t lower(uint32_t ch) {
    return ch - 'A' < 26 ? ch | 0x20 : ch;
}
static uint32_t upper(uint32_t ch) {
    return ch - 'a' < 26 ? ch & ~0x20u : ch;
}

/* ------------------------------------------------------------------------ waiting */

/* It goes back to where it was called from. */
static void rom_returns(nh_part *p, chip *c, uint64_t cycles) {
    c->rom = ROM_NOTHING;
    wait_for(c, WAIT_ROM, NEVER);
    c->cpu.pc = c->cpu.x[RA] & ~1u;
    nh_core_resume(p, cycles * c->period);
}

static void rom_keeps(chip *c, int how, nh_time until) {
    c->rom = how;
    c->cpu.pc |= 2;
    c->cpu.x[T2] = c->cpu.pc ^ (uint32_t)how << 24;
    c->cpu.asleep = 1;
    wait_for(c, WAIT_ROM, until);
}

static void rom_takes(nh_part *p, chip *c, uint64_t cycles) {
    if (cycles <= ROM_AT_ONCE)
        rom_returns(p, c, cycles);
    else
        rom_keeps(c, ROM_WORKS, c->now + cycles * c->period);
}

static bool rom_sends(nh_part *p, chip *c, uint32_t at);
static bool rom_steps(nh_part *p, chip *c, uint32_t at);
static bool rom_flash(nh_part *p, chip *c, uint32_t at);
static bool rom_sums(nh_part *p, chip *c, uint32_t at, uint64_t *cycles);
static bool rom_sets(nh_part *p, chip *c, uint32_t at, uint64_t *cycles);
static void sort_begins(nh_part *p, chip *c);
static void sort_goes_on(nh_part *p, chip *c);

static void rom_due(nh_part *p, chip *c) {
    uint32_t at = c->cpu.pc & ~2u;
    if (!(c->rom == ROM_SENDS && rom_sends(p, c, at)) && !(c->rom == ROM_STEPS && rom_steps(p, c, at)))
        rom_returns(p, c, 0);
}

/* An interrupt begins. The time of a delay goes on meanwhile, that of work does not. */
static void rom_left(chip *c) {
    if (c->rom == ROM_NOTHING)
        return;
    if (c->rom != ROM_SENDS && c->rom != ROM_STEPS) {
        nh_time until = c->due[WAIT_ROM] - (c->rom == ROM_WORKS ? c->now : 0);
        c->cpu.x[T0] = (uint32_t)until;
        c->cpu.x[T1] = (uint32_t)(until >> 32);
    }
    c->rom = ROM_NOTHING;
    wait_for(c, WAIT_ROM, NEVER);
}

/* It has ended. */
static bool rom_goes_on(nh_part *p, chip *c, uint32_t at) {
    int how = (int)((c->cpu.x[T2] ^ at) >> 24);
    if (at % 4 != 2 || (c->cpu.x[T2] ^ at) & 0xffffff || how <= ROM_NOTHING || how > ROM_STEPS)
        return false;
    if (how == ROM_SENDS || how == ROM_STEPS) {
        if (!(how == ROM_SENDS ? rom_sends(p, c, at & ~2u) : rom_steps(p, c, at & ~2u)))
            rom_returns(p, c, 0);
        return true;
    }
    nh_time until = c->cpu.x[T0] | (nh_time)c->cpu.x[T1] << 32;
    until += how == ROM_WORKS ? c->now : 0;
    rom_keeps(c, how, until > c->now ? until : c->now);
    return true;
}

/* ------------------------------------------------------------------ memory and strings */

/* The bytes from `from` to `to`, words where both allow it. */
static void rom_copy(nh_part *p, chip *c, uint32_t to, uint32_t from, uint32_t n) {
    bool words = !((to | from) & 3), down = to - from < n;
    uint32_t whole = words ? n & ~3u : 0;
    for (uint32_t i = 0; i < n;) {
        uint32_t left = n - i, at = down ? left - 1 : i;
        if (words && (down ? left <= whole : i < whole)) {
            at = down ? left - 4 : i;
            bus_write(p, c, to + at, bus_read(p, c, from + at, 4), 4);
            i += 4;
        } else {
            bus_write(p, c, to + at, rom_load(p, c, from + at), 1);
            i++;
        }
    }
}

static uint32_t rom_length(nh_part *p, chip *c, uint32_t s, uint32_t most) {
    uint32_t n = 0;
    while (n < most && rom_load(p, c, s + n))
        n++;
    return n;
}

/* The first difference; at a zero they end if `text`. `bytes` counts how far it looked. */
static uint32_t rom_compare(nh_part *p, chip *c, uint32_t n, bool text, bool any_case, uint64_t *bytes) {
    for (uint32_t i = 0; i < n; i++) {
        uint32_t a = rom_load(p, c, A(0) + i), b = rom_load(p, c, A(1) + i);
        ++*bytes;
        if (any_case)
            a = lower(a), b = lower(b);
        if (a != b)
            return a - b;
        if (text && !a)
            break;
    }
    return 0;
}

static bool rom_among(nh_part *p, chip *c, uint32_t set, uint32_t ch) {
    for (uint32_t has; (has = rom_load(p, c, set)); set++)
        if (has == ch)
            return true;
    return false;
}

/* What the table of the C library says of a character */
static uint32_t kind_of(uint32_t ch) {
    enum { UPPER = 1, LOWER = 2, DIGIT = 4, SPACE = 8, POINT = 0x10, CONTROL = 0x20, BLANK = 0x80 };
    if (ch >= 128)
        return 0;
    if (ch - 9 < 5)
        return CONTROL | SPACE;
    if (ch < 32 || ch == 127)
        return CONTROL;
    if (ch == ' ')
        return SPACE | BLANK;
    return ch - 'A' < 26 ? UPPER : ch - 'a' < 26 ? LOWER : ch - '0' < 10 ? DIGIT : POINT;
}

static uint32_t rom_find(nh_part *p, chip *c, uint32_t in, uint32_t what, bool any_case, uint64_t *cycles) {
    for (uint32_t at = in;; at++) {
        uint32_t i = 0, a, b;
        do {
            a = rom_load(p, c, at + i), b = rom_load(p, c, what + i);
            *cycles += 8;
            if (!b)
                return at;
            i++;
        } while (any_case ? lower(a) == lower(b) : a == b);
        if (!rom_load(p, c, at))
            return 0;
    }
}

/* The digits of a number in any base from 2 to 36, and a zero behind them. */
static uint32_t rom_digits(nh_part *p, chip *c, uint32_t value, uint32_t to, uint32_t base, bool minus) {
    char text[34];
    int n = 0;
    if (base < 2 || base > 36) {
        bus_write(p, c, to, 0, 1);
        return 0;
    }
    do
        text[n++] = "0123456789abcdefghijklmnopqrstuvwxyz"[value % base];
    while (value /= base);
    if (minus)
        text[n++] = '-';
    for (uint32_t at = to; n; at++)
        bus_write(p, c, at, (uint8_t)text[--n], 1), bus_write(p, c, at + 1, 0, 1);
    return to;
}

/* -------------------------------------------------------------------- the serial ports */

/* A text goes out byte by byte, and t0 counts them. When it has to wait it is made once more, without what has gone. */
typedef struct text {
    uint32_t bytes;
    bool waits, mute, usb;
} text;

/* The true ROM looks 5000 times, in Espressif's emulator, whether the computer has fetched the last packet, and waits 1
 * us in between; the cycles beside that are an estimate. Then it gives up, and looks once for each character until
 * there is room again. */
enum { USB_LOOKS = 5000, USB_LOOK_CYCLES = 30 };

static void rom_out(nh_part *p, chip *c, text *t, uint32_t byte, bool usb) {
    if (t->waits || ++t->bytes <= c->cpu.x[T0])
        return;
    usb_port *u = &c->port;
    if (!usb) {
        t->waits = c->uarts[0].tx_count >= FIFO_BYTES - 2;
        if (!t->waits)
            uart_puts(p, c, 0, byte);
        uart_irqs(c, 0);
    } else if (u->in_ready) {
        t->usb = t->waits = !c->rom_alone && ++c->cpu.x[T1] < USB_LOOKS / 10;
        c->rom_alone = !t->waits;
    } else {
        c->rom_alone = false;
        u->in[u->in_count++] = (uint8_t)byte;
        if (byte == '\n' || u->in_count == sizeof u->in)
            u->in_ready = true;
    }
    if (!t->waits) {
        c->cpu.x[T0] = t->bytes;
        c->cpu.x[T1] = 0;
    }
}

/* A letter of ets_printf(): a line ends with both characters, and a carriage return that the program has written is
 * left out. */
static void rom_letter(nh_part *p, chip *c, text *t, uint32_t byte) {
    if (t->mute || byte == '\r')
        return;
    for (int second = byte != '\n'; second < 2; second++)
        for (int usb = 1; usb >= 0; usb--)
            if (bus_read(p, c, usb ? ROM_PRINT_USB : ROM_PRINT_UART, 1))
                rom_out(p, c, t, second ? byte : '\r', usb);
}

typedef struct words {
    uint32_t next; /* a1 to a7, and then the stack */
} words;
static uint32_t word_next(nh_part *p, chip *c, words *w) {
    uint32_t n = w->next++;
    return n < 8 ? A(n) : bus_read(p, c, c->cpu.x[SP] + 4 * (n - 8), 4);
}
static uint64_t pair_next(nh_part *p, chip *c, words *w) {
    w->next += w->next & 1;
    uint64_t low = word_next(p, c, w);
    return low | (uint64_t)word_next(p, c, w) << 32;
}

/* ets_printf(): %d %u %x %X %p %s %c with a width, `-`, `0`, `l` and `ll`. What it does not know it repeats, and then
 * it pads with the length that is left of the conversion before. Its result leaves out the 0x of %p. */
static uint32_t rom_printf(nh_part *p, chip *c, text *t) {
    words w = {1};
    uint32_t count = 0;
    int length = 0;
    for (uint32_t at = A(0), ch; (ch = rom_load(p, c, at++));) {
        if (ch != '%') {
            count++;
            rom_letter(p, c, t, ch);
            continue;
        }
        char digits[24];
        uint32_t from = 0, base = 0, longs = 0;
        int width = 0, taken = 0;
        ch = rom_load(p, c, at++);
        bool left = ch == '-', zeros, minus = false;
        if (left)
            ch = rom_load(p, c, at++);
        zeros = ch == '0';
        for (; ch - '0' < 10; ch = rom_load(p, c, at++))
            width = width < 100000 ? 10 * width + (int)(ch - '0') : width;
        if (ch == '.') {
            zeros = true;
            do
                ch = rom_load(p, c, at++);
            while (ch - '0' < 10);
        }
        for (; ch == 'l' && longs < 2; longs++)
            ch = rom_load(p, c, at++);
        switch (ch) {
        case 'p':
            rom_letter(p, c, t, '0');
            rom_letter(p, c, t, 'x');
            zeros = true;
            width = 8;
            base = 16;
            break;
        case 'd':
        case 'D':
        case 'u':
        case 'U':
            base = 10;
            break;
        case 'x':
        case 'X':
            base = 16;
            break;
        case 's':
            from = word_next(p, c, &w);
            length = from ? (int)rom_length(p, c, from, ~0u) : 6;
            break;
        case 'c':
        case 'C':
            count++;
            rom_letter(p, c, t, word_next(p, c, &w) & 0xff);
            continue;
        default:
            rom_letter(p, c, t, '%');
            if (!ch) {
                nh_fault(p, "a text for ets_printf() ends with %%, and the ROM would read on behind it");
                return count;
            }
            if (ch != '%') { /* a doubled one it does not count */
                rom_letter(p, c, t, ch);
                count += 2;
            }
        }
        if (base) {
            uint64_t value = longs == 2 ? pair_next(p, c, &w) : word_next(p, c, &w);
            if (ch == 'd' || ch == 'D') {
                int64_t is = longs == 2 ? (int64_t)value : (int32_t)value;
                minus = is < 0;
                value = minus ? 0 - (uint64_t)is : (uint64_t)is;
            } else {
                value = (uint32_t)value;
            }
            do
                digits[taken++] = (ch == 'X' ? "0123456789ABCDEF" : "0123456789abcdef")[value % base];
            while (value /= base);
            length = taken;
        }
        int pad = width - length - minus;
        if (minus && zeros)
            rom_letter(p, c, t, '-');
        for (int i = 0; !left && i < pad; i++)
            rom_letter(p, c, t, zeros ? '0' : ' ');
        if (minus && !zeros)
            rom_letter(p, c, t, '-');
        for (int i = 0; i < length; i++) {
            uint32_t is = base   ? (uint8_t)digits[length - 1 - i]
                          : from ? rom_load(p, c, from + (uint32_t)i)
                                 : (uint8_t) "<null>"[i];
            rom_letter(p, c, t, is);
        }
        for (int i = 0; left && i < pad; i++)
            rom_letter(p, c, t, ' ');
        count += (uint32_t)(minus + (pad > 0 ? pad : 0) + (length > 0 ? length : 0));
        length = length > 0 ? -1 : length - 1;
    }
    return count;
}

/* False: it is done, and its result stands in a0. */
static bool rom_sends(nh_part *p, chip *c, uint32_t at) {
    text t = {0};
    uint32_t result = 0;
    if (at == 0x40000068) { /* uart_tx_one_char() */
        for (int usb = 1; usb >= 0; usb--)
            if (rom_load(p, c, usb ? ROM_PRINT_USB : ROM_PRINT_UART))
                rom_out(p, c, &t, A(0) & 0xff, usb);
    } else if (at == 0x4000006c) { /* uart_tx_one_char2(), always */
        rom_out(p, c, &t, A(0) & 0xff, false);
    } else if (at == 0x40000080 || at == 0x40000084) { /* uart_tx_flush() and uart_tx_wait_idle() */
        t.waits = !A(0) && (c->uarts[0].tx_count || c->uarts[0].sending);
        result = A(0);
    } else {
        uint32_t with = bus_read(p, c, ROM_PUTC1, 4), second = bus_read(p, c, ROM_PUTC2, 4);
        t.mute = !with;
        if (with && with != OWN_PUTC)
            nh_fault(
                p,
                "ets_printf() of the ROM would call 0x%08x for every character, which is not modelled. That address "
                "stands at 0x%08x, in the RAM from 0x3fcde710 on that belongs to the ROM",
                (unsigned)with, ROM_PUTC1);
        if (second)
            nh_fault(p, "ets_printf() of the ROM would call 0x%08x as well for every character, which is not modelled",
                     (unsigned)second);
        t.mute |= with != OWN_PUTC || second;
        result = rom_printf(p, c, &t);
    }
    if (!t.waits) {
        A(0) = result;
        return false;
    }
    const uart *u = &c->uarts[0];
    nh_time soon = c->now + 10 * NH_US;
    uint32_t table = bus_read(p, c, ROM_TABLE, 4);
    if (t.usb && table != OWN_TABLE) {
        nh_fault(
            p,
            "the ROM waits until the computer has fetched the last packet from USB, and calls its delay through the "
            "word at 0x%08x, where the program has written 0x%08x over the 0x%08x of the ROM. A real chip jumps to "
            "nowhere and hangs. The RAM from 0x3fcde710 on belongs to the ROM: a stack must not begin above that",
            ROM_TABLE, (unsigned)table, OWN_TABLE);
        rom_keeps(c, ROM_WAITS, NEVER);
        return true;
    }
    if (t.usb)
        soon = c->now + 10 * (bus_read(p, c, ROM_TICKS, 4) + USB_LOOK_CYCLES) * c->period;
    else if (u->sending && u->ends > c->now)
        soon = u->ends;
    rom_keeps(c, ROM_SENDS, soon);
    return true;
}

/* ------------------------------------------------------------------------- arithmetic */

static uint64_t pair(const chip *c, int n) {
    return A(n) | (uint64_t)A(n + 1) << 32;
}
static void gives_pair(chip *c, uint64_t value) {
    A(0) = (uint32_t)value;
    A(1) = (uint32_t)(value >> 32);
}
static float single(uint32_t bits) {
    float f;
    memcpy(&f, &bits, sizeof f);
    return f;
}
static double twice(uint64_t bits) {
    double d;
    memcpy(&d, &bits, sizeof d);
    return d;
}
/* A result that is no number has one form there. */
static void gives_single(chip *c, float f) {
    uint32_t bits = 0x7fc00000;
    if (f == f)
        memcpy(&bits, &f, sizeof bits);
    A(0) = bits;
}
static void gives_double(chip *c, double d) {
    uint64_t bits = 0x7ff8000000000000;
    if (d == d)
        memcpy(&bits, &d, sizeof bits);
    gives_pair(c, bits);
}
/* To an integer of so many bits, towards 0, and to its end where the number is beyond it. What is no number is as far
 * as its sign says. */
static uint64_t whole(double d, int bits, bool sign) {
    double most = (double)(1ull << (bits - sign - 1)) * 2;
    uint64_t end = bits - sign == 64 ? ~0ull : (1ull << (bits - sign)) - 1;
    if (d != d)
        d = signbit(d) ? -INFINITY : INFINITY;
    if (d >= most)
        return end;
    if (sign)
        return d <= -most ? end + 1 : (uint64_t)(int64_t)d;
    return d <= -1 ? 0 : (uint64_t)d;
}
/* This one keeps what is no number. */
static uint64_t wider(uint32_t bits) {
    float f;
    double d;
    uint64_t made;
    memcpy(&f, &bits, sizeof f);
    d = f;
    memcpy(&made, &d, sizeof made);
    if (f != f)
        made = (uint64_t)(bits >> 31) << 63 | 0x7ff8ull << 48 | (uint64_t)(bits & 0x7fffff) << 29;
    return made;
}

static int bits_before(uint64_t v) {
    return v ? __builtin_clzll(v) : 64;
}
static int judged(double a, double b, int unordered) {
    return a != a || b != b ? unordered : (a > b) - (a < b);
}
static uint64_t quotient(uint64_t a, uint64_t b, bool sign, bool rest) {
    bool minus = sign && a >> 63, other = sign && b >> 63;
    a = minus ? 0 - a : a;
    b = other ? 0 - b : b;
    uint64_t v = rest ? a % b : a / b;
    return (rest ? minus : minus != other) ? 0 - v : v;
}

/* The arithmetic of the compiler's own library. False: not one of these. */
static bool rom_counts(nh_part *p, chip *c, uint32_t at, uint64_t *cycles) {
    uint64_t a = pair(c, 0), b = pair(c, 2);
    double da = twice(a), db = twice(b);
    float fa = single(A(0)), fb = single(A(1));
    uint32_t x = A(0), y = A(1), n = A(2);
    int longer = bits_before(y) - bits_before(x);
    uint64_t by_bits = longer < 0 || !y ? 14 : 14 * (uint64_t)(longer + 1);
    /* clang-format off */
    switch (at) {
    /* single precision */
    case 0x40000770: gives_single(c, fa + fb); *cycles = 85; break;
    case 0x40000898: gives_single(c, fa - fb); *cycles = 85; break;
    case 0x40000854: gives_single(c, fa * fb); *cycles = 114; break;
    case 0x400007bc: gives_single(c, fa / fb); *cycles = 189; break;
    case 0x40000870: A(0) = x ^ BIT(31); break;
    case 0x400007c8: case 0x4000087c: A(0) = judged(fa, fb, 1) != 0; *cycles = 25; break;
    case 0x4000081c: case 0x40000824: A(0) = (uint32_t)judged(fa, fb, -2); *cycles = 25; break;
    case 0x4000082c: case 0x40000838: A(0) = (uint32_t)judged(fa, fb, 2); *cycles = 25; break;
    case 0x400008c8: A(0) = fa != fa || fb != fb; break;
    /* double */
    case 0x4000076c: gives_double(c, da + db); *cycles = 108; break;
    case 0x40000894: gives_double(c, da - db); *cycles = 108; break;
    case 0x40000848: gives_double(c, da * db); *cycles = 213; break;
    case 0x400007b0: gives_double(c, da / db); *cycles = 382; break;
    case 0x40000868: A(1) ^= BIT(31); break;
    case 0x400007c4: case 0x40000864: A(0) = judged(da, db, 1) != 0; *cycles = 30; break;
    case 0x40000818: case 0x40000820: A(0) = (uint32_t)judged(da, db, -2); *cycles = 30; break;
    case 0x40000828: case 0x40000834: A(0) = (uint32_t)judged(da, db, 2); *cycles = 30; break;
    case 0x400008c4: A(0) = da != da || db != db; break;
    /* from one to the other, and to integers */
    case 0x400007cc: gives_pair(c, wider(x)); *cycles = 40; break;
    case 0x400008a4: gives_single(c, (float)da); *cycles = 50; break;
    case 0x400007e4: A(0) = (uint32_t)whole(twice(wider(x)), 32, true); *cycles = 23; break;
    case 0x400007f0: A(0) = (uint32_t)whole(twice(wider(x)), 32, false); *cycles = 23; break;
    case 0x400007e0: gives_pair(c, whole(twice(wider(x)), 64, true)); *cycles = 40; break;
    case 0x400007ec: gives_pair(c, whole(twice(wider(x)), 64, false)); *cycles = 40; break;
    case 0x400007dc: A(0) = (uint32_t)whole(da, 32, true); *cycles = 30; break;
    case 0x400007e8: A(0) = (uint32_t)whole(da, 32, false); *cycles = 30; break;
    case 0x400007d8: gives_pair(c, whole(da, 64, true)); *cycles = 40; break;
    /* from integers */
    case 0x40000800: gives_single(c, (float)(int32_t)x); *cycles = 52; break;
    case 0x40000810: gives_single(c, (float)x); *cycles = 52; break;
    case 0x400007f8: gives_single(c, (float)(int64_t)a); *cycles = 80; break;
    case 0x40000808: gives_single(c, (float)a); *cycles = 80; break;
    case 0x400007fc: gives_double(c, (int32_t)x); *cycles = 40; break;
    case 0x4000080c: gives_double(c, x); *cycles = 40; break;
    case 0x400007f4: gives_double(c, (double)(int64_t)a); *cycles = 80; break;
    case 0x40000804: gives_double(c, (double)a); *cycles = 80; break;
    /* integers of 64 bits */
    case 0x400007b4: case 0x4000083c: case 0x400008ac: case 0x400008bc: case 0x400008b0:
        if (!b) {
            nh_fault(p, "a number is divided by 0 in the ROM");
            gives_pair(c, 0);
            break;
        }
        if (at == 0x400008b0) { /* the rest goes to a4 */
            uint32_t to = A(4);
            bus_write(p, c, to, (uint32_t)(a % b), 4);
            bus_write(p, c, to + 4, (uint32_t)(a % b >> 32), 4);
        }
        gives_pair(c, quotient(a, b, at < 0x40000840, at == 0x4000083c || at == 0x400008bc));
        *cycles = 133;
        break;
    case 0x4000084c: gives_pair(c, a * b); break;
    case 0x4000077c: gives_pair(c, a << (n & 63)); break;
    case 0x40000830: gives_pair(c, a >> (n & 63)); break;
    case 0x40000780: gives_pair(c, a >> (n & 63) | (a >> 63 && n & 63 ? ~0ull << (64 - (n & 63)) : 0)); break;
    case 0x4000086c: gives_pair(c, 0 - a); break;
    case 0x40000784: gives_pair(c, __builtin_bswap64(a)); break;
    case 0x400007a0: A(0) = (uint32_t)(((int64_t)a > (int64_t)b) - ((int64_t)a < (int64_t)b) + 1); break;
    case 0x400008a8: A(0) = (uint32_t)((a > b) - (a < b) + 1); break;
    case 0x40000790: A(0) = (uint32_t)(bits_before(a >> 63 ? ~a : a) - 1); break;
    case 0x40000798: A(0) = (uint32_t)bits_before(a); break;
    case 0x400007a4: A(0) = a ? (uint32_t)__builtin_ctzll(a) : 64; break;
    case 0x400007d0: A(0) = a ? (uint32_t)__builtin_ctzll(a) + 1 : 0; break;
    case 0x40000884: A(0) = (uint32_t)__builtin_popcountll(a); break;
    /* of 32 bits; this library divides bit by bit, though the core can do it */
    case 0x40000788: A(0) = __builtin_bswap32(x); break;
    case 0x40000794: A(0) = (uint32_t)(bits_before(x >> 31 ? ~x : x) - 33); break;
    case 0x4000079c: A(0) = (uint32_t)bits_before(x) - 32; break;
    case 0x400007a8: A(0) = x ? (uint32_t)__builtin_ctz(x) : 32; break;
    case 0x400007d4: A(0) = x ? (uint32_t)__builtin_ctz(x) + 1 : 0; break;
    case 0x40000880: A(0) = (uint32_t)__builtin_popcount(x) & 1; break;
    case 0x40000888: A(0) = (uint32_t)__builtin_popcount(x); break;
    case 0x40000858: A(0) = x * y; break;
    case 0x400008b4: A(0) = y ? x / y : ~0u; *cycles = by_bits; break;
    case 0x400008c0: A(0) = y ? x % y : x; *cycles = by_bits; break;
    case 0x400007c0: A(0) = y ? (uint32_t)((int64_t)(int32_t)x / (int32_t)y) : x >> 31 ? 1 : ~0u; *cycles = by_bits; break;
    case 0x40000840: A(0) = y ? (uint32_t)((int64_t)(int32_t)x % (int32_t)y) : x; *cycles = by_bits; break;
    /* powers of whole numbers */
    case 0x40000890:
    case 0x4000088c: {
        bool fine = at == 0x4000088c;
        uint32_t power = fine ? n : y, left = power >> 31 ? 0 - power : power;
        double d = left & 1 ? da : 1;
        float f = left & 1 ? fa : 1;
        while (left >>= 1) {
            da *= da;
            fa *= fa;
            d = left & 1 ? d * da : d;
            f = left & 1 ? f * fa : f;
            *cycles += fine ? 213 : 114;
        }
        fine ? gives_double(c, power >> 31 ? 1 / d : d) : gives_single(c, power >> 31 ? 1 / f : f);
        break;
    }
    default: return false;
    }
    /* clang-format on */
    if (!*cycles)
        *cycles = 15;
    return true;
}

/* ------------------------------------------------------------------------------ calls */

/* memset(): byte by byte to a multiple of 16, 16 bytes at a time in 8 cycles, and the rest byte by byte. Measured with
 * 16 and 1024 bytes from a multiple of 16 and from 8 behind one; how the 26 for both ends divide is an estimate. */
static uint64_t set_cycles(uint32_t at, uint32_t n) {
    enum { HEAD = 17, TAIL = 9, BLOCKS = 16 };
    uint64_t cycles = 0;
    uint32_t head = -at & 15;
    if (n >= 16 && head) {
        cycles = HEAD + head;
        n -= head;
    }
    if (n >= 16)
        cycles += BLOCKS + n / 16 * 8;
    if (n % 16 || !cycles)
        cycles += TAIL + n % 16;
    return cycles;
}

/* Strings and memory */
static bool rom_strings(nh_part *p, chip *c, uint32_t at, uint64_t *cycles) {
    enum { UPPER = 1, LOWER = 2, DIGIT = 4, SPACE = 8, POINT = 0x10, CONTROL = 0x20, BLANK = 0x80 };
    uint32_t x = A(0), y = A(1), n = A(2), length, i;
    uint64_t bytes = 0;
    bool odd = (x | y) & 3;
    switch (at) {
    case 0x40000354: /* memset */
    case 0x4000037c: /* bzero */
        n = at == 0x4000037c ? y : n;
        y = at == 0x4000037c ? 0 : y & 0xff;
        for (i = 0; i < n; i++)
            bus_write(p, c, x + i, y, 1);
        *cycles = set_cycles(x, n);
        break;
    case 0x40000358: /* memcpy */
    case 0x4000035c: /* memmove, byte by byte */
        rom_copy(p, c, x, y, n);
        *cycles = at == 0x4000035c ? 9 * (uint64_t)n + 7 : odd ? 8 * (uint64_t)n + 2 : 37 + 2 * (uint64_t)n / 3;
        break;
    case 0x40000360: /* memcmp */
    case 0x40000814: /* __gcc_bcmp */
        A(0) = rom_compare(p, c, n, false, false, &bytes);
        *cycles = odd ? 8 * bytes : bytes * 5 / 2 + 5;
        break;
    case 0x4000036c: /* strcmp */
    case 0x400003e8: /* strcoll */
        A(0) = rom_compare(p, c, ~0u, true, false, &bytes);
        *cycles = odd ? 8 * bytes : 2 * bytes + 28;
        break;
    case 0x40000370: /* strncmp */
        A(0) = rom_compare(p, c, n, true, false, &bytes);
        *cycles = 8 * bytes;
        break;
    case 0x400003d0: /* strcasecmp */
    case 0x400003f8: /* strncasecmp */
        A(0) = rom_compare(p, c, at == 0x400003d0 ? ~0u : n, true, true, &bytes);
        *cycles = 16 * bytes;
        break;
    case 0x40000364: /* strcpy */
        length = rom_length(p, c, y, ~0u);
        rom_copy(p, c, x, y, length + 1);
        *cycles = odd ? 8 * (uint64_t)length : 7 * (uint64_t)length / 2 + 17;
        break;
    case 0x40000368: /* strncpy */
        length = rom_length(p, c, y, n);
        rom_copy(p, c, x, y, length);
        for (i = length; i < n; i++)
            bus_write(p, c, x + i, 0, 1);
        *cycles = 6 * (uint64_t)n;
        break;
    case 0x400003d8: /* strcat */
    case 0x400003fc: /* strncat */
        i = rom_length(p, c, x, ~0u);
        length = rom_length(p, c, y, at == 0x400003d8 ? ~0u : n);
        rom_copy(p, c, x + i, y, length);
        bus_write(p, c, x + i + length, 0, 1);
        *cycles = 6 * ((uint64_t)i + length);
        break;
    case 0x400003f0: /* strlcpy */
    case 0x400003ec: /* strlcat */
        i = at == 0x400003ec ? rom_length(p, c, x, n) : 0;
        length = rom_length(p, c, y, ~0u);
        A(0) = i + length;
        if (i < n) {
            uint32_t fits = length < n - i ? length : n - i - 1;
            rom_copy(p, c, x + i, y, fits);
            bus_write(p, c, x + i + fits, 0, 1);
        }
        *cycles = 6 * ((uint64_t)i + length);
        break;
    case 0x40000374: /* strlen */
    case 0x40000404: /* strnlen */
        A(0) = rom_length(p, c, x, at == 0x40000374 ? ~0u : y);
        *cycles = 5 * (uint64_t)A(0) / 2 + 25;
        break;
    case 0x40000378: /* strstr */
    case 0x400003d4: /* strcasestr */
        A(0) = rom_find(p, c, x, y, at == 0x400003d4, cycles);
        break;
    case 0x400003c4: /* memccpy */
    case 0x400003c8: /* memchr */
        length = at == 0x400003c4 ? A(3) : n;
        y = at == 0x400003c4 ? n : y;
        A(0) = 0;
        for (i = 0; i < length && !A(0); i++) {
            uint32_t is = rom_load(p, c, (at == 0x400003c4 ? A(1) : x) + i);
            if (at == 0x400003c4)
                bus_write(p, c, x + i, is, 1);
            if (is == (y & 0xff))
                A(0) = x + i + (at == 0x400003c4);
        }
        *cycles = 6 * (uint64_t)i;
        break;
    case 0x400003cc: /* memrchr */
        for (i = n; i && rom_load(p, c, x + i - 1) != (y & 0xff); i--)
            *cycles += 6;
        A(0) = i ? x + i - 1 : 0;
        break;
    case 0x400003e0: /* strchr */
    case 0x40000408: /* strrchr */
        length = rom_length(p, c, x, ~0u);
        A(0) = 0;
        for (i = 0; i <= length && (at == 0x40000408 || !A(0)); i++)
            if (rom_load(p, c, x + i) == (y & 0xff))
                A(0) = x + i;
        *cycles = 6 * (uint64_t)i;
        break;
    case 0x400003e4: /* strcspn */
    case 0x40000410: /* strspn */
        for (i = 0; (length = rom_load(p, c, x + i)) && rom_among(p, c, y, length) == (at == 0x40000410); i++)
            *cycles += 16;
        A(0) = i;
        break;
    case 0x4000040c: /* strsep */
        x = bus_read(p, c, x, 4);
        if (x) {
            for (i = 0; (length = rom_load(p, c, x + i)) && !rom_among(p, c, y, length); i++)
                *cycles += 16;
            if (length)
                bus_write(p, c, x + i, 0, 1);
            bus_write(p, c, A(0), length ? x + i + 1 : 0, 4);
        }
        A(0) = x;
        break;
    case 0x400003f4: /* strlwr */
    case 0x40000418: /* strupr */
        for (i = 0; (length = rom_load(p, c, x + i)); i++)
            bus_write(p, c, x + i, at == 0x400003f4 ? lower(length) : upper(length), 1);
        *cycles = 8 * (uint64_t)i;
        break;
        /* clang-format off */
    case 0x40000388: A(0) = kind_of(x) & (UPPER | LOWER | DIGIT); break;
    case 0x4000038c: A(0) = kind_of(x) & (UPPER | LOWER); break;
    case 0x40000390: A(0) = x < 128; break;
    case 0x40000394: A(0) = x == ' ' || x == '\t'; break;
    case 0x40000398: A(0) = kind_of(x) & CONTROL; break;
    case 0x4000039c: A(0) = kind_of(x) & DIGIT; break;
    case 0x400003a0: A(0) = (kind_of(x) & (UPPER | LOWER)) == LOWER ? 1 : 0; break;
    case 0x400003a4: A(0) = kind_of(x) & (POINT | UPPER | LOWER | DIGIT); break;
    case 0x400003a8: A(0) = kind_of(x) & (POINT | UPPER | LOWER | DIGIT | BLANK); break;
    case 0x400003ac: A(0) = kind_of(x) & POINT; break;
    case 0x400003b0: A(0) = kind_of(x) & SPACE; break;
    case 0x400003b4: A(0) = kind_of(x) & UPPER; break;
    case 0x400003b8: A(0) = upper(x); break;
    case 0x400003bc: A(0) = lower(x); break;
    case 0x400003c0: A(0) = x & 127; break;
    case 0x40000424: case 0x4000042c: A(0) = x >> 31 ? 0 - x : x; break; /* abs, labs */
    case 0x40000444: A(0) = rom_digits(p, c, x, y, n, false); *cycles = 300; break; /* utoa */
    case 0x40000448: /* itoa */
        A(0) = n == 10 && x >> 31 ? rom_digits(p, c, 0 - x, y, n, true) : rom_digits(p, c, x, y, n, false);
        *cycles = 300;
        break;
    /* clang-format on */
    case 0x40000428: /* div */
    case 0x40000430: /* ldiv */
        A(0) = y ? (uint32_t)((int64_t)(int32_t)x / (int32_t)y) : ~0u;
        A(1) = y ? (uint32_t)((int64_t)(int32_t)x % (int32_t)y) : x;
        *cycles = 70;
        break;
    default:
        return false;
    }
    return true;
}

/* A sum of ESP-IDF, esp_rom_crc.h: the register is inverted before and after. */
static uint32_t rom_crc(nh_part *p, chip *c, int bits, uint32_t poly, bool low_first) {
    uint32_t all = bits == 32 ? ~0u : BIT(bits) - 1, crc = ~A(0) & all;
    for (uint32_t i = 0; i < A(2); i++) {
        uint32_t byte = rom_load(p, c, A(1) + i);
        crc ^= low_first ? byte : byte << (bits - 8);
        for (int k = 0; k < 8; k++)
            if (low_first)
                crc = crc >> 1 ^ (crc & 1 ? poly : 0);
            else
                crc = (crc << 1 ^ (crc >> (bits - 1) & 1 ? poly : 0)) & all;
    }
    return ~crc & all;
}

/* newlib's order: ra, s0 to s11, sp */
static void rom_jumps(nh_part *p, chip *c, bool back) {
    static const uint8_t kept[] = {1, 8, 9, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 2};
    uint32_t at = A(0);
    for (uint32_t i = 0; i < sizeof kept; i++)
        if (back)
            c->cpu.x[kept[i]] = bus_read(p, c, at + 4 * i, 4);
        else
            bus_write(p, c, at + 4 * i, c->cpu.x[kept[i]], 4);
    A(0) = !back ? 0 : A(1) ? A(1) : 1;
}

static void rom_changes(nh_part *p, chip *c, uint32_t at, uint32_t clear, uint32_t set) {
    bus_write(p, c, at, (bus_read(p, c, at, 4) & ~clear) | set, 4);
}

/* esp_rom_regi2c_read(), .._read_mask(), .._write() and .._write_mask(), as esp_rom_regi2c.h of ESP-IDF declares them:
 * block, host, register, for a mask its highest and lowest bit, value. In what order they use the bus is as in
 * ESP-IDF's own functions of that name for a sister chip, esp_rom_regi2c_esp32s2.c. What differs here was seen from
 * outside, in a trace of the registers that Espressif's emulator writes when they are called: another value for the
 * field of ANA_CONFIG2, and that a plain write opens no block, which is left to the program. */
static uint32_t rom_analog(nh_part *p, chip *c, uint32_t at, uint64_t *cycles) {
    enum { BUS = 0x6000e000, OPENS = 0x6000e044, OPENS2 = 0x6000e048, TRIP = 80 /* an estimate */ };
    enum { FIELD = 0x1fff << 4, FIELD_IS = 0x1ff4 << 4 };
    bool writes = at >= 0x4000195c, masked = at == 0x40001958 || at == 0x40001960;
    uint32_t block = A(0) & 0xff, which = A(2) & 0xff, high = masked ? A(3) : 7, low = masked ? A(4) : 0;
    uint32_t field = ((1u << ((high - low + 1) & 31)) - 1) << (low & 31), value = A(masked ? 5 : 3), old = 0;
    if (!writes || masked) {
        rom_changes(p, c, OPENS2, FIELD, FIELD_IS);
        bus_write(p, c, OPENS, ~analog_opens(block), 4);
        bus_write(p, c, BUS, ANA_GO | which << 8 | block, 4);
        old = bus_read(p, c, BUS, 4) >> 16 & 0xff;
        *cycles += TRIP;
    }
    if (!writes)
        return (old & field) >> (low & 31);
    value = masked ? (old & ~field) | (value << (low & 31) & field) : value;
    rom_changes(p, c, OPENS2, FIELD, FIELD_IS);
    bus_write(p, c, BUS, ANA_GO | ANA_WRITE | (value & 0xff) << 16 | which << 8 | block, 4);
    *cycles += TRIP;
    return A(0);
}

/* The core arrives where nothing stands. False if that is no function which is modelled. */
static bool rom_called(nh_part *p, chip *c, uint32_t at) {
    uint64_t cycles = 0;
    if (at < ROM_FIRST || at >= ROM_RADIO_END)
        return false;
    if (at == SORT_COMPARED) {
        sort_goes_on(p, c);
        return true;
    }
    if (at % 4)
        return rom_goes_on(p, c, at);
    if (rom_flash(p, c, at))
        return true;
    if (rom_counts(p, c, at, &cycles) || rom_strings(p, c, at, &cycles) || rom_sums(p, c, at, &cycles) ||
        rom_sets(p, c, at, &cycles)) {
        rom_takes(p, c, ROM_CYCLES + cycles);
        return true;
    }
    switch (at) {
    case 0x40000040: /* ets_printf */
    case 0x40000068: /* uart_tx_one_char */
    case 0x4000006c: /* uart_tx_one_char2 */
    case 0x40000080: /* uart_tx_flush */
    case 0x40000084: /* uart_tx_wait_idle */
        if (A(0) && (at == 0x40000080 || at == 0x40000084))
            return false;
        c->cpu.x[T0] = c->cpu.x[T1] = 0;
        if (rom_sends(p, c, at))
            return true;
        cycles = at == 0x40000040 ? 30 * (uint64_t)c->cpu.x[T0] : 0;
        break;
    case 0x40000050: /* ets_delay_us: until the cycles of the core have been counted, as many as it believes to be in 1
                        us */
        rom_keeps(c, ROM_WAITS, c->now + ((nh_time)A(0) * bus_read(p, c, ROM_TICKS, 4) + 8) * c->period);
        return true;
    case 0x40000044: /* ets_install_putc1 */
        bus_write(p, c, ROM_PUTC1, A(0), 4);
        break;
    case 0x4000004c: /* ets_install_putc2 */
        bus_write(p, c, ROM_PUTC2, A(0), 4);
        break;
    case 0x40000048: /* ets_install_uart_printf */
        bus_write(p, c, ROM_PUTC1, OWN_PUTC, 4);
        break;
    case 0x40000140: { /* esp_rom_spiflash_unlock(): as in esp_rom_spiflash.c of ESP-IDF, and as it writes the
                          registers in Espressif's emulator, it writes the status of the flash anew, waits for that
                          and ends without leave to write. No bit that protects is ever set here. */
        nh_time from = c->flash.bytes ? c->due[WAIT_FLASH] : c->now;
        A(0) = 0;
        c->flash.enabled = false;
        nh_flash_waits(p, from + STATUS_TIME);
        rom_keeps(c, ROM_WAITS, from + STATUS_TIME);
        return true;
    }
    case 0x40001954: /* rom_i2c_readReg */
    case 0x40001958: /* rom_i2c_readReg_Mask */
    case 0x4000195c: /* rom_i2c_writeReg */
    case 0x40001960: /* rom_i2c_writeReg_Mask */
        A(0) = rom_analog(p, c, at, &cycles);
        break;
    case 0x40000018: /* rtc_get_reset_reason */
        A(0) = c->cause;
        break;
    case 0x40000580: /* ets_get_apb_freq */
        A(0) = 80000000;
        break;
    case 0x40000584: /* ets_get_cpu_frequency, in MHz */
        A(0) = bus_read(p, c, ROM_TICKS, 4);
        break;
    case 0x40000588: /* ets_update_cpu_frequency */
        bus_write(p, c, ROM_TICKS, A(0), 4);
        break;
    case 0x40000598: /* ets_get_xtal_freq */
        A(0) = 40000000;
        break;
    case 0x40000434: /* qsort */
        sort_begins(p, c);
        return true;
    case 0x40000090: /* software_reset */
    case 0x40000094: /* software_reset_cpu */
        ask_reset(c, at == 0x40000090 ? RESET_SOFTWARE : RESET_SOFTWARE_CPU);
        c->cpu.asleep = 1;
        return true;
    case 0x4000041c: /* longjmp */
    case 0x40000420: /* setjmp */
        rom_jumps(p, c, at == 0x4000041c);
        cycles = 20;
        break;
    case 0x40000628: /* crc32_le */
    case 0x4000062c: /* crc32_be */
        cycles = 16 * (uint64_t)A(2) + 6;
        A(0) = at == 0x40000628 ? rom_crc(p, c, 32, 0xedb88320, true) : rom_crc(p, c, 32, 0x04c11db7, false);
        break;
    case 0x40000630: /* crc16_le */
    case 0x40000634: /* crc16_be */
        cycles = 16 * (uint64_t)A(2) + 6;
        A(0) = at == 0x40000630 ? rom_crc(p, c, 16, 0x8408, true) : rom_crc(p, c, 16, 0x1021, false);
        break;
    case 0x40000638: /* crc8_le */
    case 0x4000063c: /* crc8_be */
        cycles = 16 * (uint64_t)A(2) + 6;
        A(0) = at == 0x40000638 ? rom_crc(p, c, 8, 0xe0, true) : rom_crc(p, c, 8, 0x07, false);
        break;
    default:
        return false;
    }
    rom_takes(p, c, ROM_CYCLES + cycles);
    return true;
}
