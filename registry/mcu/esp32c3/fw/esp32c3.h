/* esp32c3.h - the registers that hal*.c use, by the names of the ESP32-C3 Technical Reference
 * Manual V1.4 without the prefix of their unit. Not for programs: those include hal.h. */
#ifndef ESP32C3_H
#define ESP32C3_H

#include <stdint.h>

#define REG(address) (*(volatile uint32_t *)(address))
#define BIT(n) (1u << (n))

/* System registers, chapter 16 */
#define SYSTEM_CPU_PER_CONF REG(0x600c0008)
#define CPUPERIOD_SEL_160M BIT(0)
#define PLL_FREQ_SEL_480M BIT(2)
#define SYSTEM_PERIP_CLK_EN0 REG(0x600c0010)
#define SYSTEM_PERIP_CLK_EN1 REG(0x600c0014)
#define SYSTEM_PERIP_RST_EN0 REG(0x600c0018)
#define SYSTEM_PERIP_RST_EN1 REG(0x600c001c)
#define SYSTEM_SYSCLK_CONF REG(0x600c0058)
#define SOC_CLK_SEL_PLL BIT(10)
/* Bits of PERIP_CLK_EN0 and PERIP_RST_EN0 */
#define PERIP_UART0 BIT(2)
#define PERIP_UART1 BIT(5)
#define PERIP_SPI2 BIT(6)
#define PERIP_I2C BIT(7)
#define PERIP_RMT BIT(9)
#define PERIP_LEDC BIT(11)
#define PERIP_TIMERGROUP0 BIT(13)
#define PERIP_TIMERGROUP1 BIT(15)
#define PERIP_TWAI BIT(19)
#define PERIP_I2S BIT(21)
#define PERIP_USB BIT(23)
#define PERIP_UART_MEM BIT(24)
#define PERIP_ADC BIT(28)
#define PERIP_SYSTIMER BIT(29)
/* Of PERIP_CLK_EN1 and PERIP_RST_EN1 */
#define PERIP1_DMA BIT(6)

/* Interrupt matrix, chapter 8: one word for each source that says which interrupt of the
 * core it raises */
#define INTERRUPT_MAP(source) REG(0x600c2000 + 4 * (source))
#define CPU_INT_ENABLE REG(0x600c2104)
#define CPU_INT_TYPE REG(0x600c2108)
#define CPU_INT_CLEAR REG(0x600c210c)
#define CPU_INT_PRI(n) REG(0x600c2114 + 4 * (n))
#define CPU_INT_THRESH REG(0x600c2194)
enum {
    SOURCE_GPIO = 16,
    SOURCE_SPI2 = 19,
    SOURCE_UART0 = 21,
    SOURCE_UART1 = 22,
    SOURCE_LEDC = 23,
    SOURCE_TWAI = 25,
    SOURCE_USB = 26,
    SOURCE_RTC = 27,
    SOURCE_RMT = 28,
    SOURCE_I2C = 29,
    SOURCE_TIMERGROUP0 = 32,
    SOURCE_TIMERGROUP1 = 34,
    SOURCE_SYSTIMER0 = 37, /* of target 0, and so on */
    SOURCE_ADC = 43,
    SOURCE_DMA0 = 44,
};

/* The memories stay as they are in a sleep, chapter 16 */
#define SYSCON_MEM_POWER_UP REG(0x600260ac)

