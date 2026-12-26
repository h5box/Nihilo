/* blocks.c - the units of the RP2040, each heard by the chip itself: no pin is driven. DS is the datasheet. */
#include "truth.h"

static void fresh(uint32_t reset) {
    REG(RESETS_RESET + 0x2000) = BIT(reset);
    REG(RESETS_RESET + 0x3000) = BIT(reset);
    UNTIL("reset", REG(RESETS_DONE) & BIT(reset))
}

/* -------------------------------------------------------------- oscillators */

/* The counter of frequencies, DS 2.15.6.2: 32 is 1 kHz. */
static uint32_t counted(uint32_t source) {
    enum { REF_KHZ = 0x40008080, MIN = 0x40008084, MAX = 0x40008088, INTERVAL = 0x40008090, SRC = 0x40008094 };
    enum { STATUS = 0x40008098, RESULT = 0x4000809c };
    UNTIL("frequency counter", !(REG(STATUS) & BIT(8)))
    REG(REF_KHZ) = 12000;
    REG(MIN) = 0;
    REG(MAX) = 0x1ffffff;
    REG(INTERVAL) = 12; /* 4 ms, to 0.25 kHz */
    REG(SRC) = source;
    UNTIL("frequency counter", REG(STATUS) & BIT(4))
    uint32_t khz_32 = REG(RESULT);
    REG(SRC) = 0;
    return khz_32;
}

void ask_clocks(void) {
    static const struct {
        const char *name;
        uint32_t source;
    } all[] = {{"pll_sys", 1}, {"pll_usb", 2},   {"xosc", 5},    {"clk_ref", 8},
               {"clk_sys", 9}, {"clk_peri", 10}, {"clk_adc", 12}};
    for (uint32_t i = 0; i < COUNT(all); i++)
        say2("khz_32_", all[i].name, counted(all[i].source));
    uint32_t ring[16];
    for (uint32_t i = 0; i < COUNT(ring); i++)
        ring[i] = counted(3);
    say_range("khz_32_rosc", ring, COUNT(ring));
    say("rosc_div", REG(0x40060010));
    say("regulator", REG(0x40064000));
}

/* ---------------------------------------------------------------- converter */

void ask_converter(void) {
    enum { CS = 0x4004c000, RESULT = 0x4004c004, FCS = 0x4004c008, FIFO = 0x4004c00c, READY = 1 << 8, N = 512 };
    static uint32_t values[N];
    fresh(RESET_ADC);
    REG(CS) = BIT(0);
    UNTIL("converter", REG(CS) & READY)
    REG(CS) = 4u << 12 | BIT(1) | BIT(0); /* the temperature */
    hal_delay_us(1000);
    uint32_t began = now();
    REG(CS) = 4u << 12 | BIT(2) | BIT(1) | BIT(0);
    UNTIL("converter", REG(CS) & READY)
    say("conversion", between(began, now()));
    uint32_t sum = 0, squares = 0;
    for (uint32_t i = 0; i < N; i++) {
        REG(CS) = 4u << 12 | BIT(2) | BIT(1) | BIT(0);
        UNTIL("converter", REG(CS) & READY)
        values[i] = REG(RESULT) & 0xfff;
        sum += values[i];
    }
    uint32_t mean = sum / N;
    for (uint32_t i = 0; i < N; i++) {
        int32_t off = (int32_t)(values[i] - mean);
        squares += (uint32_t)(off * off);
    }
    int32_t rest = (int32_t)(sum - mean * N);
    say_range("temperature", values, N);
    say("temperature_mean_milli", sum * 125 / 64); /* 1000 / 512 */
    say("temperature_variance_milli", (squares * 1000 - (uint32_t)(rest * rest) * 1000 / N) / N);
    /* 100 one after the other, through its FIFO */
    REG(FCS) = BIT(0);
    REG(CS) = 4u << 12 | BIT(1) | BIT(0) | BIT(3);
    began = now();
    for (uint32_t i = 0; i < 100; i++) {
        UNTIL("converter fifo", !(REG(FCS) & BIT(8)))
        (void)REG(FIFO);
    }
    say("conversions_100", between(began, now()));
    REG(CS) = 0;
    fresh(RESET_ADC);
}

