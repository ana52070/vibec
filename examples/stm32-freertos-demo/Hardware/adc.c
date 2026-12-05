#include "stm32f10x.h"
#include "adc.h"

/* ADC1 通道 16 接芯片内部温度传感器，采样时间取最长 239.5 周期 */
void ADC1_Init(void)
{
    RCC->APB2ENR |= RCC_APB2ENR_ADC1EN;
    ADC1->SMPR1 |= 7u << 18;
    ADC1->CR2 |= ADC_CR2_TSVREFE | ADC_CR2_ADON;
}

/* 单次转换，按手册公式换算：T = (1.43 V - Vsense) / 4.3 mV + 25 */
uint16_t ADC1_ReadTemperatureX10(void)
{
    uint32_t mv;
    ADC1->SQR3 = 16;
    ADC1->CR2 |= ADC_CR2_ADON;
    while (!(ADC1->SR & ADC_SR_EOC)) { }
    mv = (ADC1->DR & 0x0FFF) * 3300u / 4096u;
    return (uint16_t)((1430 - (int)mv) * 10 / 43 + 250);
}
