#ifndef TASK_H
#define TASK_H
#include "FreeRTOS.h"
typedef void (*TaskFunction_t)(void *);
typedef void *TaskHandle_t;
BaseType_t xTaskCreate(TaskFunction_t fn, const char *name, uint16_t stack, void *arg, UBaseType_t prio, TaskHandle_t *out);
void vTaskStartScheduler(void);
void vTaskDelay(TickType_t ticks);
#endif