/* --------------------------------------------------------------------- UART */

#define UARTDR REG(UART0)
#define UARTFR REG(UART0 + 0x18)
enum { RXFE = 1 << 4 };

static void uart_at(uint32_t divider_64) {
    REG(UART0 + 0x30) = 0;
    REG(UART0 + 0x24) = divider_64 >> 6;
    REG(UART0 + 0x28) = divider_64 & 63;
    REG(UART0 + 0x2c) = 0x70; /* 8N1, FIFO */
    REG(UART0 + 0x44) = 0x7ff;
    REG(UART0 + 0x30) = BIT(9) | BIT(8) | BIT(7) | 1; /* hears itself */
}

static void uart_byte(const char *name, uint32_t divider_64) {
    uart_at(divider_64);
    hal_delay_us(200);
    uint32_t began = now();
    UARTDR = 0x55;
    UNTIL("uart", !(UARTFR & RXFE))
    uint32_t heard = now();
    UNTIL("uart", !(UARTFR & UART_BUSY))
    uint32_t idle = now();
    UNTIL("uart timeout", REG(UART0 + 0x3c) & BIT(6))
    uint32_t alone = now();
    say2(name, "_right", (UARTDR & 0xfff) == 0x55);
    say2(name, "_heard", between(began, heard));
    say2(name, "_idle", between(began, idle));
    say2(name, "_timeout", between(heard, alone));
}

void ask_uart(void) {
    fresh(RESET_UART0);
    uart_byte("uart_1m", 500); /* 125 MHz / 16 / (500 / 64) */
    uart_byte("uart_115200", 4340);
    uart_at(500);
    hal_delay_us(200);
    uint32_t old = io_irq_off(), began = now(), wrong = 0;
    for (uint32_t i = 0; i < 32; i++)
        UARTDR = i;
    for (uint32_t i = 0; i < 32; i++) {
        UNTIL("uart", !(UARTFR & RXFE))
        wrong += (UARTDR & 0xfff) != i;
    }
    uint32_t took = between(began, now());
    io_irq_restore(old);
    say("uart_1m_32_bytes", took);
    say("uart_1m_wrong", wrong);
    fresh(RESET_UART0);
}

/* ---------------------------------------------------------------------- SPI */

void ask_spi(void) {
    enum { CR0 = SPI0, CR1 = SPI0 + 4, DR = SPI0 + 8, SR = SPI0 + 12, CPSR = SPI0 + 16, RNE = 4, BSY = 16 };
    static const struct {
        const char *name;
        uint32_t cr0, divider;
    } ways[] = {{"mode0_8bit", 7, 2},          {"mode3_8bit", 0xc7, 2},     {"mode0_16bit", 15, 2},
                {"mode0_8bit_by_8", 0x307, 2}, {"mode0_8bit_by_10", 7, 10}, {"mode0_4bit", 3, 2}};
    fresh(RESET_SPI0);
    for (uint32_t i = 0; i < COUNT(ways); i++) {
        uint32_t mask = (2u << (ways[i].cr0 & 15)) - 1, wrong = 0;
        REG(CR1) = 0;
        REG(CPSR) = ways[i].divider;
        REG(CR0) = ways[i].cr0;
        REG(CR1) = BIT(1) | BIT(0); /* hears itself */
        uint32_t old = io_irq_off(), began = now();
        REG(DR) = 0xa5a5 & mask;
        UNTIL("spi", REG(SR) & RNE)
        uint32_t heard = now();
        UNTIL("spi", !(REG(SR) & BSY))
        uint32_t idle = now();
        (void)REG(DR);
        uint32_t again = now();
        for (uint32_t k = 0; k < 8; k++)
            REG(DR) = (0x1234 * (k + 1)) & mask;
        UNTIL("spi", !(REG(SR) & BSY))
        uint32_t eight = between(again, now());
        io_irq_restore(old);
        for (uint32_t k = 0; k < 8; k++)
            wrong += REG(DR) != ((0x1234 * (k + 1)) & mask);
        say2("spi_heard_", ways[i].name, between(began, heard));
        say2("spi_idle_", ways[i].name, between(began, idle));
        say2("spi_8_", ways[i].name, eight);
        say2("spi_wrong_", ways[i].name, wrong);
    }
    fresh(RESET_SPI0);
}

