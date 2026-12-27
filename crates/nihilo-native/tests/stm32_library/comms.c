/* A program on ST's own library for what the STM32G4 and the STM32G0 talk with: serial ports, SPI, I2C, CAN, each
 * polled, by interrupts and by DMA, and both watchdogs. The G0 also converts and keeps something in its flash,
 * which library.c does on the G4. */
#ifdef STM32G031xx
#include "stm32g0xx_hal.h"
#define PORT USART1
#define PORT_PINS GPIOB, GPIO_PIN_6 | GPIO_PIN_7, GPIO_AF0_USART1
#define WIRE USART2
#define WIRE_PINS GPIOA, GPIO_PIN_2, GPIO_AF1_USART2
#define SPI1_PINS GPIOB, GPIO_PIN_3 | GPIO_PIN_4 | GPIO_PIN_5, GPIO_AF0_SPI1
#define BUS I2C2
#define WORDS RTC_BKP_NUMBER
#define CLOCK                                                                                                          \
    { .Instance = RTC, .TampOffset = TAMP_BASE - RTC_BASE } /* what HAL_RTC_Init() sets */
#define BUS_READS DMA_REQUEST_I2C2_RX
#define TIMING 0x30320f16 /* 64 MHz in steps of 62.5 ns: low 1.44 us, high 1 us */
#else
#include "stm32g4xx_hal.h"
#define PORT USART1
#define PORT_PINS GPIOA, GPIO_PIN_9 | GPIO_PIN_10, GPIO_AF7_USART1
#define WIRE USART3
#define WIRE_PINS GPIOB, GPIO_PIN_10, GPIO_AF7_USART3
#define SPI1_PINS GPIOB, GPIO_PIN_3 | GPIO_PIN_4 | GPIO_PIN_5, GPIO_AF5_SPI1
#define BUS I2C1
#define WORDS RTC_BACKUP_NB
#define CLOCK                                                                                                          \
    { .Instance = RTC }
#define BUS_READS DMA_REQUEST_I2C1_RX
#define TIMING 0x30401942 /* 160 MHz in steps of 25 ns: low 1.675 us, high 0.65 us */
#endif
#include <stdbool.h>

#include "said.h"

enum { MEMORY = 0x51 << 1, NOBODY = 0x2c << 1 };

static UART_HandleTypeDef wire;
static SPI_HandleTypeDef spi, wide;
static I2C_HandleTypeDef i2c;
static IWDG_HandleTypeDef dog;
static WWDG_HandleTypeDef window;
static DMA_HandleTypeDef spi_out, spi_in, uart_out, i2c_in;
static volatile bool heard, spi_done, i2c_done;
static volatile int wakes;

void __libc_init_array(void) {}
void SysTick_Handler(void) {
    HAL_IncTick();
}
void USART1_IRQHandler(void) {
    HAL_UART_IRQHandler(&uart);
}
void SPI1_IRQHandler(void) {
    HAL_SPI_IRQHandler(&spi);
}
void WWDG_IRQHandler(void) {
    HAL_WWDG_IRQHandler(&window);
}
void HAL_WWDG_EarlyWakeupCallback(WWDG_HandleTypeDef *h) {
    (void)h;
    wakes++;
}
void HAL_UART_RxCpltCallback(UART_HandleTypeDef *h) {
    (void)h;
    heard = true;
}
void HAL_SPI_TxRxCpltCallback(SPI_HandleTypeDef *h) {
    (void)h;
    spi_done = true;
}
void HAL_I2C_MemRxCpltCallback(I2C_HandleTypeDef *h) {
    (void)h;
    i2c_done = true;
}

static bool comes(const volatile bool *what) {
    for (uint32_t since = HAL_GetTick(); !*what;)
        if (HAL_GetTick() - since > 20)
            return false;
    return true;
}
static bool same(const uint8_t *a, const uint8_t *b, uint32_t n) {
    while (n && *a == *b)
        a++, b++, n--;
    return !n;
}
static void clear(uint8_t *got, uint32_t n) {
    while (n--)
        got[n] = 0;
}

