/* exact.c - what blocks.c asks by looking again and again, to a cycle: the core sleeps until the unit interrupts it, so
 * it fetches nothing meanwhile either. And what the first record of a real chip left open. DS is the datasheet. */
#include "truth.h"

enum { ON_DMA = 11, ON_PIO = 7, ON_PWM = 4, ON_SPI = 18, ON_UART = 20, ON_ADC = 22, ON_I2C = 24 };
#define ICSR REG(0xe000ed04)

/* Writes a word that starts a unit, sleeps, and returns the cycles from in front of the write to behind the interrupt
 * that the unit then asks for. Interrupts are off, so no handler runs. A SysTick that is over, after 134 ms, wakes the
 * core as well, and the third time that is too long. */
__attribute__((noinline)) static uint32_t until(int irq, uint32_t at, uint32_t value) {
    uint32_t before, after;
    REG(SYST_CSR) = 7;
    __asm__ volatile("ldr %0, [%2]\n str %3, [%4]\n wfi\n ldr %1, [%2]"
                     : "=&l"(before), "=&l"(after)
                     : "l"(SYST_CVR), "l"(value), "l"(at)
                     : "memory");
    for (uint32_t n = 0; !(REG(NVIC_ISPR(irq)) & BIT(irq)); n++) {
        if (n == 2) {
            stuck("an interrupt");
            break;
        }
        ICSR = BIT(25);
        __asm__ volatile("wfi\n ldr %0, [%1]" : "=l"(after) : "l"(SYST_CVR));
    }
    REG(SYST_CSR) = 5;
    ICSR = BIT(25);
    return between(before, after);
}
/* Around each: the unit asks for nothing before and nothing after. */
static void listen(int irq) {
    REG(NVIC_ISPR(irq) + 0x80) = BIT(irq);
    REG(NVIC_ISER(irq)) = BIT(irq);
}
static void deaf(int irq) {
    REG(NVIC_ISER(irq) + 0x80) = BIT(irq);
    REG(NVIC_ISPR(irq) + 0x80) = BIT(irq);
}

static void fresh(uint32_t reset) {
    SET(RESETS_RESET) = BIT(reset);
    CLEAR(RESETS_RESET) = BIT(reset);
    UNTIL("reset", REG(RESETS_DONE) & BIT(reset))
}

static void say3(const char *group, const char *name, const char *what, uint32_t value) {
    char all[64];
    uint32_t n = 0;
    for (; *group && n < sizeof all - 1; group++)
        all[n++] = *group;
    for (; *name && n < sizeof all - 1; name++)
        all[n++] = *name;
    all[n] = 0;
    say2(all, what, value);
}

/* ----------------------------------------------------------------- watchdog */

/* WATCHDOG_CTRL at each step: the time in its lower 24 bits, above it who pauses it, bit 30 on. It is stopped again
 * seconds before the end. */
static void dog(void) {
    static const char group[] = "dog_";
    uint32_t psm = REG(PSM_WDSEL);
    say2(group, "reason", REG(WATCHDOG_REASON));
    say2(group, "psm_wdsel", psm);
    say2(group, "resets_wdsel", REG(RESETS_RESET + 4));
    say2(group, "tick", REG(WATCHDOG_TICK) & 0x7ff);
    say2(group, "before", REG(WATCHDOG_CTRL));
    REG(WATCHDOG_LOAD) = 0xffffff;
    say2(group, "loaded", REG(WATCHDOG_CTRL));
    SET(WATCHDOG_CTRL) = BIT(30);
    say2(group, "on", REG(WATCHDOG_CTRL));
    hal_delay_us(1000);
    say2(group, "on_1ms", REG(WATCHDOG_CTRL));
    REG(WATCHDOG_LOAD) = 0xffffff;
    say2(group, "loaded_again", REG(WATCHDOG_CTRL));
    hal_delay_us(1000);
    say2(group, "loaded_again_1ms", REG(WATCHDOG_CTRL));
    CLEAR(WATCHDOG_CTRL) = 7u << 24;
    REG(WATCHDOG_LOAD) = 0xffffff;
    hal_delay_us(1000);
    say2(group, "never_paused_1ms", REG(WATCHDOG_CTRL));
    REG(PSM_WDSEL) = BIT(16);
    REG(WATCHDOG_LOAD) = 0xffffff;
    hal_delay_us(1000);
    say2(group, "for_core_1_1ms", REG(WATCHDOG_CTRL));
    CLEAR(WATCHDOG_CTRL) = BIT(30);
    REG(PSM_WDSEL) = psm;
    say2(group, "off", REG(WATCHDOG_CTRL));
    SET(WATCHDOG_CTRL) = 7u << 24;
}

