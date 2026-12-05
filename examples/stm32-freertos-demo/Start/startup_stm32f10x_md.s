; 启动文件（演示节选）：向量表与复位入口
                AREA    RESET, DATA, READONLY
__Vectors       DCD     __initial_sp
                DCD     Reset_Handler
                AREA    |.text|, CODE, READONLY
Reset_Handler   PROC
                IMPORT  SystemInit
                IMPORT  __main
                LDR     R0, =SystemInit
                BLX     R0
                LDR     R0, =__main
                BX      R0
                ENDP
                END