static void pins(GPIO_TypeDef *g, uint32_t n, uint32_t af, uint32_t mode) {
    GPIO_InitTypeDef i = {n, mode, GPIO_PULLUP, GPIO_SPEED_FREQ_HIGH, af};
    HAL_GPIO_Init(g, &i);
}
static void dma(DMA_HandleTypeDef *d, DMA_Channel_TypeDef *channel, uint32_t request, uint32_t direction, bool half) {
    d->Instance = channel;
    d->Init.Request = request;
    d->Init.Direction = direction;
    d->Init.MemInc = DMA_MINC_ENABLE;
    d->Init.PeriphDataAlignment = half ? DMA_PDATAALIGN_HALFWORD : DMA_PDATAALIGN_BYTE;
    d->Init.MemDataAlignment = half ? DMA_MDATAALIGN_HALFWORD : DMA_MDATAALIGN_BYTE;
    TRY(HAL_DMA_Init(d));
}
static void settings(UART_HandleTypeDef *h, USART_TypeDef *unit, uint32_t baud) {
    h->Instance = unit;
    h->Init.BaudRate = baud;
    h->Init.WordLength = UART_WORDLENGTH_8B;
    h->Init.StopBits = UART_STOPBITS_1;
    h->Init.Parity = UART_PARITY_NONE;
    h->Init.Mode = UART_MODE_TX_RX;
    h->Init.OverSampling = UART_OVERSAMPLING_16;
}

/* What a chip has for itself: clocks, and what only one of them tries. */
#ifdef STM32G031xx
static DMA_HandleTypeDef adc_in;
static ADC_HandleTypeDef adc;
static TIM_HandleTypeDef tim;
void I2C2_IRQHandler(void) {
    if (i2c.Instance->ISR & (I2C_ISR_BERR | I2C_ISR_ARLO | I2C_ISR_OVR))
        HAL_I2C_ER_IRQHandler(&i2c);
    else
        HAL_I2C_EV_IRQHandler(&i2c);
}
void DMA1_Channel1_IRQHandler(void) {
    HAL_DMA_IRQHandler(&spi_out);
}
void DMA1_Channel2_3_IRQHandler(void) {
    HAL_DMA_IRQHandler(&spi_in);
    HAL_DMA_IRQHandler(&uart_out);
}
void DMA1_Ch4_5_DMAMUX1_OVR_IRQHandler(void) {
    HAL_DMA_IRQHandler(&i2c_in);
    HAL_DMA_IRQHandler(&adc_in);
}
static const uint8_t interrupts[] = {
    USART1_IRQn, I2C2_IRQn, SPI1_IRQn, DMA1_Channel1_IRQn, DMA1_Channel2_3_IRQn, DMA1_Ch4_5_DMAMUX1_OVR_IRQn};

static void clocks(void) {
    __HAL_RCC_PWR_CLK_ENABLE();
    __HAL_RCC_SYSCFG_CLK_ENABLE();
    TRY(HAL_PWREx_ControlVoltageScaling(PWR_REGULATOR_VOLTAGE_SCALE1));
    RCC_OscInitTypeDef o = {.OscillatorType = RCC_OSCILLATORTYPE_HSI,
                            .HSIState = RCC_HSI_ON,
                            .HSIDiv = RCC_HSI_DIV1,
                            .HSICalibrationValue = RCC_HSICALIBRATION_DEFAULT,
                            .PLL = {.PLLState = RCC_PLL_ON,
                                    .PLLSource = RCC_PLLSOURCE_HSI,
                                    .PLLM = RCC_PLLM_DIV1,
                                    .PLLN = 8,
                                    .PLLP = RCC_PLLP_DIV2,
                                    .PLLR = RCC_PLLR_DIV2}};
    while (HAL_RCC_OscConfig(&o) != HAL_OK) {
    }
    RCC_ClkInitTypeDef k = {.ClockType = RCC_CLOCKTYPE_HCLK | RCC_CLOCKTYPE_SYSCLK | RCC_CLOCKTYPE_PCLK1,
                            .SYSCLKSource = RCC_SYSCLKSOURCE_PLLCLK,
                            .AHBCLKDivider = RCC_SYSCLK_DIV1,
                            .APB1CLKDivider = RCC_HCLK_DIV1};
    while (HAL_RCC_ClockConfig(&k, FLASH_LATENCY_2) != HAL_OK) {
    }
    __HAL_RCC_USART2_CLK_ENABLE();
    __HAL_RCC_I2C2_CLK_ENABLE();
}