/* ---------------------------------------------------------------------- I2C */

/* GPIO18 and GPIO19 are given to I2C1 with their outputs switched off and what they hear held high (DS 2.19.6.1, OEOVER
 * and INOVER): the unit finds a bus that is free and on which nobody answers, and no pin moves. */
void ask_i2c(void) {
    enum { I2C = 0x40048000, HIGH_AND_SILENT = 3 << 16 | 2 << 12 | 3, NOTHING = 31, ABRT = 1 << 6 };
    static const struct {
        const char *name;
        uint32_t speed, high, low, spikes;
    } ways[] = {{"100k", 1, 500, 750, 46}, {"400k", 2, 125, 188, 11}};
    REG(IO_CTRL(18)) = HIGH_AND_SILENT;
    REG(IO_CTRL(19)) = HIGH_AND_SILENT;
    for (uint32_t i = 0; i < COUNT(ways); i++) {
        fresh(4);
        REG(I2C + 0x6c) = 0;
        REG(I2C + 0x00) = BIT(6) | BIT(5) | ways[i].speed << 1 | 1;
        REG(I2C + 0x04) = 0x42;
        REG(I2C + (ways[i].speed == 1 ? 0x14 : 0x1c)) = ways[i].high;
        REG(I2C + (ways[i].speed == 1 ? 0x18 : 0x20)) = ways[i].low;
        REG(I2C + 0xa0) = ways[i].spikes;
        REG(I2C + 0x7c) = 38;
        REG(I2C + 0x6c) = 1;
        uint32_t began = now();
        REG(I2C + 0x10) = 1u << 9 | 0x55; /* a byte, and STOP */
        while (!(REG(I2C + 0x34) & ABRT) && between(began, now()) < 1250000) {
        }
        uint32_t gone = now();
        bool given_up = REG(I2C + 0x34) & ABRT;
        while (REG(I2C + 0x70) & 0x21 && between(began, now()) < 2500000) {
        }
        uint32_t idle = now();
        say2("i2c_given_up_", ways[i].name, given_up);
        say2("i2c_reason_", ways[i].name, REG(I2C + 0x80) & 0x1ffff);
        say2("i2c_abort_", ways[i].name, between(began, gone));
        say2("i2c_idle_", ways[i].name, between(began, idle));
    }
    REG(IO_CTRL(18)) = NOTHING;
    REG(IO_CTRL(19)) = NOTHING;
    fresh(4);
}

/* ---------------------------------------------------------------------- PWM */

void ask_pwm(void) {
    static const struct {
        const char *name;
        uint32_t csr, divider_16, top;
    } ways[] = {{"plain", 1, 16, 999},
                {"by_1_5", 1, 24, 999},
                {"by_3_0625", 1, 49, 999},
                {"up_and_down", 3, 16, 999},
                {"top_0_by_250", 1, 4000, 0}};
    const uint32_t slice = PWM_SLICE(7);
    for (uint32_t i = 0; i < COUNT(ways); i++) {
        fresh(RESET_PWM);
        REG(slice + 4) = ways[i].divider_16;
        REG(slice + 12) = 0;
        REG(slice + 16) = ways[i].top;
        REG(slice + 8) = 0xffff; /* so that the first period, which may still have another top, is one step long */
        uint32_t old = io_irq_off();
        REG(slice) = ways[i].csr;
        uint32_t began = 0;
        for (uint32_t k = 0; k <= 64; k++) {
            UNTIL("pwm", REG(PWM_INTR) & BIT(7))
            if (!k)
                began = now();
            REG(PWM_INTR) = BIT(7);
        }
        uint32_t took = between(began, now());
        io_irq_restore(old);
        say2("pwm_64_periods_", ways[i].name, took);
    }
    /* Does the first period already have the top that was written before the start? */
    fresh(RESET_PWM);
    REG(slice + 4) = 16;
    REG(slice + 16) = 999;
    uint32_t started = now();
    REG(slice) = 1;
    UNTIL("pwm", REG(PWM_INTR) & BIT(7))
    say("pwm_first_period_top_999", between(started, now()));
    /* From the write that starts it to the first count that can be read, and how far it is 100 readings later */
    fresh(RESET_PWM);
    REG(slice + 4) = 16;
    REG(slice + 16) = 0xffff;
    REG(slice) = 1;
    uint32_t first = REG(slice + 8), second = REG(slice + 8);
    say("pwm_first_count", first);
    say("pwm_between_two_reads", second - first);
    fresh(RESET_PWM);
}