/* Low-power management, chapter 9 */
#define RTC_OPTIONS0 REG(0x60008000)
#define SW_SYS_RST BIT(31)
#define RTC_RESET_STATE REG(0x60008038)
#define XTL_FORCE_PU BIT(13)
#define PLL_FORCE_PD (BIT(10) | BIT(8) | BIT(6)) /* and of its registers */
#define RTC_SLP_TIMER0 REG(0x60008004)
#define RTC_SLP_TIMER1 REG(0x60008008)
#define RTC_ALARM_EN BIT(16)
#define RTC_TIME_UPDATE REG(0x6000800c)
#define RTC_TIME_NOW BIT(31)
#define RTC_TIME_LOW0 REG(0x60008010)
#define RTC_TIME_HIGH0 REG(0x60008014)
#define RTC_STATE0 REG(0x60008018)
#define RTC_SLEEP_EN BIT(31)
#define RTC_TIMER1 REG(0x6000801c)
#define RTC_TIMER5 REG(0x6000802c)
#define RTC_WAKEUP_STATE REG(0x6000803c)
#define RTC_INT_RAW REG(0x60008044)
#define RTC_INT_CLR REG(0x6000804c)
#define RTC_INT_WAKEUP BIT(0)
#define RTC_INT_REJECT BIT(1)
#define RTC_INT_TIMER BIT(10)
#define RTC_SLP_REJECT_CONF REG(0x60008068)
#define LIGHT_SLP_REJECT_EN BIT(30)
#define RTC_CLK_CONF REG(0x60008070)
#define XTAL_FORCE_NOGATING BIT(28)
#define CK8M_FORCE_PU BIT(26)
#define CK8M_FORCE_NOGATING BIT(16)
/* Of the next three the manual names only some bits; the others are those of ESP-IDF, rtc_cntl_reg.h. */
#define RTC_SDIO_CONF REG(0x60008078)
#define SDIO_FORCE BIT(22)
#define SDIO_PD_EN BIT(21)
#define RTC_BIAS_CONF REG(0x6000807c)
#define BIAS_OF_SLEEP 0x3ffc1ffu
#define BIAS_SLEEP BIT(16)
#define PD_CUR_SLEEP BIT(14)
#define VDD_DRV_SLEEP (BIT(8) | 254)
#define RTC_REGULATOR REG(0x60008080)
#define REGULATOR_FORCE_PU BIT(31)
#define DBOOST_FORCE_PU BIT(29)
#define DBOOST_FORCE_PD BIT(28)
#define RTC_DIG_PWC REG(0x60008088)
#define RADIO_FORCE_PU (BIT(18) | BIT(12)) /* Wi-Fi and Bluetooth */
#define RADIO_FORCE_PD (BIT(17) | BIT(11))
#define RTC_DIG_ISO REG(0x6000808c)
#define RADIO_NOISO (BIT(29) | BIT(23))
#define RADIO_ISO (BIT(28) | BIT(22))
#define RTC_WDTCONFIG0 REG(0x60008090)
#define RTC_WDT_EN BIT(31)
#define WDT_STG0_RESET_ALL (4u << 28)
#define WDT_RESET_LENGTHS (7u << 13 | 7u << 16) /* 3.2 us */
#define RTC_WDTCONFIG1 REG(0x60008094)
#define RTC_WDTFEED REG(0x600080a4)
#define RTC_WDTWPROTECT REG(0x600080a8)
#define RTC_SWD_CONF REG(0x600080ac)
#define SWD_AUTO_FEED_EN BIT(31)
#define RTC_SWD_WPROTECT REG(0x600080b0)
#define WDT_KEY 0x50d83aa1u
#define SWD_KEY 0x8f1d312au

/* Timer groups, chapter 11 */
#define TIMG_WDTCONFIG0(n) REG(0x6001f048 + 0x1000 * (n))
#define TIMG_WDT_EN BIT(31)
#define TIMG_WDT_STG0_RESET (3u << 29) /* of the whole digital part */
#define WDT_CONF_UPDATE_EN BIT(22)
#define WDT_USE_XTAL BIT(21)
#define TIMG_WDT_RESET_LENGTHS (7u << 18 | 7u << 15) /* 3.2 us */
#define TIMG_WDTCONFIG1(n) REG(0x6001f04c + 0x1000 * (n))
#define TIMG_WDTCONFIG2(n) REG(0x6001f050 + 0x1000 * (n))
#define TIMG_WDTFEED(n) REG(0x6001f060 + 0x1000 * (n))
#define TIMG_WDTWPROTECT(n) REG(0x6001f064 + 0x1000 * (n))
#define TIMG_RTCCALICFG REG(0x6001f068)
#define RTC_CALI_RDY BIT(15)
#define RTC_CALI_START BIT(31)
#define RTC_CALI_MAX_SHIFT 16
#define TIMG_RTCCALICFG1 REG(0x6001f06c)