static void select_lines(void) {
    pins(GPIOA, GPIO_PIN_8 | GPIO_PIN_4, GPIO_AF1_SPI2, GPIO_MODE_AF_PP);
    pins(GPIOB, GPIO_PIN_8, GPIO_AF1_SPI2, GPIO_MODE_AF_PP);
    pins(GPIOA, GPIO_PIN_3, GPIO_AF0_SPI2, GPIO_MODE_AF_PP);
}
static void bus_pins(void) {
    pins(GPIOA, GPIO_PIN_11 | GPIO_PIN_12, GPIO_AF6_I2C2, GPIO_MODE_AF_OD);
}

/* Half the supply at PA5 and the reference in one row, a pulse at PA6 for the parts around, and the last page */
static void own_works(void) {
    static volatile uint16_t scan[2];
    GPIO_InitTypeDef analog = {GPIO_PIN_5, GPIO_MODE_ANALOG, GPIO_NOPULL, 0, 0};
    __HAL_RCC_ADC_CLK_ENABLE();
    HAL_GPIO_Init(GPIOA, &analog);
    dma(&adc_in, DMA1_Channel5, DMA_REQUEST_ADC1, DMA_PERIPH_TO_MEMORY, true);
    __HAL_LINKDMA(&adc, DMA_Handle, adc_in);
    adc.Instance = ADC1;
    adc.Init.ClockPrescaler = ADC_CLOCK_SYNC_PCLK_DIV2;
    adc.Init.ScanConvMode = ADC_SCAN_ENABLE;
    adc.Init.EOCSelection = ADC_EOC_SEQ_CONV;
    adc.Init.NbrOfConversion = 2;
    adc.Init.ExternalTrigConv = ADC_SOFTWARE_START;
    adc.Init.Overrun = ADC_OVR_DATA_OVERWRITTEN;
    adc.Init.SamplingTimeCommon1 = ADC_SAMPLETIME_160CYCLES_5;
    adc.Init.SamplingTimeCommon2 = ADC_SAMPLETIME_160CYCLES_5;
    TRY(HAL_ADC_Init(&adc));
    TRY(HAL_ADCEx_Calibration_Start(&adc));
    ADC_ChannelConfTypeDef ch = {ADC_CHANNEL_5, ADC_REGULAR_RANK_1, ADC_SAMPLINGTIME_COMMON_1};
    TRY(HAL_ADC_ConfigChannel(&adc, &ch));
    ch.Channel = ADC_CHANNEL_VREFINT;
    ch.Rank = ADC_REGULAR_RANK_2;
    TRY(HAL_ADC_ConfigChannel(&adc, &ch));
    TRY(HAL_ADC_Start_DMA(&adc, (uint32_t *)scan, 2));
    HAL_Delay(1);
    num("scan", scan[0]);
    num("supply", (int)__HAL_ADC_CALC_VREFANALOG_VOLTAGE(scan[1], ADC_RESOLUTION_12B));

    __HAL_RCC_TIM3_CLK_ENABLE();
    pins(GPIOA, GPIO_PIN_6, GPIO_AF1_TIM3, GPIO_MODE_AF_PP);
    tim.Instance = TIM3;
    tim.Init.Period = 6399; /* 10 kHz */
    TRY(HAL_TIM_PWM_Init(&tim));
    TIM_OC_InitTypeDef oc = {.OCMode = TIM_OCMODE_PWM1, .Pulse = 1600};
    TRY(HAL_TIM_PWM_ConfigChannel(&tim, &oc, TIM_CHANNEL_1));
    TRY(HAL_TIM_PWM_Start(&tim, TIM_CHANNEL_1));

    enum { PAGE = 31, SETTINGS = 0x0800f800 };
    if (*(volatile uint64_t *)SETTINGS != 0x8877665544332211ull) {
        FLASH_EraseInitTypeDef er = {
            .TypeErase = FLASH_TYPEERASE_PAGES, .Banks = FLASH_BANK_1, .Page = PAGE, .NbPages = 1};
        uint32_t error = 0;
        TRY(HAL_FLASH_Unlock());
        TRY(HAL_FLASHEx_Erase(&er, &error));
        TRY(HAL_FLASH_Program(FLASH_TYPEPROGRAM_DOUBLEWORD, SETTINGS, 0x8877665544332211ull));
        /* What is not erased cannot be written again. */
        num("again", HAL_FLASH_Program(FLASH_TYPEPROGRAM_DOUBLEWORD, SETTINGS, 0x1111111111111111ull));
        TRY(HAL_FLASH_Lock());
    }
    num("kept", *(volatile uint64_t *)SETTINGS == 0x8877665544332211ull && *(volatile uint32_t *)(SETTINGS + 8) == ~0u);
}
static void own_goes_on(void) {}
#else
static UART_HandleTypeDef low;
static FDCAN_HandleTypeDef can;
static volatile int frames;
void I2C1_EV_IRQHandler(void) {
    HAL_I2C_EV_IRQHandler(&i2c);
}
void I2C1_ER_IRQHandler(void) {
    HAL_I2C_ER_IRQHandler(&i2c);
}
void FDCAN1_IT0_IRQHandler(void) {
    HAL_FDCAN_IRQHandler(&can);
}
void DMA1_Channel1_IRQHandler(void) {
    HAL_DMA_IRQHandler(&spi_out);
}
void DMA1_Channel2_IRQHandler(void) {
    HAL_DMA_IRQHandler(&spi_in);
}
void DMA1_Channel3_IRQHandler(void) {
    HAL_DMA_IRQHandler(&uart_out);
}
void DMA1_Channel4_IRQHandler(void) {
    HAL_DMA_IRQHandler(&i2c_in);
}
void HAL_FDCAN_RxFifo0Callback(FDCAN_HandleTypeDef *h, uint32_t what) {
    (void)h;
    (void)what;
    frames++;
}
static const uint8_t interrupts[] = {USART1_IRQn,        I2C1_EV_IRQn,       I2C1_ER_IRQn,
                                     SPI1_IRQn,          FDCAN1_IT0_IRQn,    DMA1_Channel1_IRQn,
                                     DMA1_Channel2_IRQn, DMA1_Channel3_IRQn, DMA1_Channel4_IRQn};