/* ---------------------------------------------------------------------- PIO */

#define PIO0 0x50200000u
#define PIO_CTRL REG(PIO0)
#define PIO_FSTAT REG(PIO0 + 0x04)
#define PIO_TXF REG(PIO0 + 0x10)
#define PIO_RXF REG(PIO0 + 0x20)
#define PIO_IRQ REG(PIO0 + 0x30)
#define PIO_CLKDIV REG(PIO0 + 0xc8)
#define PIO_EXECCTRL REG(PIO0 + 0xcc)
#define PIO_SHIFTCTRL REG(PIO0 + 0xd0)
#define PIO_INSTR REG(PIO0 + 0xd8)
enum { RXEMPTY = 1 << 8 };

/* Loads a program for the first state machine and lets it stand in front of it. No instruction of these moves a pin. */
static void pio_load(const uint16_t *program, uint32_t n, uint32_t divider_256, uint32_t shift) {
    fresh(RESET_PIO0);
    for (uint32_t i = 0; i < n; i++)
        REG(PIO0 + 0x48 + 4 * i) = program[i];
    PIO_CLKDIV = divider_256 << 8;
    PIO_EXECCTRL = (n - 1) << 12;
    PIO_SHIFTCTRL = shift;
    PIO_CTRL = BIT(8) | BIT(4);
    PIO_INSTR = 0; /* jmp 0 */
}

void ask_pio(void) {
    /* set x, 31; again: jmp x-- again [31]; irq 0; here: jmp here. That is 1 + 32 x 32 + 1 cycles. */
    static const uint16_t counts[] = {0xe03f, 0x1f41, 0xc000, 0x0003};
    static const struct {
        const char *name;
        uint32_t divider_256;
    } ways[] = {{"1", 256}, {"2", 512}, {"2_5", 640}, {"3_00390625", 769}, {"100_25", 25664}};
    for (uint32_t i = 0; i < COUNT(ways); i++) {
        pio_load(counts, COUNT(counts), ways[i].divider_256, 0xc0000);
        uint32_t old = io_irq_off(), began = now();
        PIO_CTRL = BIT(8) | 1;
        UNTIL("pio", PIO_IRQ & 1)
        uint32_t took = between(began, now());
        io_irq_restore(old);
        say2("pio_1026_by_", ways[i].name, took);
    }
    /* pull; mov isr, osr; push */
    static const uint16_t echoes[] = {0x80a0, 0xa0c7, 0x8020};
    pio_load(echoes, COUNT(echoes), 256, 0xc0000);
    PIO_CTRL = 1;
    uint32_t old = io_irq_off(), began = now();
    PIO_TXF = 0x12345678;
    UNTIL("pio", !(PIO_FSTAT & RXEMPTY))
    uint32_t took = between(began, now());
    io_irq_restore(old);
    say("pio_echo", took);
    say("pio_echo_right", PIO_RXF == 0x12345678);
    fresh(RESET_PIO0);
}

/* ---------------------------------------------------------------------- DMA */

