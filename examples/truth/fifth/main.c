/* The fifth round of questions to the chip that it runs on: how soon may somebody answer on a line on which one talks
 * at a time? Sent a letter, it answers with lines `name value`, then `done`. Nothing may be connected to the pins IO4
 * and IO5: they are driven here, and heard by the chip itself. */
#include "board.h"
#include "esp32c3.h"
#include "hal.h"
#include "hal_half.h"
#include "hal_usb.h"

/* Of irq.h, which would bring everything here into RAM */
void hal_unit_on(uint32_t bits);
void hal_pin_output(hal_pin pin, int signal);

__attribute__((always_inline)) static inline uint32_t now(void) {
    uint32_t v;
    __asm__ volatile("csrr %0, 0x7e2" : "=r"(v));
    return v;
}
__attribute__((always_inline)) static inline uint32_t irq_off(void) {
    uint32_t was;
    __asm__ volatile("csrrci %0, mstatus, 8" : "=r"(was) : : "memory");
    return was & 8;
}
__attribute__((always_inline)) static inline void irq_on(uint32_t before) {
    __asm__ volatile("csrs mstatus, %0" : : "r"(before) : "memory");
}

static void number(int32_t value) {
    char text[12];
    int at = sizeof text - 1;
    uint32_t rest = value < 0 ? -(uint32_t)value : (uint32_t)value;
    text[at] = 0;
    do {
        text[--at] = (char)('0' + rest % 10);
        rest /= 10;
    } while (rest);
    if (value < 0)
        text[--at] = '-';
    hal_usb_puts(BOARD_HOST, text + at);
}
static void say(const char *name, int32_t value) {
    hal_usb_puts(BOARD_HOST, name);
    hal_usb_puts(BOARD_HOST, " ");
    number(value);
    hal_usb_puts(BOARD_HOST, "\r\n");
}

static const hal_half ONE = {HAL_IO4, HAL_IO4, HAL_UART0};

/* How long the driver takes for a question, from its call to its return, when nobody disturbs it and when the computer
 * sends as much as it can. What is longer than the shortest is time in which the line is turned round too late. */
static void turning(void) {
    static uint32_t took[1000];
    static const uint8_t ask[8] = {0xff, 0xff, 1, 4, 2, 56, 15, 0xb1};
    hal_half_init(ONE, 1000000, HAL_NO_PIN);
    for (int busy = 0; busy < 2; busy++) {
        uint32_t least = ~0u, most = 0, heard = 0, over[6] = {0};
        static const uint32_t limits[6] = {20, 40, 80, 160, 240, 400}; /* cycles of 12.5 ns */
        /* The second time only while bytes come: "h" is followed by a flood on the real chip. */
        uint32_t from = now();
        while (busy && hal_usb_get(BOARD_HOST) < 0 && now() - from < 80000 * 1500) {
        }
        for (int i = 0; i < 1000; i++) {
            uint32_t at = now();
            hal_half_write(ONE, ask, sizeof ask);
            took[i] = now() - at;
            while (hal_usb_get(BOARD_HOST) >= 0)
                heard++;
            hal_delay_us(20);
        }
        for (int i = 0; i < 1000; i++) {
            least = took[i] < least ? took[i] : least;
            most = took[i] > most ? took[i] : most;
        }
        for (int i = 0; i < 1000; i++)
            for (int k = 0; k < 6; k++)
                over[k] += took[i] - least > limits[k];
        say(busy ? "flooded" : "quiet", (int32_t)heard);
        say(" least_cycles", (int32_t)least);
        say(" most_cycles", (int32_t)most);
        for (int k = 0; k < 6; k++) {
            say(" longer_by", (int32_t)limits[k]);
            say("  of_1000", (int32_t)over[k]);
        }
    }
    hal_pin_mode(HAL_IO4, HAL_IN);
}

/* The sender of the answers: the other unit, on IO5. The listener is the one of ONE, but on IO5. */
static const hal_half SENDS = {HAL_IO5, HAL_IO5, HAL_UART1};
static const hal_half HEARS = {HAL_IO4, HAL_IO5, HAL_UART0};

/* A receiver whose input goes from a constant 1 to a line that has been low for `late` cycles already: does it take the
 * character? */