static void clocks(void) {
    __HAL_RCC_PWR_CLK_ENABLE();
    __HAL_RCC_SYSCFG_CLK_ENABLE();
    HAL_PWREx_DisableUCPDDeadBattery(); /* as ST's tool writes it: else PB4 is pulled down while PA10 is high */
    TRY(HAL_PWREx_ControlVoltageScaling(PWR_REGULATOR_VOLTAGE_SCALE1_BOOST));
    RCC_OscInitTypeDef o = {.OscillatorType = RCC_OSCILLATORTYPE_HSE,
                            .HSEState = RCC_HSE_ON,
                            .PLL = {.PLLState = RCC_PLL_ON,
                                    .PLLSource = RCC_PLLSOURCE_HSE,
                                    .PLLM = RCC_PLLM_DIV1,
                                    .PLLN = 40,
                                    .PLLP = RCC_PLLP_DIV2,
                                    .PLLQ = RCC_PLLQ_DIV4,
                                    .PLLR = RCC_PLLR_DIV2}};
    while (HAL_RCC_OscConfig(&o) != HAL_OK) {
    }
    RCC_ClkInitTypeDef k = {.ClockType =
                                RCC_CLOCKTYPE_HCLK | RCC_CLOCKTYPE_SYSCLK | RCC_CLOCKTYPE_PCLK1 | RCC_CLOCKTYPE_PCLK2,
                            .SYSCLKSource = RCC_SYSCLKSOURCE_PLLCLK,
                            .AHBCLKDivider = RCC_SYSCLK_DIV1,
                            .APB1CLKDivider = RCC_HCLK_DIV1,
                            .APB2CLKDivider = RCC_HCLK_DIV1};
    while (HAL_RCC_ClockConfig(&k, FLASH_LATENCY_8) != HAL_OK) {
    }
    RCC_PeriphCLKInitTypeDef p = {.PeriphClockSelection = RCC_PERIPHCLK_FDCAN,
                                  .FdcanClockSelection = RCC_FDCANCLKSOURCE_PLL}; /* 80 MHz */
    while (HAL_RCCEx_PeriphCLKConfig(&p) != HAL_OK) {
    }
    __HAL_RCC_DMAMUX1_CLK_ENABLE();
    __HAL_RCC_USART3_CLK_ENABLE();
    __HAL_RCC_I2C1_CLK_ENABLE();
}

static void select_lines(void) {
    pins(GPIOB, GPIO_PIN_12 | GPIO_PIN_13 | GPIO_PIN_14 | GPIO_PIN_15, GPIO_AF5_SPI2, GPIO_MODE_AF_PP);
}
static void bus_pins(void) {
    pins(GPIOA, GPIO_PIN_15, GPIO_AF4_I2C1, GPIO_MODE_AF_OD);
    pins(GPIOB, GPIO_PIN_7, GPIO_AF4_I2C1, GPIO_MODE_AF_OD);
}

