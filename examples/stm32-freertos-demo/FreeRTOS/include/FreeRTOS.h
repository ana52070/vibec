/* 演示用的极简 FreeRTOS 替身：只保留示例用到的声明，不是真正的内核。 */
#ifndef FREERTOS_H
#define FREERTOS_H
#include <stdint.h>
#include <stddef.h>
typedef long BaseType_t;
typedef unsigned long UBaseType_t;
typedef uint32_t TickType_t;
#define pdTRUE  1
#define pdFALSE 0
#define pdPASS  pdTRUE
#define portMAX_DELAY 0xFFFFFFFFu
#define portYIELD_FROM_ISR(x) do { if (x) vPortYield(); } while (0)
void vPortYield(void);
#endif