static uint32_t level_seen; /* of the unit's own input, 4 cycles after the change: bit 15 of UART_STATUS */
HAL_IN_RAM static uint32_t begin_late(uint8_t byte, uint32_t late, int how) {
    uint32_t before = irq_off();
    if (how == 1)
        GPIO_FUNC_IN_SEL(SIGNAL_U0TXD) = IN_SEL_HIGH | SIG_IN_SEL;
    if (how == 2) { /* joined again before the character begins */
        GPIO_FUNC_IN_SEL(SIGNAL_U0TXD) = IN_SEL_HIGH | SIG_IN_SEL;
        uint32_t from = now();
        while (now() - from < 400) {
        }
        GPIO_FUNC_IN_SEL(SIGNAL_U0TXD) = HAL_IO5 | SIG_IN_SEL;
    }
    UART_FIFO(1) = byte;
    uint32_t sent = now();
    while (GPIO_IN >> HAL_IO5 & 1 && now() - sent < 8000) {
    }
    uint32_t low = now();
    while (now() - low < late) {
    }
    GPIO_FUNC_IN_SEL(SIGNAL_U0TXD) = HAL_IO5 | SIG_IN_SEL;
    uint32_t at = now() - low;
    level_seen = UART_STATUS(0) >> 15 & 1;
    irq_on(before);
    return at;
}

static void late(void) {
    static const uint8_t bytes[] = {0xff, 0x55, 0x00, 0xaa, 0x01};
    static const uint32_t rates[] = {1000000, 115200};
    for (int r = 0; r < 2; r++) {
        uint32_t bit = 80000000 / rates[r];
        /* The sender last: to listen to IO5 takes its output away. */
        hal_half_init(HEARS, rates[r], HAL_NO_PIN);
        hal_half_init(SENDS, rates[r], HAL_NO_PIN);
        GPIO_ENABLE_W1TS = BIT(HAL_IO5);
        hal_delay_us(300);
        say("baud", (int32_t)rates[r]);
        say(" at_rest", hal_pin_read(HAL_IO5));
        for (int step = -2; step <= 24; step++) {
            int how = step == -2 ? 0 : step == -1 ? 2 : 1;
            uint32_t late = step < 0 ? 0 : bit * (uint32_t)step / 20;
            int right = 0, wrong = 0, none = 0, last = -1;
            uint32_t at = 0, broken = 0, low = 0;
            for (int i = 0; i < 40; i++) {
                uint8_t byte = bytes[i % 5];
                while (hal_half_get(HEARS) >= 0) {
                }
                UART_INT_CLR(0) = BIT(3);
                at = begin_late(byte, late, how);
                low += !level_seen;
                hal_delay_us(80 + bit / 2);
                int got = hal_half_get(HEARS);
                right += got == byte, wrong += got >= 0 && got != byte, none += got < 0;
                last = got != byte && got >= 0 ? got << 8 | byte : last;
                broken += UART_INT_RAW(0) >> 3 & 1;
            }
            say(how == 1 ? "late_cycles" : how ? "joined_again_before" : "always_joined", (int32_t)at);
            say(" right_of_40", right);
            say(" wrong", wrong);
            say(" none", none);
            say(" frame_errors", (int32_t)broken);
            say(" input_low", (int32_t)low);
            say(" last_wrong", last);
        }
    }
    hal_pin_mode(HAL_IO4, HAL_IN);
    hal_pin_mode(HAL_IO5, HAL_IN);
}

/* An answer that begins so many ticks of 12.5 ns behind the first edge of the question, made by the unit for pulses and
 * put on IO5, while the driver sends its question on IO4 as it always does. The two begin with the same few
 * instructions; when the answer comes is measured with the same instructions and nobody waiting for the end. */
#define TICKS(us) ((uint32_t)((us) * 80))
static void prepare_answer(uint32_t behind) {
    /* High, then 0xff: one bit low, nine high; then 0x55, whose bits change every time; high at rest */
    uint32_t at = 0;
    while (behind > 60000) {
        RMT_RAM(at++) = RMT_HIGH | 30000 | (RMT_HIGH | 30000) << 16;
        behind -= 60000;
    }
    RMT_RAM(at++) = RMT_HIGH | behind / 2 | (RMT_HIGH | (behind - behind / 2)) << 16;
    RMT_RAM(at++) = TICKS(1) | (RMT_HIGH | TICKS(9)) << 16;
    for (int i = 0; i < 5; i++)
        RMT_RAM(at++) = TICKS(1) | (RMT_HIGH | TICKS(1)) << 16;
    RMT_RAM(at) = 0;
    RMT_CH0CONF0 = 1u << 5 /* high at rest */ | IDLE_OUT_EN | 1u << 8 | 4u << 16 | MEM_RD_RST | CONF_UPDATE;
}
static uint32_t stamps[3];
/* hal_half_write() with the times of its first byte, of the end it waits for and of the change back */
HAL_IN_RAM static void ask_both(const uint8_t *ask, size_t n) {
    RMT_CH0CONF0 |= TX_START;
    uint32_t from = now();
    GPIO_FUNC_IN_SEL(SIGNAL_U0TXD) = IN_SEL_HIGH | SIG_IN_SEL;
    UART_INT_CLR(0) = BIT(14);
    for (size_t i = 0; i < n; i++) {
        while ((UART_STATUS(0) >> 16 & 0x3ff) >= 128) {
        }
        UART_INT_CLR(0) = BIT(14);
        if (!i)
            stamps[0] = now() - from;
        UART_FIFO(0) = ask[i];
    }
    while (!(UART_INT_RAW(0) & BIT(14))) {
    }
    stamps[1] = now() - from;
    GPIO_FUNC_IN_SEL(SIGNAL_U0TXD) = HAL_IO5 | SIG_IN_SEL;
    stamps[2] = now() - from;
}
static uint32_t edges[4], first_write;
/* The same start; then the times of the last rise on IO4 and the first fall on IO5 */
HAL_IN_RAM static void watch_both(const uint8_t *ask, size_t n) {
    uint32_t before = irq_off();
    UART_INT_CLR(0) = BIT(14);
    RMT_CH0CONF0 |= TX_START;
    uint32_t from = now(), was = GPIO_IN;
    first_write = now() - from;
    for (size_t i = 0; i < n; i++)
        UART_FIFO(0) = ask[i];
    edges[0] = edges[1] = edges[2] = 0;
    while (now() - from < 80 * 200) {
        uint32_t is = GPIO_IN, t = now() - from;
        if (~was & is & BIT(HAL_IO4))
            edges[0] = t;
        if (was & ~is & BIT(HAL_IO5) && !edges[1])
            edges[1] = t;
        if (was & ~is & BIT(HAL_IO4) && !edges[2])
            edges[2] = t;
        was = is;
    }
    irq_on(before);
}