/* LPUART1 hears itself, with nine bits of which one is for parity. */
static void low_works(void) {
    uint8_t back[6] = {0};
    __HAL_RCC_LPUART1_CLK_ENABLE();
    pins(GPIOA, GPIO_PIN_2 | GPIO_PIN_3, GPIO_AF12_LPUART1, GPIO_MODE_AF_PP);
    settings(&low, LPUART1, 115200);
    low.Init.WordLength = UART_WORDLENGTH_9B;
    low.Init.Parity = UART_PARITY_EVEN;
    TRY(HAL_UART_Init(&low));
    TRY(HAL_UARTEx_EnableFifoMode(&low));
    TRY(HAL_UART_Transmit(&low, (const uint8_t *)"itself", sizeof back, 10));
    TRY(HAL_UART_Receive(&low, back, sizeof back, 10));
    num("lpuart", same(back, (const uint8_t *)"itself", sizeof back));
}

/* 80 MHz in bits of 80, and of 20 for the data: 1 and 4 Mbit/s */
static void can_works(void) {
    static uint8_t data[13];
    __HAL_RCC_FDCAN_CLK_ENABLE();
    pins(GPIOA, GPIO_PIN_11 | GPIO_PIN_12, GPIO_AF9_FDCAN1, GPIO_MODE_AF_PP);
    can.Instance = FDCAN1;
    can.Init.ClockDivider = FDCAN_CLOCK_DIV1;
    can.Init.FrameFormat = FDCAN_FRAME_FD_BRS;
    can.Init.Mode = FDCAN_MODE_NORMAL;
    can.Init.AutoRetransmission = ENABLE;
    can.Init.ProtocolException = ENABLE;
    can.Init.NominalPrescaler = 1;
    can.Init.NominalSyncJumpWidth = 16;
    can.Init.NominalTimeSeg1 = 63;
    can.Init.NominalTimeSeg2 = 16;
    can.Init.DataPrescaler = 1;
    can.Init.DataSyncJumpWidth = 4;
    can.Init.DataTimeSeg1 = 15;
    can.Init.DataTimeSeg2 = 4;
    can.Init.StdFiltersNbr = 1;
    TRY(HAL_FDCAN_Init(&can));
    FDCAN_FilterTypeDef some = {.IdType = FDCAN_STANDARD_ID,
                                .FilterType = FDCAN_FILTER_MASK,
                                .FilterConfig = FDCAN_FILTER_TO_RXFIFO0,
                                .FilterID1 = 0x120,
                                .FilterID2 = 0x7f0};
    TRY(HAL_FDCAN_ConfigFilter(&can, &some));
    TRY(HAL_FDCAN_ConfigGlobalFilter(&can, FDCAN_REJECT, FDCAN_REJECT, FDCAN_FILTER_REMOTE, FDCAN_FILTER_REMOTE));
    TRY(HAL_FDCAN_ConfigTxDelayCompensation(&can, 15, 0));
    TRY(HAL_FDCAN_EnableTxDelayCompensation(&can));
    TRY(HAL_FDCAN_ActivateNotification(&can, FDCAN_IT_RX_FIFO0_NEW_MESSAGE, 0));
    TRY(HAL_FDCAN_Start(&can));
    for (int i = 0; i < 13; i++)
        data[i] = (uint8_t)('A' + i);
    FDCAN_TxHeaderTypeDef h = {.Identifier = 0x456,
                               .IdType = FDCAN_STANDARD_ID,
                               .DataLength = FDCAN_DLC_BYTES_12,
                               .BitRateSwitch = FDCAN_BRS_ON,
                               .FDFormat = FDCAN_FD_CAN};
    TRY(HAL_FDCAN_AddMessageToTxFifoQ(&can, &h, data));
    h.Identifier = 0x12345678;
    h.IdType = FDCAN_EXTENDED_ID;
    h.DataLength = FDCAN_DLC_BYTES_3;
    h.BitRateSwitch = FDCAN_BRS_OFF;
    h.FDFormat = FDCAN_CLASSIC_CAN;
    TRY(HAL_FDCAN_AddMessageToTxFifoQ(&can, &h, data + 1));
    num("can-queued", 3 - (int)HAL_FDCAN_GetTxFifoFreeLevel(&can));
    HAL_Delay(2);
    num("can-left", 3 - (int)HAL_FDCAN_GetTxFifoFreeLevel(&can));
}
static void own_works(void) {
    low_works();
    can_works();
}

