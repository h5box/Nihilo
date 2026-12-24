/* A program on ST's own library, from the clocks to the pulses of a bridge. What it says is held against
 * what the reference manual promises; the library is by people who have never seen our models. */
#include "stm32g4xx_hal.h"
static UART_HandleTypeDef uart;
static TIM_HandleTypeDef tim;
static ADC_HandleTypeDef adc1, adc2;
static CORDIC_HandleTypeDef cordic;
static COMP_HandleTypeDef comp;
static DAC_HandleTypeDef dac1, dac3;
static TIM_HandleTypeDef shaft, meter;
static DMA_HandleTypeDef dma;
static volatile uint16_t scan[4];
#ifdef STM32G474xx
enum { LAST_PAGE = 31, SETTINGS = 0x0800f800 }; /* of bank 1 */
#else
enum { LAST_PAGE = 63, SETTINGS = 0x0801f800 };
#endif
static volatile int injected, broke;
static volatile uint32_t last;
void __libc_init_array(void) {}
void SysTick_Handler(void) {
    HAL_IncTick();
}
void ADC1_2_IRQHandler(void) {
    HAL_ADC_IRQHandler(&adc1);
}
void TIM1_BRK_TIM15_IRQHandler(void) {
    HAL_TIM_IRQHandler(&tim);
}
void HAL_ADCEx_InjectedConvCpltCallback(ADC_HandleTypeDef *h) {
    injected++;
    last = HAL_ADCEx_InjectedGetValue(h, ADC_INJECTED_RANK_1);
}
/* The break stays for as long as the comparator says so, and with it its flag. */
void HAL_TIMEx_BreakCallback(TIM_HandleTypeDef *h) {
    __HAL_TIM_DISABLE_IT(h, TIM_IT_BREAK);
    broke++;
}
static void out(const char *t) {
    while (*t)
        HAL_UART_Transmit(&uart, (const uint8_t *)t++, 1, 10);
}
static void num(const char *name, int v) {
    char b[16];
    int i = 15;
    b[15] = 0;
    unsigned u = v < 0 ? -(unsigned)v : (unsigned)v;
    do
        b[--i] = (char)('0' + u % 10);
    while (u /= 10);
    if (v < 0)
        b[--i] = '-';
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
int main(void) {
    HAL_Init();
    __HAL_RCC_PWR_CLK_ENABLE();
    RCC_OscInitTypeDef o = {0};
    RCC_ClkInitTypeDef k = {0};
    TRY(HAL_PWREx_ControlVoltageScaling(PWR_REGULATOR_VOLTAGE_SCALE1_BOOST));
    o.OscillatorType = RCC_OSCILLATORTYPE_HSI;
    o.HSIState = RCC_HSI_ON;
    o.HSICalibrationValue = RCC_HSICALIBRATION_DEFAULT;
    o.PLL.PLLState = RCC_PLL_ON;
    o.PLL.PLLSource = RCC_PLLSOURCE_HSI;
    o.PLL.PLLM = RCC_PLLM_DIV4;
    o.PLL.PLLN = 85;
    o.PLL.PLLP = RCC_PLLP_DIV2;
    o.PLL.PLLQ = RCC_PLLQ_DIV2;
    o.PLL.PLLR = RCC_PLLR_DIV2;
    TRY(HAL_RCC_OscConfig(&o));
    k.ClockType = 15;
    k.SYSCLKSource = RCC_SYSCLKSOURCE_PLLCLK;
    k.AHBCLKDivider = RCC_SYSCLK_DIV1;
    k.APB1CLKDivider = RCC_HCLK_DIV1;
    k.APB2CLKDivider = RCC_HCLK_DIV1;
    TRY(HAL_RCC_ClockConfig(&k, FLASH_LATENCY_4));
    __HAL_RCC_GPIOA_CLK_ENABLE();
    __HAL_RCC_GPIOB_CLK_ENABLE();
    __HAL_RCC_USART2_CLK_ENABLE();
    __HAL_RCC_TIM1_CLK_ENABLE();
    __HAL_RCC_ADC12_CLK_ENABLE();
    __HAL_RCC_CORDIC_CLK_ENABLE();
    __HAL_RCC_DAC1_CLK_ENABLE();
    __HAL_RCC_DAC3_CLK_ENABLE();
    __HAL_RCC_SYSCFG_CLK_ENABLE();
    pin(GPIOA, GPIO_PIN_2, GPIO_MODE_AF_PP, GPIO_AF7_USART2);
    uart.Instance = USART2;
    uart.Init.BaudRate = 115200;
    uart.Init.WordLength = UART_WORDLENGTH_8B;
    uart.Init.StopBits = UART_STOPBITS_1;
    uart.Init.Parity = UART_PARITY_NONE;
    uart.Init.Mode = UART_MODE_TX;
    uart.Init.OverSampling = UART_OVERSAMPLING_16;
    TRY(HAL_UART_Init(&uart));
    out("hello\n");
    /* CORDIC: sine and cosine of pi/6 */
    cordic.Instance = CORDIC;
    TRY(HAL_CORDIC_Init(&cordic));
    CORDIC_ConfigTypeDef cc = {CORDIC_FUNCTION_COSINE, CORDIC_SCALE_0,  CORDIC_INSIZE_32BITS,    CORDIC_OUTSIZE_32BITS,
                               CORDIC_NBWRITE_1,       CORDIC_NBREAD_2, CORDIC_PRECISION_6CYCLES};
    TRY(HAL_CORDIC_Configure(&cordic, &cc));
    int32_t in = 0x7fffffff / 6, res[2];
    TRY(HAL_CORDIC_Calculate(&cordic, &in, res, 1, 10));
    num("cos", (int)((int64_t)res[0] * 1000000 >> 31));
    num("sin", (int)((int64_t)res[1] * 1000000 >> 31));
    /* Flash: the last page */
    FLASH_EraseInitTypeDef er = {FLASH_TYPEERASE_PAGES, FLASH_BANK_1, LAST_PAGE, 1};
    uint32_t error = 0;
    TRY(HAL_FLASH_Unlock());
    TRY(HAL_FLASHEx_Erase(&er, &error));
    TRY(HAL_FLASH_Program(FLASH_TYPEPROGRAM_DOUBLEWORD, SETTINGS, 0x1122334455667788ull));
    TRY(HAL_FLASH_Lock());
    num("flash", *(volatile uint32_t *)SETTINGS == 0x55667788 && *(volatile uint32_t *)(SETTINGS + 4) == 0x11223344 &&
                     error == 0xffffffff);
    /* DAC1 at PA4, DAC3 inside */
    pin(GPIOA, GPIO_PIN_4, GPIO_MODE_ANALOG, 0);
    pin(GPIOA, GPIO_PIN_1, GPIO_MODE_ANALOG, 0);
    dac1.Instance = DAC1;
    TRY(HAL_DAC_Init(&dac1));
    dac3.Instance = DAC3;
    TRY(HAL_DAC_Init(&dac3));
    DAC_ChannelConfTypeDef dc = {0};
    dc.DAC_HighFrequency = DAC_HIGH_FREQUENCY_INTERFACE_MODE_AUTOMATIC;
    dc.DAC_OutputBuffer = DAC_OUTPUTBUFFER_ENABLE;
    dc.DAC_ConnectOnChipPeripheral = DAC_CHIPCONNECT_EXTERNAL;
    TRY(HAL_DAC_ConfigChannel(&dac1, &dc, DAC_CHANNEL_1));
    dc.DAC_OutputBuffer = DAC_OUTPUTBUFFER_DISABLE;
    dc.DAC_ConnectOnChipPeripheral = DAC_CHIPCONNECT_INTERNAL;
    TRY(HAL_DAC_ConfigChannel(&dac3, &dc, DAC_CHANNEL_1));
    TRY(HAL_DAC_Start(&dac1, DAC_CHANNEL_1));
    TRY(HAL_DAC_Start(&dac3, DAC_CHANNEL_1));
    TRY(HAL_DAC_SetValue(&dac1, DAC_CHANNEL_1, DAC_ALIGN_12B_R, 1000));
    TRY(HAL_DAC_SetValue(&dac3, DAC_CHANNEL_1, DAC_ALIGN_12B_R, 2048));
    /* TIM3 counts the steps of a shaft that PB0 and PB1 turn: 10 forwards, 3 back */
    pin(GPIOB, GPIO_PIN_0 | GPIO_PIN_1, GPIO_MODE_OUTPUT_PP, 0);
    pin(GPIOA, GPIO_PIN_6 | GPIO_PIN_7, GPIO_MODE_AF_PP, GPIO_AF2_TIM3);
    __HAL_RCC_TIM3_CLK_ENABLE();
    shaft.Instance = TIM3;
    shaft.Init.Period = 0xffff;
    TIM_Encoder_InitTypeDef en = {TIM_ENCODERMODE_TI12,
                                  TIM_ICPOLARITY_RISING,
                                  TIM_ICSELECTION_DIRECTTI,
                                  TIM_ICPSC_DIV1,
                                  3,
                                  TIM_ICPOLARITY_RISING,
                                  TIM_ICSELECTION_DIRECTTI,
                                  TIM_ICPSC_DIV1,
                                  3};
    TRY(HAL_TIM_Encoder_Init(&shaft, &en));
    TRY(HAL_TIM_Encoder_Start(&shaft, TIM_CHANNEL_ALL));
    for (int step = 1, at = 1; step <= 13; step++, at += step <= 10 ? 1 : -1) {
        HAL_GPIO_WritePin(GPIOB, GPIO_PIN_0, (at + 1) >> 1 & 1 ? GPIO_PIN_SET : GPIO_PIN_RESET);
        HAL_GPIO_WritePin(GPIOB, GPIO_PIN_1, at >> 1 & 1 ? GPIO_PIN_SET : GPIO_PIN_RESET);
        for (volatile int i = 0; i < 50; i++) {
        }
    }
    num("shaft", (int)__HAL_TIM_GET_COUNTER(&shaft));
    /* ADC2 reads PA4; ADC1 has an injected channel, started by TIM1 */
    adc2.Instance = ADC2;
    adc2.Init.ClockPrescaler = ADC_CLOCK_SYNC_PCLK_DIV4;
    adc2.Init.Resolution = ADC_RESOLUTION_12B;
    adc2.Init.DataAlign = ADC_DATAALIGN_RIGHT;
    adc2.Init.ScanConvMode = ADC_SCAN_DISABLE;
    adc2.Init.EOCSelection = ADC_EOC_SINGLE_CONV;
    adc2.Init.NbrOfConversion = 1;
    adc2.Init.ExternalTrigConv = ADC_SOFTWARE_START;
    adc2.Init.Overrun = ADC_OVR_DATA_OVERWRITTEN;
    TRY(HAL_ADC_Init(&adc2));
    adc1 = adc2;
    adc1.Instance = ADC1;
    adc1.State = 0;
    TRY(HAL_ADC_Init(&adc1));
    TRY(HAL_ADCEx_Calibration_Start(&adc1, ADC_SINGLE_ENDED));
    TRY(HAL_ADCEx_Calibration_Start(&adc2, ADC_SINGLE_ENDED));
    ADC_ChannelConfTypeDef ch = {0};
    ch.Channel = ADC_CHANNEL_17;
    ch.Rank = ADC_REGULAR_RANK_1;
    ch.SamplingTime = ADC_SAMPLETIME_47CYCLES_5;
    ch.SingleDiff = ADC_SINGLE_ENDED;
    ch.OffsetNumber = ADC_OFFSET_NONE;
    TRY(HAL_ADC_ConfigChannel(&adc2, &ch));
    TRY(HAL_ADC_Start(&adc2));
    TRY(HAL_ADC_PollForConversion(&adc2, 10));
    num("pa4", (int)HAL_ADC_GetValue(&adc2));
    ADC_InjectionConfTypeDef ij = {0};
    ij.InjectedChannel = ADC_CHANNEL_2;
    ij.InjectedRank = ADC_INJECTED_RANK_1;
    ij.InjectedSamplingTime = ADC_SAMPLETIME_12CYCLES_5;
    ij.InjectedSingleDiff = ADC_SINGLE_ENDED;
    ij.InjectedOffsetNumber = ADC_OFFSET_NONE;
    ij.InjectedNbrOfConversion = 1;
    ij.ExternalTrigInjecConv = ADC_EXTERNALTRIGINJEC_T1_TRGO;
    ij.ExternalTrigInjecConvEdge = ADC_EXTERNALTRIGINJECCONV_EDGE_RISING;
    TRY(HAL_ADCEx_InjectedConfigChannel(&adc1, &ij));
    HAL_NVIC_SetPriority(ADC1_2_IRQn, 1, 0);
    HAL_NVIC_EnableIRQ(ADC1_2_IRQn);
    /* COMP1: PA1 above DAC3 */
    comp.Instance = COMP1;
    comp.Init.InputPlus = COMP_INPUT_PLUS_IO1;
    comp.Init.InputMinus = COMP_INPUT_MINUS_DAC3_CH1;
    comp.Init.OutputPol = COMP_OUTPUTPOL_NONINVERTED;
    comp.Init.Hysteresis = COMP_HYSTERESIS_20MV;
    comp.Init.BlankingSrce = COMP_BLANKINGSRC_NONE;
    comp.Init.TriggerMode = COMP_TRIGGERMODE_NONE;
    TRY(HAL_COMP_Init(&comp));
    TRY(HAL_COMP_Start(&comp));
    /* TIM1: 20 kHz, centred, two outputs with dead time, tripped by the comparator */
    pin(GPIOA, GPIO_PIN_8, GPIO_MODE_AF_PP, GPIO_AF6_TIM1);
    pin(GPIOB, GPIO_PIN_13, GPIO_MODE_AF_PP, GPIO_AF6_TIM1);
    tim.Instance = TIM1;
    tim.Init.CounterMode = TIM_COUNTERMODE_CENTERALIGNED1;
    tim.Init.Period = 4250;
    tim.Init.RepetitionCounter = 1;
    tim.Init.AutoReloadPreload = TIM_AUTORELOAD_PRELOAD_ENABLE;
    TRY(HAL_TIM_PWM_Init(&tim));
    TIM_MasterConfigTypeDef ma = {TIM_TRGO_UPDATE, TIM_TRGO2_RESET, TIM_MASTERSLAVEMODE_DISABLE};
    TRY(HAL_TIMEx_MasterConfigSynchronization(&tim, &ma));
    TIMEx_BreakInputConfigTypeDef bi = {TIM_BREAKINPUTSOURCE_COMP1, TIM_BREAKINPUTSOURCE_ENABLE,
                                        TIM_BREAKINPUTSOURCE_POLARITY_HIGH};
    TRY(HAL_TIMEx_ConfigBreakInput(&tim, TIM_BREAKINPUT_BRK, &bi));
    TIM_OC_InitTypeDef oc = {0};
    oc.OCMode = TIM_OCMODE_PWM1;
    oc.Pulse = 1700;
    TRY(HAL_TIM_PWM_ConfigChannel(&tim, &oc, TIM_CHANNEL_1));
    TIM_BreakDeadTimeConfigTypeDef bd = {0};
    bd.OffStateRunMode = TIM_OSSR_ENABLE;
    bd.OffStateIDLEMode = TIM_OSSI_ENABLE;
    bd.DeadTime = 85;
    bd.BreakState = TIM_BREAK_ENABLE;
    bd.BreakPolarity = TIM_BREAKPOLARITY_HIGH;
    bd.Break2State = TIM_BREAK2_DISABLE;
    TRY(HAL_TIMEx_ConfigBreakDeadTime(&tim, &bd));
    HAL_NVIC_EnableIRQ(TIM1_BRK_TIM15_IRQn);
    TRY(HAL_ADCEx_InjectedStart_IT(&adc1));
    TRY(HAL_TIM_PWM_Start(&tim, TIM_CHANNEL_1));
    TRY(HAL_TIMEx_PWMN_Start(&tim, TIM_CHANNEL_1));
    __HAL_TIM_CLEAR_FLAG(&tim, TIM_FLAG_BREAK);
    __HAL_TIM_ENABLE_IT(&tim, TIM_IT_BREAK);
    int was = injected;
    HAL_Delay(9);
    num("injected", injected - was);
    num("pa1", (int)last);
    num("broke", broke);
    num("comp", HAL_COMP_GetOutputLevel(&comp) == COMP_OUTPUT_LEVEL_HIGH);
    /* TIM2 measures the pulses at PA8 through PA0, in cycles of 170 MHz */
    __HAL_RCC_TIM2_CLK_ENABLE();
    pin(GPIOA, GPIO_PIN_0, GPIO_MODE_AF_PP, GPIO_AF1_TIM2);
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
    num("period", (int)HAL_TIM_ReadCapturedValue(&meter, TIM_CHANNEL_1));
    num("high", (int)HAL_TIM_ReadCapturedValue(&meter, TIM_CHANNEL_2));
    /* ADC2 scans two inputs twice, and DMA carries the results away */
    __HAL_RCC_DMA1_CLK_ENABLE();
    __HAL_RCC_DMAMUX1_CLK_ENABLE();
    dma.Instance = DMA1_Channel1;
    dma.Init.Request = DMA_REQUEST_ADC2;
    dma.Init.Direction = DMA_PERIPH_TO_MEMORY;
    dma.Init.MemInc = DMA_MINC_ENABLE;
    dma.Init.PeriphDataAlignment = DMA_PDATAALIGN_HALFWORD;
    dma.Init.MemDataAlignment = DMA_MDATAALIGN_HALFWORD;
    dma.Init.Mode = DMA_NORMAL;
    TRY(HAL_DMA_Init(&dma));
    TRY(HAL_ADC_Stop(&adc2));
    __HAL_LINKDMA(&adc2, DMA_Handle, dma);
    adc2.Init.ScanConvMode = ADC_SCAN_ENABLE;
    adc2.Init.NbrOfConversion = 2;
    adc2.Init.ContinuousConvMode = ENABLE;
    TRY(HAL_ADC_Init(&adc2));
    TRY(HAL_ADC_ConfigChannel(&adc2, &ch));
    ch.Channel = ADC_CHANNEL_2;
    ch.Rank = ADC_REGULAR_RANK_2;
    TRY(HAL_ADC_ConfigChannel(&adc2, &ch));
    TRY(HAL_ADC_Start_DMA(&adc2, (uint32_t *)scan, 4));
    HAL_Delay(1);
    num("left", (int)dma.Instance->CNDTR);
    for (int i = 0; i < 4; i++)
        num("scan", scan[i]);
    out("ready\n");
    while (!broke) {
    }
    num("broke", broke);
    num("moe", (TIM1->BDTR & TIM_BDTR_MOE) != 0);
    num("comp", HAL_COMP_GetOutputLevel(&comp) == COMP_OUTPUT_LEVEL_HIGH);
    /* Both converters at one moment, sixteen times each; one channel of the DMA takes the sums. */
    TRY(HAL_ADCEx_InjectedStop_IT(&adc1));
    TRY(HAL_ADC_Stop_DMA(&adc2));
    adc1.Init.OversamplingMode = ENABLE;
    adc1.Init.Oversampling.Ratio = ADC_OVERSAMPLING_RATIO_16;
    adc1.Init.Oversampling.RightBitShift = ADC_RIGHTBITSHIFT_NONE;
    adc1.Init.Oversampling.TriggeredMode = ADC_TRIGGEREDMODE_SINGLE_TRIGGER;
    adc1.Init.Oversampling.OversamplingStopReset = ADC_REGOVERSAMPLING_CONTINUED_MODE;
    TRY(HAL_ADC_Init(&adc1));
    adc2.Init = adc1.Init;
    TRY(HAL_ADC_Init(&adc2));
    ch.Rank = ADC_REGULAR_RANK_1;
    TRY(HAL_ADC_ConfigChannel(&adc1, &ch));
    ch.Channel = ADC_CHANNEL_17;
    TRY(HAL_ADC_ConfigChannel(&adc2, &ch));
    ADC_MultiModeTypeDef multi = {ADC_DUALMODE_REGSIMULT, ADC_DMAACCESSMODE_12_10_BITS, ADC_TWOSAMPLINGDELAY_1CYCLE};
    TRY(HAL_ADCEx_MultiModeConfigChannel(&adc1, &multi));
    TRY(HAL_DMA_DeInit(&dma));
    dma.Init.Request = DMA_REQUEST_ADC1;
    dma.Init.PeriphDataAlignment = DMA_PDATAALIGN_WORD;
    dma.Init.MemDataAlignment = DMA_MDATAALIGN_WORD;
    TRY(HAL_DMA_Init(&dma));
    __HAL_LINKDMA(&adc1, DMA_Handle, dma);
    static volatile uint32_t both;
    TRY(HAL_ADCEx_MultiModeStart_DMA(&adc1, (uint32_t *)&both, 1));
    HAL_Delay(1);
    num("master", (int)(both & 0xffff));
    num("slave", (int)(both >> 16));
    TRY(HAL_ADCEx_MultiModeStop_DMA(&adc1));
    out("done\n");
    for (;;) {
    }
}
