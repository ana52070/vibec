/* 极简替身：任务表与调度入口 */
#include "task.h"
typedef struct { TaskFunction_t fn; void *arg; TickType_t wake; } TCB;
static TCB tcbs[8];
static int ntask;
static volatile TickType_t ticks;
extern void xTimerCreateTimerTask(void);

BaseType_t xTaskCreate(TaskFunction_t fn, const char *name, uint16_t stack, void *arg, UBaseType_t prio, TaskHandle_t *out)
{
    (void)name; (void)stack; (void)prio;
    tcbs[ntask].fn = fn;
    tcbs[ntask].arg = arg;
    if (out) *out = &tcbs[ntask];
    ntask++;
    return pdPASS;
}

void vTaskStartScheduler(void)
{
    xTimerCreateTimerTask();
    for (;;) {
        for (int i = 0; i < ntask; i++)
            if (tcbs[i].wake <= ticks) tcbs[i].fn(tcbs[i].arg);
    }
}

void vTaskDelay(TickType_t t) { (void)t; }
void vPortYield(void) { }
void SysTick_Handler(void) { ticks++; }