/* What the node on the bus sends has twelve times the same character and changes its rate for the data. */
static void own_goes_on(void) {
    while (HAL_FDCAN_GetRxFifoFillLevel(&can, FDCAN_RX_FIFO0)) {
        static uint8_t data[64];
        FDCAN_RxHeaderTypeDef h;
        TRY(HAL_FDCAN_GetRxMessage(&can, FDCAN_RX_FIFO0, &h, data));
        num("can-identifier", (int)h.Identifier);
        num("can-length", (int)h.DataLength); /* the library counts in codes */
        num("can-fast", h.BitRateSwitch == FDCAN_BRS_ON && h.FDFormat == FDCAN_FD_CAN);
        num("can-first", data[0]);
        FDCAN_ErrorCountersTypeDef errors;
        TRY(HAL_FDCAN_GetErrorCounters(&can, &errors));
        num("can-errors", (int)(errors.TxErrorCnt + errors.RxErrorCnt));
        num("can-calls", frames);
    }
}
#endif

/* A line goes out by DMA through the FIFO; what comes later is taken by interrupts. */
static void serial(void) {
    static const uint8_t hello[] = "hello\n";
    static uint8_t line[21];
    __HAL_RCC_USART1_CLK_ENABLE();
    pins(PORT_PINS, GPIO_MODE_AF_PP);
    settings(&uart, PORT, 115200);
    TRY(HAL_UART_Init(&uart));
    TRY(HAL_UARTEx_SetTxFifoThreshold(&uart, UART_TXFIFO_THRESHOLD_1_8));
    TRY(HAL_UARTEx_SetRxFifoThreshold(&uart, UART_RXFIFO_THRESHOLD_1_2));
    TRY(HAL_UARTEx_EnableFifoMode(&uart));
    dma(&uart_out, DMA1_Channel3, DMA_REQUEST_USART1_TX, DMA_MEMORY_TO_PERIPH, false);
    __HAL_LINKDMA(&uart, hdmatx, uart_out);
    TRY(HAL_UART_Transmit_DMA(&uart, hello, sizeof hello - 1));
    HAL_Delay(2);
    num("uart-dma", HAL_UART_GetState(&uart) == HAL_UART_STATE_READY);
    TRY(HAL_UART_Receive_IT(&uart, line, sizeof line - 1));
}

/* One wire at 1 Mbit/s: the part on it hears and answers. */
static void wire_works(void) {
    uint8_t got[5] = {0};
    pins(WIRE_PINS, GPIO_MODE_AF_OD);
    settings(&wire, WIRE, 1000000);
    TRY(HAL_HalfDuplex_Init(&wire));
    TRY(HAL_HalfDuplex_EnableTransmitter(&wire));
    TRY(HAL_UART_Transmit(&wire, (const uint8_t *)"ask", 3, 10));
    TRY(HAL_HalfDuplex_EnableReceiver(&wire));
    TRY(HAL_UART_Receive(&wire, got, sizeof got, 60));
    num("wire", same(got, (const uint8_t *)"reply", sizeof got));
}