static void wait_cycles(uint32_t n) {
    for (uint32_t began = now(); between(began, now()) < n;) {
    }
}

/* A real one kept its time at 1000000, whatever was loaded, though its tick ran (dog_ in
 * ../records/rp2040-exact-silicon-b2.txt). What gets it going? The least time that is loaded here is a quarter of a
 * second at two for each microsecond (RP2040-E1), and each step stops it again after 2 ms at most. */
static void dog_wakes(void) {
    static const char group[] = "dog_wakes_";
    enum { TICKS_ON = 1 << 9 | 12, LESS = 500000, MORE = 4000000, ON = 1 << 30, PAUSES = 7 << 24 };
    uint32_t pauses = REG(WATCHDOG_CTRL) & PAUSES;
    CLEAR(WATCHDOG_CTRL) = PAUSES;
    say2(group, "tick", REG(WATCHDOG_TICK));
    wait_cycles(40);
    say2(group, "tick_later", REG(WATCHDOG_TICK));
    static const struct {
        const char *name;
        uint32_t first, then; /* loaded one after the other */
        bool on_before;       /* it is on when it is loaded */
        bool new_tick;        /* its tick is stopped and started again before */
    } ways[] = {{"less", LESS, 0, false, false},     {"more", MORE, 0, false, false},
                {"twice", MORE, LESS, false, false}, {"on_less", LESS, 0, true, false},
                {"on_more", MORE, 0, true, false},   {"tick_less", LESS, 0, false, true},
                {"tick_more", MORE, 0, false, true}, {"tick_on_less", LESS, 0, true, true}};
    for (uint32_t i = 0; i < COUNT(ways); i++) {
        if (ways[i].new_tick) { /* TIMER stands meanwhile */
            REG(WATCHDOG_TICK) = 0;
            wait_cycles(125);
            say3(group, ways[i].name, "_tick_off", REG(WATCHDOG_TICK) & 0x7ff);
            REG(WATCHDOG_TICK) = TICKS_ON;
            wait_cycles(1250);
        }
        if (ways[i].on_before) {
            /* Never without a time that is long enough, were it to start here */
            REG(WATCHDOG_LOAD) = MORE;
            SET(WATCHDOG_CTRL) = ON;
        }
        REG(WATCHDOG_LOAD) = ways[i].first;
        if (ways[i].then)
            REG(WATCHDOG_LOAD) = ways[i].then;
        SET(WATCHDOG_CTRL) = ON;
        say3(group, ways[i].name, "_at_once", REG(WATCHDOG_CTRL) & 0xffffff);
        wait_cycles(1250);
        say3(group, ways[i].name, "_10_us", REG(WATCHDOG_CTRL) & 0xffffff);
        wait_cycles(125000);
        say3(group, ways[i].name, "_1_ms", REG(WATCHDOG_CTRL) & 0xffffff);
        CLEAR(WATCHDOG_CTRL) = ON;
    }
    SET(WATCHDOG_CTRL) = pauses;
}

/* --------------------------------------------------------------------- DMA */

#define DMA(offset) REG(0x50000000u + (offset))
enum { SIZE_1 = 0, SIZE_2 = 1 << 2, SIZE_4 = 2 << 2, READS_ON = 1 << 4, WRITES_ON = 1 << 5, ALWAYS = 0x3f << 15 };
enum { BOTH_ON = READS_ON | WRITES_ON, SRAM_4 = 0x20040000, SRAM_4B = 0x20040800, SCRATCH = 0x4005800c };
static uint32_t from[72] __attribute__((aligned(16))), to[72] __attribute__((aligned(16)));

