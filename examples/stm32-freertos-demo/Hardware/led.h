#ifndef LED_H
#define LED_H
#define LED_RUN   0
#define LED_ALARM 1
void LED_Init(void);
void LED_Toggle(int which);
void LED_Set(int which, int on);
#endif