static void quick(void) {
    /* The last byte ends with a bit that is low, so its stop bit begins with an edge. */
    static const uint8_t ask[8] = {0xff, 0xff, 1, 4, 2, 56, 15, 0x31};
    hal_half_init(HEARS, 1000000, HAL_NO_PIN);
    IO_MUX_GPIO(HAL_IO4) |= FUN_IE;
    hal_unit_on(PERIP_RMT);
    RMT_SYS_CONF = APB_FIFO_MASK | SCLK_SEL_APB | SCLK_ACTIVE;
    prepare_answer(4000);
    hal_pin_output(HAL_IO5, SIGNAL_RMT);
    IO_MUX_GPIO(HAL_IO5) |= FUN_IE;
    hal_delay_us(100);
    /* How long the question is, and what lies between the start of the pulses and their first edge */
    int32_t shift = 0, spread_low = 1 << 30, spread_high = -(1 << 30);
    for (int i = 0; i < 20; i++) {
        prepare_answer(8000);
        watch_both(ask, sizeof ask);
        if (!edges[0]) /* the simulation does not show a unit's own characters at the pin */
            edges[0] = 6350;
        int32_t behind = (int32_t)(edges[1] - (edges[0] + 80));
        shift = behind;
        spread_low = behind < spread_low ? behind : spread_low;
        spread_high = behind > spread_high ? behind : spread_high;
        hal_delay_us(200);
        while (hal_half_get(HEARS) >= 0) {
        }
    }
    say("answer_behind_the_stop_bit_at_8000", shift);
    say(" last_rise_of_the_question", (int32_t)edges[0]);
    say(" first_fall_of_the_answer", (int32_t)edges[1]);
    say(" first_fall_of_the_question", (int32_t)edges[2]);
    say(" first_byte_written", (int32_t)first_write);
    say(" least", spread_low);
    say(" most", spread_high);
    for (int32_t gap = -120; gap <= 200 && shift > 0 && shift < 7000; gap += 8) {
        int right = 0, half = 0, none = 0;
        for (int i = 0; i < 40; i++) {
            prepare_answer((uint32_t)(8000 - shift + gap));
            while (hal_half_get(HEARS) >= 0) {
            }
            ask_both(ask, sizeof ask);
            hal_delay_us(150);
            int first = hal_half_get(HEARS), second = hal_half_get(HEARS);
            bool all = first == 0xff && second == 0x55;
            right += all, half += !all && first >= 0, none += first < 0;
        }
        say("gap_cycles", gap);
        say(" first_byte", (int32_t)stamps[0]);
        say(" end_seen", (int32_t)stamps[1]);
        say(" listens", (int32_t)stamps[2]);
        say(" right_of_40", right);
        say(" in_part", half);
        say(" nothing", none);
    }
    hal_pin_mode(HAL_IO4, HAL_IN);
    hal_pin_mode(HAL_IO5, HAL_IN);
}

int main(void) {
    hal_usb_init(BOARD_HOST);
    static const struct {
        char key;
        void (*asks)(void);
    } all[] = {{'h', turning}, {'l', late}, {'q', quick}};
    for (;;) {
        int c = hal_usb_get(BOARD_HOST);
        if (c < 0) {
            hal_idle();
            continue;
        }
        for (size_t i = 0; i < sizeof all / sizeof all[0]; i++)
            if (c == all[i].key) {
                all[i].asks();
                hal_usb_puts(BOARD_HOST, "done\r\n");
            }
    }
}
