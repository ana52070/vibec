#include "stm32f10x.h"
#include "key.h"

/* KEY1 = PA0，KEY2 = PA1，上拉输入，按下为低 */
void Key_Init(void)
{
    RCC->APB2ENR |= RCC_APB2ENR_IOPAEN;
    GPIO_InitPin(GPIOA, 0, GPIO_MODE_IN_PU);
    GPIO_InitPin(GPIOA, 1, GPIO_MODE_IN_PU);
}

uint8_t Key_Scan(void)
{
    if (!(GPIOA->IDR & (1u << 0))) return KEY_1;
    if (!(GPIOA->IDR & (1u << 1))) return KEY_2;
    return KEY_NONE;
}
