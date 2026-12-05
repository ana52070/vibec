#ifndef APP_H
#define APP_H
#include "FreeRTOS.h"
#include "queue.h"

extern QueueHandle_t keyQueue;
extern QueueHandle_t rxQueue;
extern volatile uint16_t g_temperature_x10;
extern volatile uint8_t g_alarm;

void led_task(void *arg);
void key_task(void *arg);
void sensor_task(void *arg);
void uart_task(void *arg);
#endif