/* System timer, chapter 10 */
#define SYSTIMER_HERTZ 16000000u
enum { ALARM, DELAY, BEAT }; /* its targets: hal_sleep_ms(), hal_delay_us(), hal_every() */
#define SYSTIMER_CONF REG(0x60023000)
#define TARGET_WORK_EN(n) BIT(24 - (n))
#define SYSTIMER_UNIT0_OP REG(0x60023004)
#define VALUE_VALID BIT(29)
#define UPDATE BIT(30)
#define SYSTIMER_UNIT0_LOAD_HI REG(0x6002300c)
#define SYSTIMER_UNIT0_LOAD_LO REG(0x60023010)
#define SYSTIMER_TARGET_HI(n) REG(0x6002301c + 8 * (n))
#define SYSTIMER_TARGET_LO(n) REG(0x60023020 + 8 * (n))
#define SYSTIMER_TARGET_CONF(n) REG(0x60023034 + 4 * (n))
#define PERIOD_MODE BIT(30)
#define SYSTIMER_UNIT0_VALUE_HI REG(0x60023040)
#define SYSTIMER_UNIT0_VALUE_LO REG(0x60023044)
#define SYSTIMER_COMP_LOAD(n) REG(0x60023050 + 4 * (n))
#define SYSTIMER_UNIT0_LOAD REG(0x6002305c)
#define SYSTIMER_INT_ENA REG(0x60023064)
#define SYSTIMER_INT_RAW REG(0x60023068)
#define SYSTIMER_INT_CLR REG(0x6002306c)

/* Pins, chapter 5 */
#define GPIO_OUT_W1TS REG(0x60004008)
#define GPIO_OUT_W1TC REG(0x6000400c)
#define GPIO_ENABLE REG(0x60004020)
#define GPIO_ENABLE_W1TS REG(0x60004024)
#define GPIO_ENABLE_W1TC REG(0x60004028)
#define GPIO_IN REG(0x6000403c)
#define GPIO_STATUS REG(0x60004044)
#define GPIO_STATUS_W1TC REG(0x6000404c)
#define GPIO_PIN(n) REG(0x60004074 + 4 * (n))
#define PAD_DRIVER_OPEN BIT(2)
#define INT_TYPE_SHIFT 7 /* 1: rising, 2: falling, 3: any edge */
enum { INT_TYPE_LOW = 4, INT_TYPE_HIGH };
#define INT_TYPE_MASK (7u << 7)
#define WAKEUP_ENABLE BIT(10)
#define INT_ENA BIT(13)
#define GPIO_FUNC_IN_SEL(signal) REG(0x60004154 + 4 * (signal))
#define SIG_IN_SEL BIT(6)
#define IN_SEL_HIGH 0x1eu /* a constant 1 instead of a pin */
#define OEN_SEL BIT(9)
#define GPIO_FUNC_OUT_SEL(n) REG(0x60004554 + 4 * (n))
#define IO_MUX_GPIO(n) REG(0x60009004 + 4 * (n))
#define FUN_WPD BIT(7)
#define FUN_WPU BIT(8)
#define FUN_IE BIT(9)
#define FUN_DRV_DEFAULT (2u << 10)
#define MCU_SEL_GPIO (1u << 12)
#define MCU_SEL_MASK (7u << 12)

/* Signals of the GPIO matrix, table 5.11-1; most have the same number as input and as output */
enum {
    SIGNAL_U0RXD = 6,
    SIGNAL_U0TXD = 6,
    SIGNAL_U1RXD = 9,
    SIGNAL_U1TXD = 9,
    SIGNAL_I2SO_BCK = 13,
    SIGNAL_I2SO_WS,
    SIGNAL_I2S_SD, /* sent and received */
    SIGNAL_LEDC = 45,
    SIGNAL_RMT = 51,
    SIGNAL_I2C_SCL = 53,
    SIGNAL_I2C_SDA = 54,
    SIGNAL_FSPICLK_OUT = 63,
    SIGNAL_FSPIQ_IN = 64,
    SIGNAL_FSPID_OUT = 65,
    SIGNAL_TWAI = 74,
    SIGNAL_GPIO_OUT = 128,
};

/* GDMA, chapter 2; all of channel 0 */
#define DMA_INT_ST REG(0x6003f004)
#define DMA_INT_ENA REG(0x6003f008)
#define DMA_INT_CLR REG(0x6003f00c)
#define DMA_IN_DONE BIT(0)
#define DMA_OUT_DONE BIT(3)
#define DMA_IN_LINK REG(0x6003f080)
#define DMA_IN_LINK_START BIT(22)
#define DMA_IN_PERI_SEL REG(0x6003f0a0)
#define DMA_OUT_CONF0 REG(0x6003f0d0)
#define DMA_OUT_AUTO_WRBACK BIT(2)
#define DMA_OUT_EOF_MODE BIT(3)
#define DMA_OUT_LINK REG(0x6003f0e0)
#define DMA_OUT_LINK_START BIT(21)
#define DMA_OUT_PERI_SEL REG(0x6003f100)
#define DMA_LINK_ADDR 0xfffffu
#define DMA_PERI_I2S 3u
/* The first word of a descriptor, 2.4.2 */
#define DMA_OWNER BIT(31)
#define DMA_EOF BIT(30)

