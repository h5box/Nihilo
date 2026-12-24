/* An STM32F405 with a crystal of 8 MHz as a board of TinyUSB: what its examples ask of one. */
#include "bsp/board_api.h"
#include "stm32f4xx.h"

#define REG(address) (*(volatile uint32_t *)(address))
#define FLASH_ACR REG(0x40023c00)
#define RCC_CR REG(0x40023800)
#define RCC_PLLCFGR REG(0x40023804)
#define RCC_CFGR REG(0x40023808)
#define RCC_AHB1ENR REG(0x40023830)
#define RCC_AHB2ENR REG(0x40023834)
#define GPIOA_MODER REG(0x40020000)
#define GPIOA_OSPEEDR REG(0x40020008)
#define GPIOA_AFRH REG(0x40020024)
#define OTG_FS_GCCFG REG(0x50000038)
#define NOVBUSSENS (1u << 21)

uint32_t SystemCoreClock = 168000000;
static volatile uint32_t ms;

extern uint32_t data_begin[], data_end[], data_from[], bss_begin[], bss_end[], stack_top[];
int main(void);

void reset(void);
void reset(void) {
    for (uint32_t *d = data_begin, *s = data_from; d < data_end;)
        *d++ = *s++;
    for (uint32_t *d = bss_begin; d < bss_end;)
        *d++ = 0;
    REG(0xe000ed88) |= 0xf << 20; /* the floating-point unit */
    main();
    for (;;) {
    }
}
static void tick(void) {
    ms++;
}
static void usb(void) {
    tusb_int_handler(0, true);
}
static void stop(void) {
    for (;;) {
    }
}
__attribute__((section(".vectors"), used)) static void (*const vectors[16 + 82])(void) = {
    (void (*)(void))stack_top, reset, stop, stop, stop, stop, stop, [15] = tick, [16 + OTG_FS_IRQn] = usb,
};

void board_init(void) {
    FLASH_ACR = 0x705;
    RCC_CR |= 1u << 16;
    while (!(RCC_CR & 1u << 17)) {
    }
    RCC_PLLCFGR = 1u << 22 | 4 | 168 << 6 | 7 << 24;
    RCC_CR |= 1u << 24;
    while (!(RCC_CR & 1u << 25)) {
    }
    RCC_CFGR = 5u << 10 | 4u << 13 | 2;
    while ((RCC_CFGR & 0xc) != 8) {
    }
    REG(0xe000e014) = SystemCoreClock / 1000 - 1;
    REG(0xe000e018) = 0;
    REG(0xe000e010) = 7;
    RCC_AHB1ENR |= 1;
    RCC_AHB2ENR |= 1u << 7;
    (void)RCC_AHB2ENR;
    GPIOA_AFRH |= 10u << 12 | 10u << 16; /* PA11 and PA12 */
    GPIOA_OSPEEDR |= 15u << 22;
    GPIOA_MODER |= 2u << 22 | 2u << 24;
    OTG_FS_GCCFG |= NOVBUSSENS;
}
void board_init_after_tusb(void) {}
void board_reset_to_bootloader(void) {}
void board_led_write(bool on) {
    (void)on;
}
uint32_t board_button_read(void) {
    return 0;
}
size_t board_get_unique_id(uint8_t id[], size_t most) {
    size_t n = most < 12 ? most : 12;
    for (size_t i = 0; i < n; i++)
        id[i] = ((const uint8_t *)0x1fff7a10)[i];
    return n;
}
uint32_t tusb_time_millis_api(void) {
    return ms;
}