static uint32_t copied(uint32_t source, uint32_t target, uint32_t n, uint32_t ctrl) {
    DMA(0) = source;
    DMA(4) = target;
    DMA(8) = n;
    DMA(0x404) = 1;
    DMA(0x40c) = 1;
    listen(ON_DMA);
    uint32_t old = io_irq_off(), took = until(ON_DMA, 0x5000000c, ctrl | ALWAYS | 1);
    DMA(0x40c) = 1;
    deaf(ON_DMA);
    io_irq_restore(old);
    return took;
}

static void dma(void) {
    uint32_t a = (uint32_t)from, b = (uint32_t)to;
    const struct {
        const char *name;
        uint32_t source, target, n, ctrl;
    } ways[] = {
        {"1_word", a, b, 1, SIZE_4 | BOTH_ON},
        {"2_words", a, b, 2, SIZE_4 | BOTH_ON},
        {"3_words", a, b, 3, SIZE_4 | BOTH_ON},
        {"4_words", a, b, 4, SIZE_4 | BOTH_ON},
        {"16_words", a, b, 16, SIZE_4 | BOTH_ON},
        {"64_words", a, b, 64, SIZE_4 | BOTH_ON},
        {"64_words_1_bank_on", a, b + 4, 64, SIZE_4 | BOTH_ON},
        {"64_words_2_banks_on", a, b + 8, 64, SIZE_4 | BOTH_ON},
        {"64_words_3_banks_on", a, b + 12, 64, SIZE_4 | BOTH_ON},
        {"64_halves", a, b, 64, SIZE_2 | BOTH_ON},
        {"64_bytes", a, b, 64, SIZE_1 | BOTH_ON},
        {"64_bytes_1_bank_on", a, b + 4, 64, SIZE_1 | BOTH_ON},
        {"64_bytes_2_banks_on", a, b + 8, 64, SIZE_1 | BOTH_ON},
        {"64_within_a_bank", SRAM_4, SRAM_4B, 64, SIZE_4 | BOTH_ON},
        {"64_into_sram_4", a, SRAM_4, 64, SIZE_4 | BOTH_ON},
        {"64_from_sram_4", SRAM_4, b, 64, SIZE_4 | BOTH_ON},
        {"1_to_apb", a, SCRATCH, 1, SIZE_4 | READS_ON},
        {"2_to_apb", a, SCRATCH, 2, SIZE_4 | READS_ON},
        {"16_to_apb", a, SCRATCH, 16, SIZE_4 | READS_ON},
        {"1_from_apb", SCRATCH, b, 1, SIZE_4 | WRITES_ON},
        {"2_from_apb", SCRATCH, b, 2, SIZE_4 | WRITES_ON},
        {"16_from_apb", SCRATCH, b, 16, SIZE_4 | WRITES_ON},
        {"16_apb_to_apb", SCRATCH, SCRATCH + 4, 16, SIZE_4},
        {"16_to_usb", a, 0x50100000, 16, SIZE_4 | BOTH_ON},
        {"16_from_usb", 0x50100000, b, 16, SIZE_4 | BOTH_ON},
    };
    fresh(2);
    for (uint32_t i = 0; i < COUNT(ways); i++)
        say2("dma_asleep_", ways[i].name, copied(ways[i].source, ways[i].target, ways[i].n, ways[i].ctrl));
    /* Two channels together: when the second is through */
    for (uint32_t n = 0; n < 2; n++) {
        DMA(0x40 * n) = a;
        DMA(0x40 * n + 4) = b;
        DMA(0x40 * n + 8) = 32;
        DMA(0x40 * n + 0x10) = SIZE_4 | BOTH_ON | ALWAYS | n << 11 | 1;
    }
    DMA(0x404) = 2;
    DMA(0x40c) = 3;
    listen(ON_DMA);
    uint32_t old = io_irq_off(), took = until(ON_DMA, 0x50000430, 3);
    deaf(ON_DMA);
    io_irq_restore(old);
    say("dma_asleep_two_of_32", took);
    fresh(2);
}

/* --------------------------------------------------------------- PIO, PWM */