#define DMA_READ(n) REG(0x50000000u + 0x40 * (n))
#define DMA_WRITE(n) REG(0x50000004u + 0x40 * (n))
#define DMA_COUNT(n) REG(0x50000008u + 0x40 * (n))
#define DMA_CTRL(n) REG(0x5000000cu + 0x40 * (n))      /* and begins */
#define DMA_CTRL_ONLY(n) REG(0x50000010u + 0x40 * (n)) /* does not: AL1_CTRL */
enum { EN = 1, BYTES = 0, WORDS = 2 << 2, READS_ON = 1 << 4, WRITES_ON = 1 << 5, BUSY = 1 << 24, SNIFFS = 1 << 23 };
enum { ALWAYS = 0x3f << 15, TIMER_0 = 0x3b << 15 };
#define CHAIN(n) ((uint32_t)(n) << 11) /* its own number: none */

static uint32_t from[256], to[260];

static uint32_t copied(uint32_t source, uint32_t target, uint32_t n, uint32_t ctrl) {
    DMA_READ(0) = source;
    DMA_WRITE(0) = target;
    DMA_COUNT(0) = n;
    uint32_t old = io_irq_off(), began = now();
    DMA_CTRL(0) = ctrl | CHAIN(0) | EN;
    UNTIL("dma", !(DMA_CTRL(0) & BUSY))
    uint32_t took = between(began, now());
    io_irq_restore(old);
    return took;
}

void ask_dma(void) {
    enum { DMA_RESET = 2, BOTH = WORDS | READS_ON | WRITES_ON | ALWAYS };
    fresh(DMA_RESET);
    for (uint32_t i = 0; i < COUNT(from); i++) {
        from[i] = i * 0x9e3779b9;
        to[i] = 0;
    }
    uint32_t a = (uint32_t)from, b = (uint32_t)to;
    b += (a - b) &
         12; /* a word lies in the bank of the word that it is copied from; and four bytes further in the next */
    say("dma_1_word", copied(a, b, 1, BOTH));
    say("dma_16_words", copied(a, b, 16, BOTH));
    say("dma_256_words", copied(a, b, 256, BOTH));
    uint32_t wrong = 0;
    for (uint32_t i = 0; i < 256; i++)
        wrong += REG(b + 4 * i) != from[i];
    say("dma_wrong", wrong);
    say("dma_255_words_next_bank", copied(a, b + 4, 255, BOTH));
    say("dma_256_bytes", copied(a, b, 256, BYTES | READS_ON | WRITES_ON | ALWAYS));
    say("dma_256_to_apb", copied(a, 0x4005800c, 256, WORDS | READS_ON | ALWAYS));
    say("dma_256_from_apb", copied(0x4005800c, b, 256, WORDS | WRITES_ON | ALWAYS));
    REG(0x50000420) = 1u << 16 | 50;
    say("dma_64_each_50", copied(a, b, 64, WORDS | READS_ON | WRITES_ON | TIMER_0));
    /* A second channel that the first one starts */
    DMA_READ(1) = a;
    DMA_WRITE(1) = b;
    DMA_COUNT(1) = 16;
    DMA_CTRL_ONLY(1) = BOTH | CHAIN(1) | EN;
    DMA_READ(0) = a;
    DMA_WRITE(0) = b;
    DMA_COUNT(0) = 16;
    REG(0x50000400) = 3;
    uint32_t old = io_irq_off(), began = now();
    DMA_CTRL(0) = BOTH | CHAIN(1) | EN;
    UNTIL("dma chain", REG(0x50000400) & 2)
    uint32_t took = between(began, now());
    io_irq_restore(old);
    say("dma_16_and_16", took);
    /* The words go through a state machine that only shifts them: out x, 32; in x, 32. */
    static const uint16_t shifts[] = {0x6020, 0x4020};
    pio_load(shifts, COUNT(shifts), 256, BIT(16) | BIT(17) | 0xc0000);
    PIO_CTRL = 1;
    DMA_READ(1) = PIO0 + 0x20;
    DMA_WRITE(1) = b;
    DMA_COUNT(1) = 256;
    old = io_irq_off();
    began = now();
    DMA_CTRL(1) = WORDS | WRITES_ON | 4u << 15 | CHAIN(1) | EN;
    DMA_READ(0) = a;
    DMA_WRITE(0) = PIO0 + 0x10;
    DMA_COUNT(0) = 256;
    DMA_CTRL(0) = WORDS | READS_ON | 0u << 15 | CHAIN(0) | EN;
    UNTIL("dma and pio", !(DMA_CTRL(1) & BUSY))
    took = between(began, now());
    io_irq_restore(old);
    wrong = 0;
    for (uint32_t i = 0; i < 256; i++)
        wrong += REG(b + 4 * i) != from[i];
    say("dma_256_through_pio", took);
    say("dma_through_pio_wrong", wrong);
    /* CRC-32 of "123456789", which is cbf43926 */
    static const char digits[] = "123456789";
    REG(0x50000434) = BIT(11) | BIT(10) | 1u << 5 | 1;
    REG(0x50000438) = 0xffffffff;
    copied((uint32_t)digits, b, 9, BYTES | READS_ON | WRITES_ON | ALWAYS | SNIFFS);
    say("dma_crc_right", REG(0x50000438) == 0xcbf43926);
    fresh(RESET_PIO0);
    fresh(DMA_RESET);
}

