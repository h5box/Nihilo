/* registers.c - every register of the manual: its value after a reset, and that
 * nobody can use it while its unit has no clock. */
#include "rig.h"

#include "registers.h"
#include <stdio.h>
#include <string.h>

enum { COUNT = sizeof registers / sizeof *registers };

static uint32_t read_one(int i) {
    return registers[i].bytes == 4 ? get(registers[i].addr) : get16(registers[i].addr);
}
static void write_one(int i, uint32_t value) {
    if (registers[i].bytes == 4)
        set(registers[i].addr, value);
    else
        set16(registers[i].addr, value);
}

/* A chip whose I2C bus is idle, else BUSY is set. */
static void start(void) {
    rig_start(NULL);
    bench_pull_up(b, PIN_PC1);
    bench_pull_up(b, PIN_PC2);
}

static void all_clocks(void) {
    set(RCC_AHBPCENR, 5);
    set(RCC_APB2PCENR, ON_APB2);
    set(RCC_APB1PCENR, ON_APB1);
}

TEST(values_after_reset) {
    start();
    for (int i = 0; i < COUNT; i++) {
        bool clocks = registers[i].addr - RCC_AHBPCENR < 12;
        if (!clocks)
            all_clocks();
        uint32_t value = read_one(i);
        /* 0x08000000 is power-on, 0x10000000 the way the boot loader hands over; IWDG_PSCR
         * and RLDR only hold their values once the slow oscillator runs. */
        uint32_t known = registers[i].addr == RCC_RSTSCKR ? 0x0fffffff : registers[i].known;
        if ((value & known) != registers[i].value)
            printf("%s is 0x%08x\n", registers[i].name, value);
        CHECK((value & known) == registers[i].value);
        if (!clocks) {
            set(RCC_AHBPCENR, 4);
            set(RCC_APB2PCENR, 0);
            set(RCC_APB1PCENR, 0);
        }
    }
}

/* RM 3.3.5.2: a unit has to have its clock before its registers are used. */
TEST(nothing_works_without_clock) {
    rig_start(NULL);
    for (int i = 0; i < COUNT; i++) {
        uint32_t addr = registers[i].addr, block = addr & 0xfffffc00;
        bool always = addr >= 0x1fff0000 || (block == 0x40010400) || block == 0x40021000 || block == 0x40022000 ||
                      block == 0x40003000 || block == 0x40023800;
        if (always)
            continue;
        CHECK(read_one(i) == 0);
        fault("is used while its clock is off");
        write_one(i, 0);
        fault("is used while its clock is off");
    }
}

/* RM 3.4.4 and 3.4.5: a unit held in reset does not listen, and comes back with initial
 * values. */
TEST(units_are_reset) {
    start();
    all_clocks();
    for (int i = 0; i < COUNT; i++) {
        uint32_t addr = registers[i].addr;
        uint32_t bit1 = 0, bit2 = 0;
        if (addr >> 10 == TIM2 >> 10)
            bit1 = ON_TIM2;
        else if (addr >> 10 == I2C_CTLR1 >> 10)
            bit1 = ON_I2C;
        else if (addr >> 10 == PORT_A >> 10)
            bit2 = ON_PORT_A;
        else if (addr >> 10 == TIM1 >> 10)
            bit2 = ON_TIM1;
        else if (addr >> 10 == ADC_STATR >> 10)
            bit2 = ON_ADC;
        else if (addr >> 10 == USART_STATR >> 10)
            bit2 = ON_USART;
        if (!bit1 && !bit2)
            continue;
        set(RCC_APB1PRSTR, bit1);
        set(RCC_APB2PRSTR, bit2);
        read_one(i);
        fault("held in reset");
        set(RCC_APB1PRSTR, 0);
        set(RCC_APB2PRSTR, 0);
        CHECK((read_one(i) & registers[i].known) == registers[i].value);
    }
}

TEST(nothing_elsewhere) {
    static const uint32_t holes[] = {0x20000800, 0x40003800, 0x40010c00, 0x40023804,
                                     0x50000000, 0x00004000, 0xe000d000};
    rig_start(NULL);
    for (unsigned i = 0; i < sizeof holes / sizeof *holes; i++) {
        /* QK table 3-2: the core takes an exception. */
        CHECK(get(holes[i]) == 0);
        fault("there is nothing at the address");
        CHECK(csr(0x342) == 5);
        mret();
        set(holes[i], 0);
        fault("there is nothing at the address");
        CHECK(csr(0x342) == 7);
        mret();
    }
    set(0x08000000, 0);
    fault("writing flash is not modelled");
    set(FLASH_KEYR, 0x45670123);
    fault("writing flash is not modelled");
    CHECK(get(0x08000000) == 0xffffffff && get(0) == 0xffffffff);
}