static void pio(void) {
    /* irq 0; here: jmp here. And one instruction that waits for 32 cycles before it. */
    static const uint16_t programs[2][3] = {{0xc000, 0x0001, 0}, {0xbf42, 0xc000, 0x0002}};
    static const struct {
        const char *name;
        uint32_t divider_256;
    } ways[] = {{"1", 256},  {"1_5", 384}, {"2", 512},     {"2_5", 640},      {"3", 768},    {"3_00390625", 769},
                {"4", 1024}, {"10", 2560}, {"100", 25600}, {"100_25", 25664}, {"255", 65280}};
    for (uint32_t i = 0; i < COUNT(ways); i++)
        for (uint32_t late = 0; late < 2; late++) {
            fresh(RESET_PIO0);
            for (uint32_t k = 0; k < 3; k++)
                REG(0x50200048 + 4 * k) = programs[late][k];
            REG(0x502000c8) = ways[i].divider_256 << 8;
            REG(0x5020012c) = BIT(8);
            listen(ON_PIO);
            uint32_t old = io_irq_off(), took = until(ON_PIO, 0x50200000, BIT(8) | 1);
            fresh(RESET_PIO0);
            deaf(ON_PIO);
            io_irq_restore(old);
            say3("pio_", late ? "33rd_by_" : "first_by_", ways[i].name, took);
        }
}

static void pwm(void) {
    static const struct {
        const char *name;
        uint32_t csr, divider_16, top;
    } ways[] = {{"top_0", 1, 16, 0},          {"top_99", 1, 16, 99},          {"top_999", 1, 16, 999},
                {"top_99_by_2_5", 1, 40, 99}, {"top_99_by_100", 1, 1600, 99}, {"up_and_down_99", 3, 16, 99}};
    for (uint32_t i = 0; i < COUNT(ways); i++) {
        fresh(RESET_PWM);
        REG(PWM_SLICE(7) + 4) = ways[i].divider_16;
        REG(PWM_SLICE(7) + 16) = ways[i].top;
        REG(PWM_INTR + 4) = BIT(7);
        listen(ON_PWM);
        uint32_t old = io_irq_off(), took = until(ON_PWM, PWM_SLICE(7), ways[i].csr);
        fresh(RESET_PWM);
        deaf(ON_PWM);
        io_irq_restore(old);
        say2("pwm_first_wrap_", ways[i].name, took);
    }
}

/* ----------------------------------------------------------------- UART, SPI */

enum { DR = 0, IMSC = 0x38, RIS = 0x3c, ICR = 0x44, RXIM = 1 << 4, RTIM = 1 << 6 };

static void uart_at(uint32_t divider_64, bool fifo) {
    fresh(RESET_UART0);
    REG(UART0 + 0x24) = divider_64 >> 6;
    REG(UART0 + 0x28) = divider_64 & 63;
    REG(UART0 + 0x2c) = 3 << 5 | (fifo ? 1 << 4 : 0);
    REG(UART0 + 0x30) = BIT(9) | BIT(8) | BIT(7) | 1; /* hears itself */
    hal_delay_us(200);
}

static void uart(const char *rate, uint32_t divider_64) {
    static const char group[] = "uart_exact_";
    for (uint32_t alone = 0; alone < 2; alone++) {
        uart_at(divider_64, alone);
        REG(UART0 + IMSC) = alone ? RTIM : RXIM;
        listen(ON_UART);
        uint32_t old = io_irq_off(), took = until(ON_UART, UART0 + DR, 0x55);
        REG(UART0 + IMSC) = 0;
        deaf(ON_UART);
        io_irq_restore(old);
        say3(group, rate, alone ? "_timeout" : "_heard", took);
        if (alone)
            say3(group, rate, "_timeout_after_mask_0", REG(UART0 + RIS));
    }
    /* Is what the mask held back there at once when it is let through? 1 ms is more than 32 bits of either rate. */
    uart_at(divider_64, true);
    REG(UART0 + DR) = 0x55;
    hal_delay_us(1000);
    say3(group, rate, "_status_unmasked", REG(UART0 + RIS));
    uint32_t began = now();
    REG(UART0 + IMSC) = RTIM;
    UNTIL("uart timeout behind its mask", REG(UART0 + RIS) & RTIM)
    say3(group, rate, "_timeout_when_let", between(began, now()));
    fresh(RESET_UART0);
}

