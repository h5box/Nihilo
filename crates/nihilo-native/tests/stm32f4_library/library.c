/* A program on ST's own library for the STM32F405: clocks, buses, converters, a pulse, the flash and both
 * watchdogs. What it says is held against what the parts around it hold and the manual promises; the library
 * is by people who have never seen our models. */
#include "stm32f4xx_hal.h"
#include <stdbool.h>

enum { MEMORY = 0x51 << 1, NOBODY = 0x2c << 1, OWN = 0x33 << 1, SETTINGS = 0x080e0000 };

static UART_HandleTypeDef uart;
static SPI_HandleTypeDef spi;
static I2C_HandleTypeDef i2c, target;
static CAN_HandleTypeDef left, right;
static ADC_HandleTypeDef adc;
static DAC_HandleTypeDef dac;
static TIM_HandleTypeDef tim, meter, beat;
static IWDG_HandleTypeDef dog;
static WWDG_HandleTypeDef window;
static DMA_HandleTypeDef spi_out, spi_in, i2c_out, i2c_in, target_out, adc_in, dac_out;
static volatile bool spi_done, i2c_done, target_done;
static volatile int wakes;

void __libc_init_array(void) {}
void SysTick_Handler(void) {
    HAL_IncTick();
}
void I2C1_EV_IRQHandler(void) {
    HAL_I2C_EV_IRQHandler(&i2c);
}
void I2C1_ER_IRQHandler(void) {
    HAL_I2C_ER_IRQHandler(&i2c);
}
void I2C2_EV_IRQHandler(void) {
    HAL_I2C_EV_IRQHandler(&target);
}
void I2C2_ER_IRQHandler(void) {
    HAL_I2C_ER_IRQHandler(&target);
}
void DMA1_Stream0_IRQHandler(void) {
    HAL_DMA_IRQHandler(&i2c_in);
}
void DMA1_Stream6_IRQHandler(void) {
    HAL_DMA_IRQHandler(&i2c_out);
}
void DMA1_Stream7_IRQHandler(void) {
    HAL_DMA_IRQHandler(&target_out);
}
void DMA2_Stream0_IRQHandler(void) {
    HAL_DMA_IRQHandler(&spi_in);
}
void DMA2_Stream3_IRQHandler(void) {
    HAL_DMA_IRQHandler(&spi_out);
}
void WWDG_IRQHandler(void) {
    HAL_WWDG_IRQHandler(&window);
}
void HAL_SPI_TxRxCpltCallback(SPI_HandleTypeDef *h) {
    (void)h;
    spi_done = true;
}
void HAL_I2C_MemRxCpltCallback(I2C_HandleTypeDef *h) {
    (void)h;
    i2c_done = true;
}
void HAL_I2C_MemTxCpltCallback(I2C_HandleTypeDef *h) {
    (void)h;
    i2c_done = true;
}
void HAL_I2C_SlaveRxCpltCallback(I2C_HandleTypeDef *h) {
    (void)h;
    target_done = true;
}
void HAL_I2C_SlaveTxCpltCallback(I2C_HandleTypeDef *h) {
    (void)h;
    target_done = true;
}
void HAL_WWDG_EarlyWakeupCallback(WWDG_HandleTypeDef *h) {
    (void)h;
    wakes++;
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
static void clear(uint8_t got[8]) {
    for (int i = 0; i < 8; i++)
        got[i] = 0;
}

static void out(const char *t) {
    while (*t)
        HAL_UART_Transmit(&uart, (const uint8_t *)t++, 1, 10);
}
static void num(const char *name, uint32_t v) {
    char b[16];
    int i = 15;
    b[15] = 0;
    do
        b[--i] = (char)('0' + v % 10);
    while (v /= 10);
    out(name);
    out("=");
    out(b + i);
    out("\n");
}
#define TRY(x)                                                                                                         \
    do {                                                                                                               \
        HAL_StatusTypeDef e = (x);                                                                                     \
        if (e != HAL_OK)                                                                                               \
            num(#x, e);                                                                                                \
    } while (0)

static void pin(GPIO_TypeDef *g, uint32_t n, uint32_t mode, uint32_t af) {
    GPIO_InitTypeDef i = {n, mode, GPIO_NOPULL, GPIO_SPEED_FREQ_HIGH, af};
    HAL_GPIO_Init(g, &i);
}
static void dma(DMA_HandleTypeDef *d, DMA_Stream_TypeDef *stream, uint32_t channel, uint32_t direction, bool half) {
    d->Instance = stream;
    d->Init.Channel = channel;
    d->Init.Direction = direction;
    d->Init.MemInc = DMA_MINC_ENABLE;
    d->Init.PeriphDataAlignment = half ? DMA_PDATAALIGN_HALFWORD : DMA_PDATAALIGN_BYTE;
    d->Init.MemDataAlignment = half ? DMA_MDATAALIGN_HALFWORD : DMA_MDATAALIGN_BYTE;
    TRY(HAL_DMA_Init(d));
}

static void clocks(void) {
    RCC_OscInitTypeDef o = {0};
    RCC_ClkInitTypeDef k = {0};
    __HAL_RCC_PWR_CLK_ENABLE();
    __HAL_PWR_VOLTAGESCALING_CONFIG(PWR_REGULATOR_VOLTAGE_SCALE1);
    o.OscillatorType = RCC_OSCILLATORTYPE_HSE;
    o.HSEState = RCC_HSE_ON;
    o.PLL.PLLState = RCC_PLL_ON;
    o.PLL.PLLSource = RCC_PLLSOURCE_HSE;
    o.PLL.PLLM = 8;
    o.PLL.PLLN = 336;
    o.PLL.PLLP = RCC_PLLP_DIV2;
    o.PLL.PLLQ = 7;
    while (HAL_RCC_OscConfig(&o) != HAL_OK) {
    }
    k.ClockType = RCC_CLOCKTYPE_SYSCLK | RCC_CLOCKTYPE_HCLK | RCC_CLOCKTYPE_PCLK1 | RCC_CLOCKTYPE_PCLK2;
    k.SYSCLKSource = RCC_SYSCLKSOURCE_PLLCLK;
    k.AHBCLKDivider = RCC_SYSCLK_DIV1;
    k.APB1CLKDivider = RCC_HCLK_DIV4;
    k.APB2CLKDivider = RCC_HCLK_DIV2;
    while (HAL_RCC_ClockConfig(&k, FLASH_LATENCY_5) != HAL_OK) {
    }
}

static void serial(void) {
    __HAL_RCC_USART2_CLK_ENABLE();
    pin(GPIOA, GPIO_PIN_2, GPIO_MODE_AF_PP, GPIO_AF7_USART2);
    uart.Instance = USART2;
    uart.Init.BaudRate = 115200;
    uart.Init.WordLength = UART_WORDLENGTH_8B;
    uart.Init.StopBits = UART_STOPBITS_1;
    uart.Init.Parity = UART_PARITY_NONE;
    uart.Init.Mode = UART_MODE_TX;
    uart.Init.OverSampling = UART_OVERSAMPLING_16;
    HAL_UART_Init(&uart);
}

/* The part on the bus answers each byte with the one before it. */
static void spi_works(void) {
    static uint8_t send[6] = {0x12, 0x34, 0x56, 0x78, 0x9a, 0xbc}, got[8];
    __HAL_RCC_SPI1_CLK_ENABLE();
    HAL_GPIO_WritePin(GPIOB, GPIO_PIN_0, GPIO_PIN_SET);
    pin(GPIOB, GPIO_PIN_0, GPIO_MODE_OUTPUT_PP, 0);
    pin(GPIOB, GPIO_PIN_3 | GPIO_PIN_4 | GPIO_PIN_5, GPIO_MODE_AF_PP, GPIO_AF5_SPI1);
    spi.Instance = SPI1;
    spi.Init.Mode = SPI_MODE_MASTER;
    spi.Init.Direction = SPI_DIRECTION_2LINES;
    spi.Init.DataSize = SPI_DATASIZE_8BIT;
    spi.Init.CLKPolarity = SPI_POLARITY_LOW;
    spi.Init.CLKPhase = SPI_PHASE_1EDGE;
    spi.Init.NSS = SPI_NSS_SOFT;
    spi.Init.BaudRatePrescaler = SPI_BAUDRATEPRESCALER_128;
    TRY(HAL_SPI_Init(&spi));
    HAL_GPIO_WritePin(GPIOB, GPIO_PIN_0, GPIO_PIN_RESET);
    TRY(HAL_SPI_TransmitReceive(&spi, send, got, sizeof send, 10));
    HAL_GPIO_WritePin(GPIOB, GPIO_PIN_0, GPIO_PIN_SET);
    num("spi", same(got + 1, send, 5));
    dma(&spi_out, DMA2_Stream3, DMA_CHANNEL_3, DMA_MEMORY_TO_PERIPH, false);
    dma(&spi_in, DMA2_Stream0, DMA_CHANNEL_3, DMA_PERIPH_TO_MEMORY, false);
    __HAL_LINKDMA(&spi, hdmatx, spi_out);
    __HAL_LINKDMA(&spi, hdmarx, spi_in);
    HAL_NVIC_EnableIRQ(DMA2_Stream0_IRQn);
    HAL_NVIC_EnableIRQ(DMA2_Stream3_IRQn);
    clear(got);
    HAL_GPIO_WritePin(GPIOB, GPIO_PIN_0, GPIO_PIN_RESET);
    TRY(HAL_SPI_TransmitReceive_DMA(&spi, send, got, sizeof send));
    bool all = comes(&spi_done);
    HAL_GPIO_WritePin(GPIOB, GPIO_PIN_0, GPIO_PIN_SET);
    num("spi-dma", all && same(got + 1, send, 5));
}

/* A memory that holds the complement of each place, and at first nobody has written to it */
static bool holds(const uint8_t *got, uint32_t from, uint32_t n) {
    for (uint32_t i = 0; i < n; i++)
        if (got[i] != (uint8_t) ~(from + i))
            return false;
    return true;
}
static void i2c_works(void) {
    static uint8_t some[5] = {0x11, 0x22, 0x33, 0x44, 0x55};
    static uint8_t got[8];
    __HAL_RCC_I2C1_CLK_ENABLE();
    pin(GPIOB, GPIO_PIN_6 | GPIO_PIN_7, GPIO_MODE_AF_OD, GPIO_AF4_I2C1);
    i2c.Instance = I2C1;
    i2c.Init.ClockSpeed = 400000;
    i2c.Init.DutyCycle = I2C_DUTYCYCLE_2;
    i2c.Init.AddressingMode = I2C_ADDRESSINGMODE_7BIT;
    TRY(HAL_I2C_Init(&i2c));
    /* The library, like the manual, ends a reception of one byte, of two and of more in three ways. */
    uint32_t good = 0;
    for (uint32_t n = 1; n <= 5; n++) {
        clear(got);
        TRY(HAL_I2C_Mem_Read(&i2c, MEMORY, 0x10, I2C_MEMADD_SIZE_8BIT, got, (uint16_t)n, 10));
        good += holds(got, 0x10, n) && !got[n];
    }
    num("i2c-reads", good);
    HAL_NVIC_EnableIRQ(I2C1_EV_IRQn);
    HAL_NVIC_EnableIRQ(I2C1_ER_IRQn);
    good = 0;
    for (uint32_t n = 1; n <= 5; n++) {
        clear(got);
        i2c_done = false;
        TRY(HAL_I2C_Mem_Read_IT(&i2c, MEMORY, 0x20, I2C_MEMADD_SIZE_8BIT, got, (uint16_t)n));
        good += comes(&i2c_done) && holds(got, 0x20, n) && !got[n];
    }
    num("i2c-interrupts", good);
    dma(&i2c_out, DMA1_Stream6, DMA_CHANNEL_1, DMA_MEMORY_TO_PERIPH, false);
    dma(&i2c_in, DMA1_Stream0, DMA_CHANNEL_1, DMA_PERIPH_TO_MEMORY, false);
    __HAL_LINKDMA(&i2c, hdmatx, i2c_out);
    __HAL_LINKDMA(&i2c, hdmarx, i2c_in);
    HAL_NVIC_EnableIRQ(DMA1_Stream0_IRQn);
    HAL_NVIC_EnableIRQ(DMA1_Stream6_IRQn);
    i2c_done = false;
    TRY(HAL_I2C_Mem_Write_DMA(&i2c, MEMORY, 0x40, I2C_MEMADD_SIZE_8BIT, some, sizeof some));
    bool sent = comes(&i2c_done);
    clear(got);
    i2c_done = false;
    TRY(HAL_I2C_Mem_Read_DMA(&i2c, MEMORY, 0x40, I2C_MEMADD_SIZE_8BIT, got, sizeof some));
    num("i2c-dma", sent && comes(&i2c_done) && same(got, some, sizeof some));
    num("i2c-there", HAL_I2C_IsDeviceReady(&i2c, MEMORY, 2, 10));
    num("i2c-nobody", HAL_I2C_IsDeviceReady(&i2c, NOBODY, 2, 10));

    /* I2C2 is a target on the same wires. */
    __HAL_RCC_I2C2_CLK_ENABLE();
    pin(GPIOB, GPIO_PIN_10 | GPIO_PIN_11, GPIO_MODE_AF_OD, GPIO_AF4_I2C2);
    target.Instance = I2C2;
    target.Init = i2c.Init;
    target.Init.OwnAddress1 = OWN;
    TRY(HAL_I2C_Init(&target));
    HAL_NVIC_EnableIRQ(I2C2_EV_IRQn);
    HAL_NVIC_EnableIRQ(I2C2_ER_IRQn);
    clear(got);
    TRY(HAL_I2C_Slave_Receive_IT(&target, got, sizeof some));
    TRY(HAL_I2C_Master_Transmit(&i2c, OWN, some, sizeof some, 10));
    num("target-hears", comes(&target_done) && same(got, some, sizeof some));
    target_done = false;
    clear(got);
    /* With an interrupt for each byte the library leaves the event of an empty DR alone behind the last one. It
     * would call for so long that main(), here the other side, never came to refuse that byte. */
    dma(&target_out, DMA1_Stream7, DMA_CHANNEL_7, DMA_MEMORY_TO_PERIPH, false);
    __HAL_LINKDMA(&target, hdmatx, target_out);
    HAL_NVIC_EnableIRQ(DMA1_Stream7_IRQn);
    TRY(HAL_I2C_Slave_Transmit_DMA(&target, some, sizeof some));
    TRY(HAL_I2C_Master_Receive(&i2c, OWN, got, sizeof some, 10));
    num("target-says", comes(&target_done) && same(got, some, sizeof some));
}

/* The two controllers are the bus. 42 MHz / 6 / (1 + 11 + 2) = 500 kbit/s */
static void can(CAN_HandleTypeDef *h, CAN_TypeDef *unit) {
    h->Instance = unit;
    h->Init.Prescaler = 6;
    h->Init.Mode = CAN_MODE_NORMAL;
    h->Init.SyncJumpWidth = CAN_SJW_1TQ;
    h->Init.TimeSeg1 = CAN_BS1_11TQ;
    h->Init.TimeSeg2 = CAN_BS2_2TQ;
    TRY(HAL_CAN_Init(h));
}
static void can_works(void) {
    __HAL_RCC_CAN1_CLK_ENABLE();
    __HAL_RCC_CAN2_CLK_ENABLE();
    pin(GPIOA, GPIO_PIN_11 | GPIO_PIN_12, GPIO_MODE_AF_PP, GPIO_AF9_CAN1);
    pin(GPIOB, GPIO_PIN_12 | GPIO_PIN_13, GPIO_MODE_AF_PP, GPIO_AF9_CAN2);
    can(&left, CAN1);
    can(&right, CAN2);
    CAN_FilterTypeDef all = {0};
    all.FilterBank = 14;
    all.SlaveStartFilterBank = 14;
    all.FilterScale = CAN_FILTERSCALE_32BIT;
    all.FilterActivation = CAN_FILTER_ENABLE;
    TRY(HAL_CAN_ConfigFilter(&right, &all));
    TRY(HAL_CAN_Start(&left));
    TRY(HAL_CAN_Start(&right));
    CAN_TxHeaderTypeDef h = {0x123, 0, CAN_ID_STD, CAN_RTR_DATA, 4, DISABLE};
    uint32_t box;
    uint8_t got[8] = {0};
    TRY(HAL_CAN_AddTxMessage(&left, &h, (const uint8_t *)"four", &box));
    HAL_Delay(2);
    num("can-waiting", HAL_CAN_GetRxFifoFillLevel(&right, CAN_RX_FIFO0));
    CAN_RxHeaderTypeDef r = {0};
    TRY(HAL_CAN_GetRxMessage(&right, CAN_RX_FIFO0, &r, got));
    num("can-identifier", r.StdId);
    num("can", r.DLC == 4 && same(got, (const uint8_t *)"four", 4) && !HAL_CAN_IsTxMessagePending(&left, box));
}

static void adc_works(void) {
    static volatile uint16_t scan[4];
    __HAL_RCC_ADC1_CLK_ENABLE();
    pin(GPIOA, GPIO_PIN_1, GPIO_MODE_ANALOG, 0);
    dma(&adc_in, DMA2_Stream4, DMA_CHANNEL_0, DMA_PERIPH_TO_MEMORY, true);
    __HAL_LINKDMA(&adc, DMA_Handle, adc_in);
    adc.Instance = ADC1;
    adc.Init.ClockPrescaler = ADC_CLOCK_SYNC_PCLK_DIV4;
    adc.Init.Resolution = ADC_RESOLUTION_12B;
    adc.Init.DataAlign = ADC_DATAALIGN_RIGHT;
    adc.Init.ScanConvMode = ENABLE;
    adc.Init.ContinuousConvMode = ENABLE;
    adc.Init.NbrOfConversion = 2;
    adc.Init.ExternalTrigConv = ADC_SOFTWARE_START;
    TRY(HAL_ADC_Init(&adc));
    ADC_ChannelConfTypeDef ch = {ADC_CHANNEL_1, 1, ADC_SAMPLETIME_480CYCLES, 0};
    TRY(HAL_ADC_ConfigChannel(&adc, &ch));
    ch.Channel = ADC_CHANNEL_VREFINT;
    ch.Rank = 2;
    TRY(HAL_ADC_ConfigChannel(&adc, &ch));
    TRY(HAL_ADC_Start_DMA(&adc, (uint32_t *)scan, 4));
    HAL_Delay(1);
    for (int i = 0; i < 4; i++)
        num("scan", scan[i]);
}

/* The converter to analog at PA4, which the other one reads there: a single value, and a table by DMA that TIM6 puts
 * out in steps of a millisecond. */
static uint32_t level(void) {
    TRY(HAL_ADC_Start(&adc));
    TRY(HAL_ADC_PollForConversion(&adc, 10));
    return HAL_ADC_GetValue(&adc);
}
static void dac_works(void) {
    static const uint16_t steps[4] = {0x200, 0x600, 0xa00, 0xe00};
    __HAL_RCC_DAC_CLK_ENABLE();
    __HAL_RCC_TIM6_CLK_ENABLE();
    pin(GPIOA, GPIO_PIN_4, GPIO_MODE_ANALOG, 0);
    TRY(HAL_ADC_Stop_DMA(&adc));
    adc.Init.ScanConvMode = DISABLE;
    adc.Init.ContinuousConvMode = DISABLE;
    adc.Init.NbrOfConversion = 1;
    TRY(HAL_ADC_Init(&adc));
    ADC_ChannelConfTypeDef ch = {ADC_CHANNEL_4, 1, ADC_SAMPLETIME_480CYCLES, 0};
    TRY(HAL_ADC_ConfigChannel(&adc, &ch));
    dac.Instance = DAC;
    TRY(HAL_DAC_Init(&dac));
    DAC_ChannelConfTypeDef way = {DAC_TRIGGER_NONE, DAC_OUTPUTBUFFER_ENABLE};
    TRY(HAL_DAC_ConfigChannel(&dac, &way, DAC_CHANNEL_1));
    TRY(HAL_DAC_Start(&dac, DAC_CHANNEL_1));
    TRY(HAL_DAC_SetValue(&dac, DAC_CHANNEL_1, DAC_ALIGN_12B_R, 1000));
    HAL_Delay(1);
    num("dac", level());
    TRY(HAL_DAC_Stop(&dac, DAC_CHANNEL_1));
    way.DAC_Trigger = DAC_TRIGGER_T6_TRGO;
    TRY(HAL_DAC_ConfigChannel(&dac, &way, DAC_CHANNEL_1));
    beat.Instance = TIM6;
    beat.Init.Prescaler = 83;
    beat.Init.Period = 999;
    TRY(HAL_TIM_Base_Init(&beat));
    TIM_MasterConfigTypeDef tells = {TIM_TRGO_UPDATE, TIM_MASTERSLAVEMODE_DISABLE};
    TRY(HAL_TIMEx_MasterConfigSynchronization(&beat, &tells));
    dac_out.Init.Mode = DMA_CIRCULAR;
    dma(&dac_out, DMA1_Stream5, DMA_CHANNEL_7, DMA_MEMORY_TO_PERIPH, true);
    __HAL_LINKDMA(&dac, DMA_Handle1, dac_out);
    TRY(HAL_DAC_Start_DMA(&dac, DAC_CHANNEL_1, (const uint32_t *)steps, 4, DAC_ALIGN_12B_R));
    TRY(HAL_TIM_Base_Start(&beat));
    HAL_Delay(4);
    uint32_t got[4], first = 0;
    for (int i = 0; i < 4; i++) {
        for (uint32_t now = HAL_GetTick(); HAL_GetTick() == now;) {
        }
        got[i] = level();
    }
    for (uint32_t i = 1; i < 4; i++)
        first = got[i] < got[first] ? i : first;
    for (uint32_t i = 0; i < 4; i++)
        num("wave", got[(first + i) % 4]);
    num("dac-error", HAL_DAC_GetError(&dac));
    TRY(HAL_DAC_Stop_DMA(&dac, DAC_CHANNEL_1));
}

/* TIM1 makes 20 kHz in the middle of its period, and TIM2 measures them in cycles of 84 MHz. */
static void timers_work(void) {
    __HAL_RCC_TIM1_CLK_ENABLE();
    __HAL_RCC_TIM2_CLK_ENABLE();
    pin(GPIOA, GPIO_PIN_8, GPIO_MODE_AF_PP, GPIO_AF1_TIM1);
    pin(GPIOA, GPIO_PIN_0, GPIO_MODE_AF_PP, GPIO_AF1_TIM2);
    tim.Instance = TIM1;
    tim.Init.CounterMode = TIM_COUNTERMODE_CENTERALIGNED1;
    tim.Init.Period = 4200;
    tim.Init.AutoReloadPreload = TIM_AUTORELOAD_PRELOAD_ENABLE;
    TRY(HAL_TIM_PWM_Init(&tim));
    TIM_OC_InitTypeDef oc = {0};
    oc.OCMode = TIM_OCMODE_PWM1;
    oc.Pulse = 1700;
    TRY(HAL_TIM_PWM_ConfigChannel(&tim, &oc, TIM_CHANNEL_1));
    TRY(HAL_TIM_PWM_Start(&tim, TIM_CHANNEL_1));
    meter.Instance = TIM2;
    meter.Init.Period = 0xffffffff;
    TRY(HAL_TIM_IC_Init(&meter));
    TIM_IC_InitTypeDef ic = {TIM_ICPOLARITY_RISING, TIM_ICSELECTION_DIRECTTI, TIM_ICPSC_DIV1, 0};
    TRY(HAL_TIM_IC_ConfigChannel(&meter, &ic, TIM_CHANNEL_1));
    ic.ICPolarity = TIM_ICPOLARITY_FALLING;
    ic.ICSelection = TIM_ICSELECTION_INDIRECTTI;
    TRY(HAL_TIM_IC_ConfigChannel(&meter, &ic, TIM_CHANNEL_2));
    TIM_SlaveConfigTypeDef sl = {0};
    sl.SlaveMode = TIM_SLAVEMODE_RESET;
    sl.InputTrigger = TIM_TS_TI1FP1;
    sl.TriggerPolarity = TIM_TRIGGERPOLARITY_RISING;
    TRY(HAL_TIM_SlaveConfigSynchro(&meter, &sl));
    TRY(HAL_TIM_IC_Start(&meter, TIM_CHANNEL_1));
    TRY(HAL_TIM_IC_Start(&meter, TIM_CHANNEL_2));
    HAL_Delay(2);
    num("period", HAL_TIM_ReadCapturedValue(&meter, TIM_CHANNEL_1));
    num("high", HAL_TIM_ReadCapturedValue(&meter, TIM_CHANNEL_2));
}

static void flash_works(void) {
    FLASH_EraseInitTypeDef er = {FLASH_TYPEERASE_SECTORS, FLASH_BANK_1, FLASH_SECTOR_11, 1, FLASH_VOLTAGE_RANGE_3};
    uint32_t error = 0;
    TRY(HAL_FLASH_Unlock());
    TRY(HAL_FLASHEx_Erase(&er, &error));
    TRY(HAL_FLASH_Program(FLASH_TYPEPROGRAM_WORD, SETTINGS, 0x55667788));
    TRY(HAL_FLASH_Program(FLASH_TYPEPROGRAM_HALFWORD, SETTINGS + 4, 0x3344));
    TRY(HAL_FLASH_Program(FLASH_TYPEPROGRAM_BYTE, SETTINGS + 6, 0x22));
    TRY(HAL_FLASH_Lock());
    num("flash", error == 0xffffffff);
}

int main(void) {
    HAL_Init();
    clocks();
    __HAL_RCC_GPIOA_CLK_ENABLE();
    __HAL_RCC_GPIOB_CLK_ENABLE();
    __HAL_RCC_DMA1_CLK_ENABLE();
    __HAL_RCC_DMA2_CLK_ENABLE();
    serial();
    bool bitten = __HAL_RCC_GET_FLAG(RCC_FLAG_IWDGRST), late = __HAL_RCC_GET_FLAG(RCC_FLAG_WWDGRST);
    __HAL_RCC_CLEAR_RESET_FLAGS();
    if (!bitten && !late) {
        spi_works();
        i2c_works();
        can_works();
        adc_works();
        dac_works();
        timers_work();
        flash_works();
        /* 40 periods of 32 / 32 kHz; it is fed three times before they are over. */
        dog.Instance = IWDG;
        dog.Init.Prescaler = IWDG_PRESCALER_32;
        dog.Init.Reload = 39;
        TRY(HAL_IWDG_Init(&dog));
        for (int i = 0; i < 3; i++) {
            HAL_Delay(30);
            TRY(HAL_IWDG_Refresh(&dog));
        }
        out("no more\n");
        for (;;) {
        }
    }
    num("kept", *(volatile uint32_t *)SETTINGS == 0x55667788 && *(volatile uint32_t *)(SETTINGS + 4) == 0xff223344);
    if (late) {
        out("done\n");
        for (;;) {
        }
    }
    __HAL_RCC_WWDG_CLK_ENABLE();
    HAL_NVIC_EnableIRQ(WWDG_IRQn);
    window.Instance = WWDG;
    window.Init.Prescaler = WWDG_PRESCALER_8;
    window.Init.Window = 0x7f;
    window.Init.Counter = 0x7f;
    window.Init.EWIMode = WWDG_EWI_ENABLE;
    uint32_t began = HAL_GetTick();
    TRY(HAL_WWDG_Init(&window));
    while (!wakes) {
    }
    began = HAL_GetTick() - began;
    TRY(HAL_WWDG_Refresh(&window)); /* or it bites before this line is out */
    num("woken", began);
    for (;;) {
    }
}
