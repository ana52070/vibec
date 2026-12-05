/* 时钟初始化：外部 8 MHz 晶振倍频到 72 MHz（演示，省略寄存器细节） */
#include "stm32f10x.h"

void SystemInit(void)
{
    RCC->CR |= 1u << 16;                        /* 打开 HSE */
    while (!(RCC->CR & (1u << 17))) { }
    RCC->CFGR |= (7u << 18) | (1u << 16) | 2u;  /* PLL ×9，系统时钟选 PLL */
}