static void spi(void) {
    static const struct {
        const char *name;
        uint32_t cr0, divider;
    } ways[] = {{"8bit", 7, 2}, {"mode3_8bit", 0xc7, 2}, {"16bit", 15, 2},
                {"4bit", 3, 2}, {"8bit_by_8", 0x307, 2}, {"8bit_by_10", 7, 10}};
    enum { RT = 2, RX = 4, CR1 = 4, SSPIMSC = 0x14, SSPRIS = 0x18 };
    for (uint32_t i = 0; i < COUNT(ways); i++) {
        fresh(RESET_SPI0);
        REG(SPI0 + 16) = ways[i].divider;
        REG(SPI0) = ways[i].cr0;
        REG(SPI0 + CR1) = BIT(0);
        REG(SPI0 + SSPIMSC) = RX; /* four of them, which wait until it is switched on. It hears itself. */
        listen(ON_SPI);
        uint32_t old = io_irq_off();
        for (uint32_t k = 0; k < 4; k++)
            REG(SPI0 + 8) = k;
        uint32_t took = until(ON_SPI, SPI0 + CR1, BIT(1) | BIT(0));
        REG(SPI0 + SSPIMSC) = 0;
        deaf(ON_SPI);
        io_irq_restore(old);
        say2("spi_4th_heard_", ways[i].name, took);
        for (uint32_t k = 0; k < 4; k++)
            (void)REG(SPI0 + 8);
        /* One alone: first with the mask shut, then open */
        REG(SPI0 + SSPIMSC) = 0;
        REG(SPI0 + 8) = 1;
        hal_delay_us(200);
        uint32_t status = REG(SPI0 + SSPRIS);
        (void)REG(SPI0 + 8);
        REG(SPI0 + 0x20) = 3;
        REG(SPI0 + SSPIMSC) = RT;
        listen(ON_SPI);
        old = io_irq_off();
        took = until(ON_SPI, SPI0 + 8, 1);
        REG(SPI0 + SSPIMSC) = 0;
        deaf(ON_SPI);
        io_irq_restore(old);
        say2("spi_status_unmasked_", ways[i].name, status);
        say2("spi_timeout_", ways[i].name, took);
    }
    fresh(RESET_SPI0);
}

/* ------------------------------------------------------------ converter, I2C */

static void converter(void) {
    for (uint32_t n = 1; n <= 4; n++) {
        fresh(RESET_ADC);
        REG(ADC_CS) = 4u << 12 | BIT(1) | BIT(0);
        hal_delay_us(1000);
        REG(ADC_CS + 8) = n << 24 | 1; /* the level of the FIFO that interrupts */
        REG(ADC_CS + 0x18) = 1;
        listen(ON_ADC);
        uint32_t old = io_irq_off(), took = until(ON_ADC, ADC_CS, 4u << 12 | BIT(n == 1 ? 2 : 3) | BIT(1) | BIT(0));
        fresh(RESET_ADC);
        deaf(ON_ADC);
        io_irq_restore(old);
        static const char *const names[] = {"1", "2", "3", "4"};
        say2("conversions_exact_", names[n - 1], took);
    }
}

