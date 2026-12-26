/* registers.c - all registers of the blocks that the model has, by the description that Artery gives to debuggers:
 * svd.h is made from it by at32m41x_library.rs. */
#include "rig.h"

#include <stdio.h>
#include <string.h>

static const struct {
    const char *block, *name;
    uint32_t address, reset;
} all[] = {
#define REGISTER(block, name, address, reset) {#block, #name, address, reset},
#include "svd.h"
};

/* Where the description has another first value than the reference manual, which counts, and where the value depends on
 * the chip and on what it has done since. */
static const struct {
    const char *block, *name;
    uint32_t reset;
} others[] = {
    /* RM table 3-3, tables 4-1, 5-6, 6-7, 14-2 and those of the other timers, 13-3 */
    {"PWC", "LDOOV", 0x12},
    {"CRM", "CFG", 0x40000000},
    {"CRM", "AHBLPEN1", 0x00419027},
    {"CRM", "APB1LPEN", 0x32624836},
    {"CRM", "APB2LPEN", 0x00075311},
    {"CRM", "MISC1", 0x000f1000},
    {"CRM", "MISC2", 0x0380500d},
    {"GPIOA", "CFGR", 0xebffffff},
    {"GPIOA", "PULL", 0x24000000},
    {"GPIOA", "IDT", 0x2000}, /* the pull-up at SWDIO */
    {"GPIOB", "CFGR", 0xffffffbf},
    {"GPIOC", "CFGR", 0xffffffff},
    {"GPIOF", "CFGR", 0xffffffff},
    {"FLASH", "PSR", 0x1f0},
    {"FLASH", "CTRL", 0x80},
    {"FLASH", "SLIB_STS0", 0x00ff0000},
    {"FLASH", "SLIB_STS1", 0xffffffff},
    {"FLASH", "SLIB_MISC_STS", 0},
    {"TMR1", "OPT2", 1},
    {"TMR1", "OPT3", 1},
    {"TMR9", "OPT2", 1},
    {"TMR10", "OPT2", 1},
    {"TMR11", "OPT2", 1},
    {"SPI1", "I2SCLK", 2},
    {"SPI2", "I2SCLK", 2},
    {"ERTC", "SBS", 0xff},  /* it counts down from the divider as soon as it has a clock */
    {"WWDT", "CTRL", 0x7e}, /* it counts also while it is off */
    {"DEBUG", "IDCODE", 0x700221c0},
    {"DEBUG", "SER_ID", 0x1900},
    {"NVIC", "ICTR", 2},          /* 95 interrupts, in groups of 32 */
    {"FPU", "FPCCR", 0xc0000000}, /* Armv7-M, B3.2.21 */
};
static uint32_t first(size_t i) {
    for (size_t k = 0; k < sizeof others / sizeof *others; k++)
        if (!strcmp(others[k].block, all[i].block) && !strcmp(others[k].name, all[i].name))
            return others[k].reset;
    bool period = !strncmp(all[i].block, "TMR", 3) && !strcmp(all[i].name, "PR"); /* 0xffff in all tables of the RM */
    return period ? 0xffff : all[i].reset;
}

/* What the description has and the manual does not: a second channel of TMR10 and TMR11 (RM table 14-9), and the
 * register that asks for an interrupt by its number, which the model of the core refuses. */
static bool is_none(size_t i) {
    return (!strcmp(all[i].name, "C2DT") && (!strcmp(all[i].block, "TMR10") || !strcmp(all[i].block, "TMR11"))) ||
           !strcmp(all[i].name, "STIR");
}

/* Blocks that the model does not have, and says so */
static bool is_absent(size_t i) {
    static const char *const blocks[] = {"CAN1", "DAC", "CMP", "OP"};
    for (size_t k = 0; k < sizeof blocks / sizeof *blocks; k++)
        if (!strcmp(all[i].block, blocks[k]))
            return true;
    return false;
}

int main(void) {
    static const uint32_t enables[] = {CRM_AHBEN1, CRM_APB1EN, CRM_APB2EN};
    static const uint32_t blocks[] = {0x00401027, 0x32624836, 0x00075311}; /* RM 4.3.10 to 4.3.12 */
    int wrong = 0;
    for (size_t i = 0; i < sizeof all / sizeof *all; i++) {
        rig_start();
        uint32_t was = 0;
        for (int k = 0; k < 3; k++) { /* what comes out of a block without a clock is nothing */
            was = all[i].address == enables[k] ? get(enables[k]) : was;
            set(enables[k], blocks[k]);
        }
        uint32_t is = get(all[i].address);
        for (int k = 0; k < 3; k++)
            is = all[i].address == enables[k] ? was : is;
        const char *said = strstr(bench_log(b), "FAULT");
        if (is_absent(i) || is_none(i) ? !said : said || is != first(i)) {
            wrong++;
            printf("%s_%s at 0x%08x is 0x%08x, not 0x%08x%s%.200s\n", all[i].block, all[i].name,
                   (unsigned)all[i].address, (unsigned)is, (unsigned)first(i), said ? ": " : "", said ? said : "");
        }
        if (said)
            expect_fault("");
        rig_end();
    }
    if (wrong)
        return 1;
    return verdict();
}