/* I2S, chapter 29 */
#define I2S_RX_CONF REG(0x6002d020)
#define I2S_TX_CONF REG(0x6002d024)
#define I2S_RESET BIT(0)
#define I2S_FIFO_RESET BIT(1)
#define I2S_START BIT(2)
#define I2S_SLAVE_MOD BIT(3)
#define I2S_UPDATE BIT(8)
#define I2S_PCM_BYPASS BIT(12)
#define I2S_LEFT_ALIGN BIT(15)
#define I2S_TDM_EN BIT(19)
#define I2S_SIG_LOOPBACK BIT(27)
#define I2S_RX_CONF1 REG(0x6002d028)
#define I2S_TX_CONF1 REG(0x6002d02c)
#define I2S_MSB_SHIFT BIT(29)
#define I2S_TX_BCK_NO_DLY BIT(30)
#define I2S_RX_CLKM_CONF REG(0x6002d030)
#define I2S_TX_CLKM_CONF REG(0x6002d034)
#define I2S_CLK_ACTIVE BIT(26)
#define I2S_CLK_160M (2u << 27)
#define I2S_CLK_EN BIT(29)
#define I2S_TX_CLKM_DIV_CONF REG(0x6002d03c)
#define DIV_Y_SHIFT 9
#define DIV_X_SHIFT 18
#define DIV_YN1 BIT(27)
#define I2S_RX_TDM_CTRL REG(0x6002d050)
#define I2S_TX_TDM_CTRL REG(0x6002d054)
#define I2S_TWO_CHANNELS (1u << 16 | 3u)
#define I2S_RXEOF_NUM REG(0x6002d064)

#define RTC_ANA_CONF REG(0x60008034)
#define SAR_I2C_PU BIT(22)
#define I2C_RESET_POR_FORCE_PD BIT(18)

/* eFuses, chapter 4: what the factory has written into the first part of the system data */
#define EFUSE_SYS_PART1(n) REG(0x6000885c + 4 * (n))

/* The bus to the analog registers. It is not in the manual; adc.c says where this comes from. */
#define ANA_BUS REG(0x6000e000)
#define ANA_WRITE BIT(24)
#define ANA_BUSY BIT(25)
#define ANA_GO BIT(26)
#define ANA_CONF0 REG(0x6000e040)
#define PLL_CAL_STOPS BIT(2)
#define PLL_CAL_RUNS BIT(3)
#define ANA_CONFIG REG(0x6000e044)
#define ANA_CONFIG2 REG(0x6000e048)
#define ANA_CONFIG2_HOST 0xb0u /* the ROM clears these whenever it uses the bus */
#define ANA_SAR_FORCE_PU BIT(16)
#define ANA_SAR_FORCE_PD BIT(18)

/* Analog inputs, chapter 34 */
#define SARADC_CTRL REG(0x60040000)
#define SARADC_CLK_GATED BIT(6)
#define SARADC_DIV_MASK (0xffu << 7)
#define SARADC_ONETIME REG(0x60040020)
#define SARADC_ATTEN_12DB (3u << 23)
#define SARADC_ONETIME_START BIT(29)
#define SARADC1_ONETIME BIT(31)
#define SARADC1_DATA REG(0x6004002c)
#define SARADC_INT_RAW REG(0x60040044)
#define SARADC_INT_CLR REG(0x6004004c)
#define SARADC1_DONE BIT(31)
#define SARADC_CLKM_CONF REG(0x60040054)
#define SARADC_CLK_EN BIT(20)
#define SARADC_CLK_SEL_APB (2u << 21)

/* LED PWM controller, chapter 32 */
#define LEDC_CH(n) (0x60019000 + 0x14 * (uint32_t)(n))
#define LEDC_CONF0(n) REG(LEDC_CH(n))
#define SIG_OUT_EN BIT(2)
#define PARA_UP BIT(4)
#define LEDC_HPOINT(n) REG(LEDC_CH(n) + 0x04)
#define LEDC_DUTY(n) REG(LEDC_CH(n) + 0x08)
#define LEDC_CONF1(n) REG(LEDC_CH(n) + 0x0c)
#define DUTY_CYCLE_1 BIT(10)
#define DUTY_NUM_1 BIT(20)
#define DUTY_INC BIT(30)
#define DUTY_START BIT(31)
#define LEDC_TIMER_CONF(n) REG(0x600190a0 + 8 * (n))
#define TIMER_PARA_UP BIT(25)
#define LEDC_CONF REG(0x600190d0)
#define APB_CLK_SEL 1u