/* As in blocks.c: nobody answers, and no pin moves. */
static void i2c(void) {
    enum { I2C = 0x40048000, HIGH_AND_SILENT = 3 << 16 | 2 << 12 | 3, NOTHING = 31 };
    static const struct {
        const char *name;
        uint32_t high, low, spikes;
    } ways[] = {{"500_750_46", 500, 750, 46},
                {"125_188_11", 125, 188, 11},
                {"125_188_1", 125, 188, 1},
                {"200_188_11", 200, 188, 11},
                {"125_300_11", 125, 300, 11}};
    REG(IO_CTRL(18)) = HIGH_AND_SILENT;
    REG(IO_CTRL(19)) = HIGH_AND_SILENT;
    for (uint32_t i = 0; i < COUNT(ways); i++) {
        fresh(4);
        REG(I2C) = BIT(6) | BIT(5) | 2 << 1 | 1;
        REG(I2C + 0x04) = 0x42;
        REG(I2C + 0x1c) = ways[i].high;
        REG(I2C + 0x20) = ways[i].low;
        REG(I2C + 0xa0) = ways[i].spikes;
        REG(I2C + 0x30) = BIT(6);
        REG(I2C + 0x6c) = 1;
        hal_delay_us(100);
        listen(ON_I2C);
        uint32_t old = io_irq_off(), took = until(ON_I2C, I2C + 0x10, 1u << 9 | 0x55);
        fresh(4);
        deaf(ON_I2C);
        io_irq_restore(old);
        say2("i2c_exact_", ways[i].name, took);
    }
    REG(IO_CTRL(18)) = NOTHING;
    REG(IO_CTRL(19)) = NOTHING;
    fresh(4);
}

/* --------------------------------------------------------------- ROM, PLL */

__attribute__((noinline)) static uint32_t comes_back(uint32_t a, uint32_t b, uint32_t c, uint32_t d) {
    __asm__ volatile("" : : "r"(a), "r"(b), "r"(c), "r"(d));
    return a;
}
static uint32_t cycles_of(io_rom_function f, uint32_t a, uint32_t b, uint32_t c) {
    uint32_t old = io_irq_off(), began = now();
    io_rom_call(f, a, b, c, 0);
    uint32_t took = between(began, now());
    io_irq_restore(old);
    return took;
}

static void rom_functions(void) {
    static const struct {
        const char *code, *name;
        uint32_t a;
    } bits[] = {{"P3", "popcount", 0x00f0000f},
                {"R3", "reverse", 0x00f0000f},
                {"L3", "clz", 0x00f0000f},
                {"T3", "ctz", 0x00f00000},
                {"L3", "clz_0", 0},
                {"T3", "ctz_0", 0}};
    say("rom_nothing", cycles_of(comes_back, 0, 0, 0));
    for (uint32_t i = 0; i < COUNT(bits); i++)
        say2("rom_", bits[i].name, cycles_of(io_rom_find(bits[i].code), bits[i].a, 0, 0));
    static const struct {
        const char *name;
        uint32_t n;
    } sizes[] = {{"0", 0}, {"1", 1}, {"4", 4}, {"16", 16}, {"64", 64}, {"256", 256}};
    for (uint32_t i = 0; i < COUNT(sizes); i++) {
        say2("rom_memset_", sizes[i].name, cycles_of(io_rom_find("MS"), (uint32_t)to, 0, sizes[i].n));
        say2("rom_memcpy_", sizes[i].name, cycles_of(io_rom_find("MC"), (uint32_t)to, (uint32_t)from, sizes[i].n));
        say2("rom_memset4_", sizes[i].name, cycles_of(io_rom_find("S4"), (uint32_t)to, 0, sizes[i].n & ~3u));
        say2("rom_memcpy4_", sizes[i].name,
             cycles_of(io_rom_find("C4"), (uint32_t)to, (uint32_t)from, sizes[i].n & ~3u));
    }
}

/* The PLL of USB, which nobody needs yet, off and on again with what it had */
static void pll_locks(void) {
    uint32_t took[8];
    for (uint32_t i = 0; i < COUNT(took); i++) {
        SET(PLL_USB + 4) = BIT(5) | BIT(0);
        hal_delay_us(50);
        uint32_t began = now();
        CLEAR(PLL_USB + 4) = BIT(5) | BIT(0);
        UNTIL("pll", REG(PLL_USB) >> 31)
        took[i] = between(began, now());
    }
    say_range("pll_locks_after", took, COUNT(took));
}

/* -------------------------------------------------------------------- flash */

/* The time of one load */
__attribute__((noinline)) static uint32_t one(uint32_t at) {
    uint32_t first, second, word;
    __asm__ volatile("ldr %0, [%3]\n ldr %2, [%4]\n ldr %1, [%3]"
                     : "=&l"(first), "=&l"(second), "=&l"(word)
                     : "l"(SYST_CVR), "l"(at));
    return between(first, second);
}

