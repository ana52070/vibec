#pragma once
#include <array>

// 模拟的继电器柜：只记日志，不发网络包
class Relay {
public:
    bool connect();
    bool write(const std::array<int, 4>& registers);
    void allOff();

private:
    bool connected_ = false;
    std::array<int, 4> last_{};
};