static void chosen(bool on) {
    HAL_GPIO_WritePin(GPIOB, GPIO_PIN_0, on ? GPIO_PIN_RESET : GPIO_PIN_SET);
}
/* The part on each bus answers a word with the one before it. */
static void spi_works(void) {
    static uint8_t send[12] = {0x12, 0x34, 0x56, 0x78, 0x9a, 0xbc, 0xde, 0xf0, 1, 2, 3, 4}, got[12];
    __HAL_RCC_SPI1_CLK_ENABLE();
    chosen(false);
    pins(GPIOB, GPIO_PIN_0, 0, GPIO_MODE_OUTPUT_PP);
    pins(SPI1_PINS, GPIO_MODE_AF_PP);
    spi.Instance = SPI1;
    spi.Init.Mode = SPI_MODE_MASTER;
    spi.Init.Direction = SPI_DIRECTION_2LINES;
    spi.Init.DataSize = SPI_DATASIZE_8BIT;
    spi.Init.CLKPolarity = SPI_POLARITY_LOW;
    spi.Init.CLKPhase = SPI_PHASE_1EDGE;
    spi.Init.NSS = SPI_NSS_SOFT;
    spi.Init.NSSPMode = SPI_NSS_PULSE_ENABLE; /* as STM32CubeMX writes it for this phase */
    spi.Init.BaudRatePrescaler = SPI_BAUDRATEPRESCALER_64;
    TRY(HAL_SPI_Init(&spi));
    chosen(true);
    TRY(HAL_SPI_TransmitReceive(&spi, send, got, 5, 10));
    chosen(false);
    num("spi", same(got + 1, send, 4));

    dma(&spi_out, DMA1_Channel1, DMA_REQUEST_SPI1_TX, DMA_MEMORY_TO_PERIPH, false);
    dma(&spi_in, DMA1_Channel2, DMA_REQUEST_SPI1_RX, DMA_PERIPH_TO_MEMORY, false);
    __HAL_LINKDMA(&spi, hdmatx, spi_out);
    __HAL_LINKDMA(&spi, hdmarx, spi_in);
    clear(got, sizeof got);
    chosen(true);
    TRY(HAL_SPI_TransmitReceive_DMA(&spi, send, got, sizeof send));
    bool all = comes(&spi_done);
    chosen(false);
    num("spi-dma", all && same(got + 1, send, sizeof send - 1));

    clear(got, sizeof got);
    spi_done = false;
    chosen(true);
    TRY(HAL_SPI_TransmitReceive_IT(&spi, send + 6, got, 6));
    all = comes(&spi_done);
    chosen(false);
    num("spi-interrupts", all && same(got + 1, send + 6, 5));

    /* Sixteen bits in mode 3 with the select line of the block itself */
    uint16_t words[2] = {0x8001, 0x1234}, back[2] = {0};
    __HAL_RCC_SPI2_CLK_ENABLE();
    select_lines();
    wide.Instance = SPI2;
    wide.Init = spi.Init;
    wide.Init.DataSize = SPI_DATASIZE_16BIT;
    wide.Init.CLKPolarity = SPI_POLARITY_HIGH;
    wide.Init.CLKPhase = SPI_PHASE_2EDGE;
    wide.Init.NSS = SPI_NSS_HARD_OUTPUT;
    wide.Init.NSSPMode = SPI_NSS_PULSE_DISABLE;
    TRY(HAL_SPI_Init(&wide));
    TRY(HAL_SPI_TransmitReceive(&wide, (uint8_t *)words, (uint8_t *)back, 2, 10));
    __HAL_SPI_DISABLE(&wide);
    num("spi-wide", back[1] == words[0]);
}

/* A memory that holds the complement of each place as long as nobody has written to it */
static void i2c_works(void) {
    static const uint8_t fresh[3] = {0xef, 0xee, 0xed};
    static uint8_t some[3] = {0x11, 0x22, 0x33};
    static uint8_t got[4];
    bus_pins();
    i2c.Instance = BUS;
    i2c.Init.Timing = TIMING;
    i2c.Init.AddressingMode = I2C_ADDRESSINGMODE_7BIT;
    TRY(HAL_I2C_Init(&i2c));
    TRY(HAL_I2C_Mem_Read(&i2c, MEMORY, 0x10, I2C_MEMADD_SIZE_8BIT, got, 3, 20));
    num("i2c-reads", same(got, fresh, 3));
    TRY(HAL_I2C_Mem_Write(&i2c, MEMORY, 0x10, I2C_MEMADD_SIZE_8BIT, some, 3, 20));
    dma(&i2c_in, DMA1_Channel4, BUS_READS, DMA_PERIPH_TO_MEMORY, false);
    __HAL_LINKDMA(&i2c, hdmarx, i2c_in);
    clear(got, sizeof got);
    TRY(HAL_I2C_Mem_Read_DMA(&i2c, MEMORY, 0x10, I2C_MEMADD_SIZE_8BIT, got, 4));
    num("i2c-dma", comes(&i2c_done) && same(got, some, 3) && got[3] == 0xec);
    clear(got, sizeof got);
    i2c_done = false;
    TRY(HAL_I2C_Mem_Read_IT(&i2c, MEMORY, 0x11, I2C_MEMADD_SIZE_8BIT, got, 2));
    num("i2c-interrupts", comes(&i2c_done) && same(got, some + 1, 2) && !got[2]);
    num("i2c-there", HAL_I2C_IsDeviceReady(&i2c, MEMORY, 2, 20));
    num("i2c-nobody", HAL_I2C_IsDeviceReady(&i2c, NOBODY, 2, 20));
}

