/* 演示用的极简外设库：NVIC */
#include "stm32f10x.h"
static uint32_t grouping;

void NVIC_SetPriorityGrouping(uint32_t group) { grouping = group; }
void NVIC_EnableIRQ(IRQn_Type irq) { (void)irq; (void)grouping; }