/* RM 3.4.1 and 3.4.2: what belongs to the external oscillator does nothing without it, but can be read back. */
TEST(external_oscillator_that_stays_off) {
    enum { HSEBYP = 1 << 18, CSSON = 1 << 19, PLLON = 1 << 24 };
    rig_start(NULL);
    set(RCC_CTLR, get(RCC_CTLR) | CSSON | HSEBYP);
    CHECK((get(RCC_CTLR) & (0xf << 16)) == (CSSON | HSEBYP));
    set(RCC_CFGR0, 0x10020);
    CHECK(get(RCC_CFGR0) == 0x10020);
    run_for(NH_MS);
    no_fault();
    set(RCC_CTLR, get(RCC_CTLR) | PLLON);
    fault("the external oscillator as source of the PLL is not modelled");
}

/* RM 3.4.6, 7.3.2.1, 10.4.7, 10.4.19, 12.10.5 to 12.10.7 and 17.2.1: what only says how, for something that is off */
TEST(settings_of_what_is_off) {
    static const struct {
        uint32_t addr, value;
    } list[] = {
        {AFIO_PCFR1, 1},      {EXTEN_CTR, 0x60440}, {TIM1 + DMACFGR, 0x305}, {TIM1 + CHCTLR1, 0x6c},
        {USART_CTLR2, 0x760}, {USART_CTLR3, 0x414}, {USART_GPR, 0x1234},     {RCC_AHBPCENR, 1},
    };
    rig_start(NULL);
    all_clocks();
    for (unsigned i = 0; i < sizeof list / sizeof *list; i++) {
        set(list[i].addr, list[i].value);
        CHECK(get(list[i].addr) == list[i].value);
    }
    no_fault();
    set(TIM1 + SMCFGR, 5 << 4 | 6);
    fault("an output that a trigger speeds up");
    set_csr(MSTATUS, 1 << 3);
    wfi();
    fault("a RAM that stops in Sleep");
}

/* QingKeV2 debug manual, tables 3-2, 3-3 and 3-6 */
TEST(data_of_the_debug_module) {
    enum { DATA0 = 0xe00000f4 };
    rig_start(NULL);
    CHECK(get(DATA0) == 0 && get(DATA0 + 4) == 0);
    set(DATA0 + 4, 0x12345678);
    set(DATA0, 0x80);
    CHECK(get(DATA0) == 0x80 && get(DATA0 + 4) == 0x12345678);
    no_fault();
    CHECK(get(DATA0 + 8) == 0);
    fault("there is nothing at the address");
}

/* What has an effect on the chip and none in the model. */
TEST(refusals) {
    static const struct {
        uint32_t addr, value;
        const char *text;
    } list[] = {
        {RCC_CTLR, 0x10083, "the external oscillator"},
        {RCC_CFGR0, 0x04000020, "the clock output MCO"},
        {AFIO_PCFR1, 0x8000, "the crystal on PA1 and PA2"},
        {AFIO_PCFR1, 0x800000, "LSI as input of TIM1_CH1"},
        {AFIO_EXTICR, 1, "port code 01b"},
        {PFIC_ITHRESDR, 0x80, "ITHRESDR"},
        {EXTEN_CTR, 0x10000, "EXTEN_CTR"},
        {TIM1 + SMCFGR, 4, "one timer as trigger of the other"},
        {TIM1 + DMAADR, 1, "a burst of a timer's DMA requests"},
        {USART_CTLR1, 0x2002, "USART1"},
        {USART_CTLR2, 0x4000, "USART1"},
        {USART_CTLR3, 0x100, "USART1"},
    };
    for (unsigned i = 0; i < sizeof list / sizeof *list; i++) {
        start();
        all_clocks();
        set(list[i].addr, list[i].value);
        fault(list[i].text);
        rig_end();
    }
    rig_start(NULL);
    set(RCC_APB2PCENR, 1 << 12);
    get16(SPI_CTLR1);
    fault("SPI1 is not modelled");
}

int main(void) {
    RUN(values_after_reset);
    RUN(nothing_works_without_clock);
    RUN(units_are_reset);
    RUN(nothing_elsewhere);
    RUN(external_oscillator_that_stays_off);
    RUN(settings_of_what_is_off);
    RUN(data_of_the_debug_module);
    RUN(refusals);
    puts("ok");
}