/* USB serial port, chapter 30 */
#define USB_EP1 REG(0x60043000)
#define USB_EP1_CONF REG(0x60043004)
#define USB_WR_DONE BIT(0)
#define USB_IN_FREE BIT(1)
#define USB_OUT_AVAIL BIT(2)
#define USB_INT_RAW REG(0x60043008)
#define USB_INT_CLR REG(0x60043014)
#define USB_SOF BIT(1)
#define USB_IN_ASKED BIT(8)
#define USB_BUS_RESET BIT(9)
#define USB_CONF0 REG(0x60043018)
#define PAD_PULL_OVERRIDE BIT(8)
#define DP_PULLUP BIT(9)
#define USB_PAD_ENABLE BIT(14)

/* UART, chapter 26 */
#define UART_BASE(n) (0x60000000 + 0x10000 * (uint32_t)(n))
#define UART_FIFO(n) REG(UART_BASE(n))
#define UART_INT_RAW(n) REG(UART_BASE(n) + 0x04)
#define UART_INT_ST(n) REG(UART_BASE(n) + 0x08)
#define UART_INT_ENA(n) REG(UART_BASE(n) + 0x0c)
#define UART_INT_CLR(n) REG(UART_BASE(n) + 0x10)
#define RXFIFO_FULL BIT(0)
#define PARITY_ERR BIT(2)
#define FRM_ERR BIT(3)
#define RXFIFO_OVF BIT(4)
#define RXFIFO_TOUT BIT(8)
#define TX_DONE BIT(14)
#define UART_CLKDIV(n) REG(UART_BASE(n) + 0x14)
#define UART_STATUS(n) REG(UART_BASE(n) + 0x1c)
#define UART_CONF0(n) REG(UART_BASE(n) + 0x20)
#define PARITY_ODD BIT(0)
#define PARITY_EN BIT(1)
#define BIT_NUM_8 (3u << 2)
#define STOP_BIT_NUM_1 (1u << 4)
#define STOP_BIT_NUM_2 (3u << 4)
#define RXFIFO_RST BIT(17)
#define TXFIFO_RST BIT(18)
#define ERR_WR_MASK BIT(26)
#define MEM_CLK_EN BIT(28)
#define UART_CONF1(n) REG(UART_BASE(n) + 0x24)
#define RX_TOUT_EN BIT(21)
#define UART_IDLE_CONF(n) REG(UART_BASE(n) + 0x48)
#define UART_FSM_STATUS(n) REG(UART_BASE(n) + 0x6c)
#define ST_UTX_OUT (15u << 4) /* 0: nothing is being sent */
#define UART_MEM_CONF(n) REG(UART_BASE(n) + 0x60)
#define UART_CLK_CONF(n) REG(UART_BASE(n) + 0x78)
#define SCLK_SEL_XTAL (3u << 20)
#define SCLK_EN BIT(22)
#define RST_CORE BIT(23)
#define TX_SCLK_EN BIT(24)
#define RX_SCLK_EN BIT(25)
#define UART_FSM_STATUS(n) REG(UART_BASE(n) + 0x6c)
#define UART_ID(n) REG(UART_BASE(n) + 0x80)
#define UPDATE_CTRL BIT(30) /* has to be 0 when REG_UPDATE is written */
#define REG_UPDATE BIT(31)

/* GP-SPI2, chapter 27 */
#define SPI2_CMD REG(0x60024000)
#define SPI_UPDATE BIT(23)
#define SPI_USR BIT(24)
#define SPI2_CLOCK REG(0x6002400c)
#define SPI2_USER REG(0x60024010)
#define SPI_DOUTDIN BIT(0)
#define SPI_CK_OUT_EDGE BIT(9)
#define SPI_USR_MOSI BIT(27)
#define SPI_USR_MISO BIT(28)
#define SPI2_MS_DLEN REG(0x6002401c)
#define SPI2_MISC REG(0x60024020)
#define SPI_CK_IDLE_EDGE BIT(29)
#define SPI2_W(n) REG(0x60024098 + 4 * (n))
#define SPI2_CLK_GATE REG(0x600240e8)
#define SPI_CLK_EN BIT(0)
#define SPI_MST_CLK_ACTIVE BIT(1)
#define SPI_MST_CLK_PLL BIT(2)