/* SSI as it stands, but for its clock and the way to ask. boot2.c has the numbers of the second way. */
static void ssi(uint32_t divider, bool two_wires) {
    REG(0x18000008) = 0;
    REG(0x18000014) = divider;
    if (two_wires) {
        REG(0x180000f0) = 1;
        REG(0x18000000) = 0x003f0300;
        REG(0x18000004) = 0;
        REG(0x180000f4) = 0xbb002219;
    }
    REG(0x18000008) = 1;
}
static void rom(const char *code) {
    io_rom_call(io_rom_find(code), 0, 0, 0, 0);
}
static void ready(void) {
    rom("IF");
    rom("EX");
    rom("FC");
    rom("CX");
}

/* What is there is somebody's own: only times are told, and whether two ways read the same. Nothing is written. */
static void flash(void) {
    enum { CACHED = 0x10000000, BARE = 0x13000000, N = 16 };
    static uint32_t words[N];
    static const struct {
        const char *name;
        uint32_t divider;
        bool two_wires;
    } ways[] = {{"by_4", 4, false},   {"by_6", 6, false},          {"by_8", 8, false},         {"by_12", 12, false},
                {"by_20", 20, false}, {"two_wires_by_2", 2, true}, {"two_wires_by_4", 4, true}};
    ready();
    for (uint32_t i = 0; i < N; i++)
        words[i] = REG(BARE + 4 * i);
    for (uint32_t i = 0; i < COUNT(ways); i++) {
        ready();
        ssi(ways[i].divider, ways[i].two_wires);
        uint32_t wrong = 0, took[N];
        for (uint32_t k = 0; k < N; k++)
            wrong += REG(BARE + 4 * k) != words[k];
        for (uint32_t k = 0; k < N; k++)
            took[k] = one(BARE + 4 * k);
        say3("xip_word_", ways[i].name, "_wrong", wrong);
        say3("xip_word_", ways[i].name, "_first", took[0]);
        say3("xip_word_", ways[i].name, "", took[1]);
        say3("xip_word_", ways[i].name, "_later", took[N - 1]);
        uint32_t line = one(CACHED + 0x800), half = one(CACHED + 0x804), again = one(CACHED + 0x800);
        say3("xip_word_", ways[i].name, "_cached", line);
        say3("xip_word_", ways[i].name, "_other_half", half);
        say3("xip_word_", ways[i].name, "_again", again);
    }
    /* The other three windows, DS 2.6.3: which of them looks into the cache, and which leaves something there */
    static const struct {
        const char *name;
        uint32_t offsets[4]; /* by 16 MiB, from the first */
    } orders[] = {{"0000", {0, 0, 0, 0}}, {"1101", {1, 1, 0, 1}}, {"2202", {2, 2, 0, 2}}, {"3303", {3, 3, 0, 3}},
                  {"1001", {1, 0, 0, 1}}, {"2002", {2, 0, 0, 2}}, {"0123", {0, 1, 2, 3}}};
    for (uint32_t i = 0; i < COUNT(orders); i++) {
        ready();
        uint32_t slow = 0;
        for (uint32_t k = 0; k < 4; k++)
            slow |= (uint32_t)(one(CACHED + (orders[i].offsets[k] << 24) + 0x1000) > 30) << k;
        say2("xip_missed_in_windows_", orders[i].name, slow);
    }
    /* Which of 32 loads miss, bit 0 the first, when two, three and four lines of a set take turns */
    static const char *const turns_of[] = {"2", "3", "4"};
    for (uint32_t lines = 2; lines <= 4; lines++) {
        ready();
        uint32_t slow = 0;
        for (uint32_t k = 0; k < 32; k++)
            slow |= (uint32_t)(one(CACHED + 0x4000 + k % lines * 0x2000) > 30) << k;
        say2("xip_missed_in_turns_of_", turns_of[lines - 2], slow);
    }
    ready();
}

void ask_exactly(void) {
    dog();
    dog_wakes();
    dma();
    pio();
    pwm();
    uart("1m", 500);
    uart("115200", 4340);
    spi();
    converter();
    i2c();
    rom_functions();
    pll_locks();
    flash();
}
