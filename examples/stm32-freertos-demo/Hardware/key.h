#ifndef KEY_H
#define KEY_H
#include <stdint.h>
#define KEY_NONE 0
#define KEY_1    1
#define KEY_2    2
void Key_Init(void);
uint8_t Key_Scan(void);
#endif