/* TWAI, chapter 31 */
#define TWAI_MODE REG(0x6002b000)
#define TWAI_RESET_MODE BIT(0)
#define TWAI_RX_FILTER_MODE BIT(3)
#define TWAI_CMD REG(0x6002b004)
#define TWAI_TX_REQ BIT(0)
#define TWAI_RELEASE_BUF BIT(2)
#define TWAI_CLR_OVERRUN BIT(3)
#define TWAI_STATUS REG(0x6002b008)
#define TWAI_RX_BUF_ST BIT(0)
#define TWAI_OVERRUN_ST BIT(1)
#define TWAI_TX_BUF_ST BIT(2)
#define TWAI_BUS_OFF_ST BIT(7)
#define TWAI_MISS_ST BIT(8)
#define TWAI_INT_RAW REG(0x6002b00c)
#define TWAI_INT_ENA REG(0x6002b010)
#define TWAI_RX_INT BIT(0)
#define TWAI_TX_INT BIT(1)
#define TWAI_ERR_WARN_INT BIT(2)
#define TWAI_OVERRUN_INT BIT(3)
#define TWAI_BUS_TIMING_0 REG(0x6002b018)
#define TWAI_BUS_TIMING_1 REG(0x6002b01c)
#define TWAI_RX_ERR_CNT REG(0x6002b038)
#define TWAI_TX_ERR_CNT REG(0x6002b03c)
#define TWAI_DATA(n) REG(0x6002b040 + 4 * (n))
#define TWAI_FF 0x80u
#define TWAI_RTR 0x40u
#define TWAI_CLOCK_DIVIDER REG(0x6002b07c)
#define TWAI_CLOCK_OFF BIT(8)

/* RMT, chapter 33 */
#define RMT_CH0CONF0 REG(0x60016010)
#define TX_START BIT(0)
#define MEM_RD_RST BIT(1)
#define MEM_TX_WRAP_EN BIT(4)
#define IDLE_OUT_EN BIT(6)
#define CONF_UPDATE BIT(24)
#define RMT_INT_RAW REG(0x60016038)
#define CH0_TX_END BIT(0)
#define RMT_SYS_CONF REG(0x60016068)
#define APB_FIFO_MASK BIT(0)
#define SCLK_SEL_APB (1u << 24)
#define SCLK_ACTIVE BIT(26)
#define RMT_RAM(n) REG(0x60016400 + 4 * (n))
#define RMT_HIGH 0x8000u /* the level of a code, above its length */

/* SPI0, which fills the cache from the flash, and SPI1, with which a program talks to it; from Espressif's
 * soc/spi_mem_reg.h */
#define SPI0_CTRL REG(0x60003008)
#define SPI0_FDUMMY_OUT BIT(3)
#define SPI0_FASTRD_MODE BIT(13)
#define SPI0_Q_POL BIT(18)
#define SPI0_D_POL BIT(19)
#define SPI0_FREAD_DIO BIT(23)
#define SPI0_CLOCK REG(0x60003014)
#define SPI0_CLK_EQU_SYSCLK BIT(31)
#define SPI0_USER REG(0x60003018)
#define USR_DUMMY BIT(29)
#define SPI0_USER1 REG(0x6000301c)
#define SPI0_USER2 REG(0x60003020)
#define SPI1_CMD REG(0x60002000)
#define SPI1_FLASH_PE BIT(17)
#define SPI1_USR BIT(18)
#define SPI1_ADDR REG(0x60002004)
#define SPI1_CTRL REG(0x60002008)
#define SPI1_Q_POL BIT(18)
#define SPI1_D_POL BIT(19)
#define SPI1_WP BIT(21)
#define SPI1_CLOCK REG(0x60002014)
#define SPI1_USER REG(0x60002018)
#define USR_MOSI BIT(27)
#define USR_MISO BIT(28)
#define USR_ADDR BIT(30)
#define USR_COMMAND BIT(31)
#define SPI1_USER1 REG(0x6000201c)
#define SPI1_USER2 REG(0x60002020)
#define SPI1_MOSI_DLEN REG(0x60002024)
#define SPI1_MISO_DLEN REG(0x60002028)
#define SPI1_W(n) REG(0x60002058 + 4 * (n)) /* 16 of them */

#endif