/* CRC-32/MPEG-2, whose published check value is 0x0376e6e7 */
static void crc_works(void) {
    static CRC_HandleTypeDef crc;
    __HAL_RCC_CRC_CLK_ENABLE();
    crc.Instance = CRC;
    crc.Init.DefaultPolynomialUse = DEFAULT_POLYNOMIAL_ENABLE;
    crc.Init.DefaultInitValueUse = DEFAULT_INIT_VALUE_ENABLE;
    crc.InputDataFormat = CRC_INPUTDATA_FORMAT_BYTES;
    TRY(HAL_CRC_Init(&crc));
    num("crc", (int)HAL_CRC_Calculate(&crc, (uint32_t *)"123456789", 9));
}

/* The first ten numbers, all of which differ */
static void rng_works(void) {
#ifdef RNG
    static RNG_HandleTypeDef rng;
    RCC_OscInitTypeDef o = {.OscillatorType = RCC_OSCILLATORTYPE_HSI48, .HSI48State = RCC_HSI48_ON};
    TRY(HAL_RCC_OscConfig(&o));
    __HAL_RCC_RNG_CLK_ENABLE();
    rng.Instance = RNG;
    rng.Init.ClockErrorDetection = RNG_CED_ENABLE;
    TRY(HAL_RNG_Init(&rng));
    uint32_t got[10];
    int differ = 0;
    for (int i = 0; i < 10; i++) {
        TRY(HAL_RNG_GenerateRandomNumber(&rng, &got[i]));
        for (int k = 0; k < i; k++)
            differ += got[i] != got[k];
    }
    num("random", differ);
#endif
}

/* Words that outlast a reset, as programs leave them for their loader */
static void leaves(void) {
    RTC_HandleTypeDef clock = CLOCK;
    HAL_PWR_EnableBkUpAccess();
    __HAL_RCC_RTCAPB_CLK_ENABLE();
    for (uint32_t i = 0; i < WORDS; i++)
        HAL_RTCEx_BKUPWrite(&clock, i, 0xb007u << 16 | i);
}
static void finds(void) {
    RTC_HandleTypeDef clock = CLOCK;
    __HAL_RCC_RTCAPB_CLK_ENABLE();
    int found = 0;
    for (uint32_t i = 0; i < WORDS; i++)
        found += HAL_RTCEx_BKUPRead(&clock, i) == (0xb007u << 16 | i);
    num("found", found);
}

int main(void) {
    HAL_Init();
    clocks();
    __HAL_RCC_GPIOA_CLK_ENABLE();
    __HAL_RCC_GPIOB_CLK_ENABLE();
    __HAL_RCC_DMA1_CLK_ENABLE();
    for (unsigned i = 0; i < sizeof interrupts; i++)
        HAL_NVIC_EnableIRQ(interrupts[i]);
    bool bitten = __HAL_RCC_GET_FLAG(RCC_FLAG_IWDGRST), late = __HAL_RCC_GET_FLAG(RCC_FLAG_WWDGRST);
    __HAL_RCC_CLEAR_RESET_FLAGS();
    serial();
    if (!bitten && !late) {
        wire_works();
        spi_works();
        i2c_works();
        crc_works();
        rng_works();
        own_works();
        leaves();
        /* 40 periods of 32 / 32 kHz; it is fed three times before they are over. */
        dog.Instance = IWDG;
        dog.Init.Prescaler = IWDG_PRESCALER_32;
        dog.Init.Window = IWDG_WINDOW_DISABLE;
        dog.Init.Reload = 39;
        TRY(HAL_IWDG_Init(&dog));
        for (int i = 0; i < 3; i++) {
            HAL_Delay(25);
            TRY(HAL_IWDG_Refresh(&dog));
        }
        out("no more\n");
        for (;;) {
        }
    }
    finds();
    if (bitten) {
        __HAL_RCC_WWDG_CLK_ENABLE();
        HAL_NVIC_EnableIRQ(WWDG_IRQn);
        window.Instance = WWDG;
        window.Init.Prescaler = WWDG_PRESCALER_128;
        window.Init.Window = 0x7f;
        window.Init.Counter = 0x48;
        window.Init.EWIMode = WWDG_EWI_ENABLE;
        uint32_t began = HAL_GetTick();
        TRY(HAL_WWDG_Init(&window));
        while (!wakes) {
        }
        num("woken", (int)(HAL_GetTick() - began));
        for (;;) {
        }
    }
    own_works();
    out("ready\n");
    for (;;) {
        own_goes_on();
        if (heard) {
            heard = false;
            num("line", uart.RxXferSize - uart.RxXferCount);
            out("done\n");
        }
    }
}