/* ----------------------------------------------------------------- watchdog */

/* It resets nothing here: it is stopped 8 s before that. */
void ask_watchdog(void) {
    REG(WATCHDOG_LOAD) = 0xffffff;
    SET(WATCHDOG_CTRL) = BIT(30);
    hal_delay_us(10);
    uint32_t first = REG(WATCHDOG_CTRL) & 0xffffff;
    uint32_t t = REG(TIMER_RAWL);
    while (REG(TIMER_RAWL) - t < 1000) {
    }
    uint32_t second = REG(WATCHDOG_CTRL) & 0xffffff;
    CLEAR(WATCHDOG_CTRL) = BIT(30);
    say("watchdog_counts_in_1000_us", first - second);
}

/* -------------------------------------------------------------------- flash */

/* `n` words, `step` words apart */
__attribute__((noinline)) static uint32_t reads(uint32_t base, uint32_t n, uint32_t step) {
    const volatile uint32_t *at = (const volatile uint32_t *)base;
    uint32_t old = io_irq_off(), began = now();
    for (; n; n--, at += step)
        (void)*at;
    uint32_t took = between(began, now());
    io_irq_restore(old);
    return took;
}

/* What lies in the flash is somebody's own: only how long it takes is told. The ROM's functions connect it and end what
 * the flash was asked before, then it is read with the command 03h; none of these writes or erases. */
void ask_flash(void) {
    enum { CACHED = 0x10000000, BARE = 0x13000000 };
    io_rom("IF", 0, 0, 0, 0);
    io_rom("EX", 0, 0, 0, 0);
    io_rom("FC", 0, 0, 0, 0);
    io_rom("CX", 0, 0, 0, 0);
    say("ssi_baudr", REG(0x18000014));
    say("xip_64_first", reads(CACHED, 64, 1));
    say("xip_64_again", reads(CACHED, 64, 1));
    say("xip_64_each_line_first", reads(CACHED + 0x1000, 64, 2));
    say("xip_64_each_line_again", reads(CACHED + 0x1000, 64, 2));
    say("xip_64_bare", reads(BARE, 64, 1));
    say("xip_64_bare_again", reads(BARE, 64, 1));
    say("xip_64_bare_apart", reads(BARE, 64, 16));
    /* Three lines that share a set of two ways, in turn: a cache that gives up the oldest never has the next. */
    uint32_t old = io_irq_off(), began = now();
    for (uint32_t i = 0; i < 24; i++)
        (void)REG(CACHED + 0x4000 + i % 3 * 0x2000);
    uint32_t took = between(began, now());
    io_irq_restore(old);
    say("xip_3_lines_of_a_set_24", took);
    io_rom("EX", 0, 0, 0, 0);
    io_rom("FC", 0, 0, 0, 0);
    io_rom("CX", 0, 0, 0, 0);
}
