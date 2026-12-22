#pragma once
#include <array>

// A simulated relay cabinet: it logs instead of sending packets
class Relay {
public:
    bool connect();
    bool write(const std::array<int, 4>& registers);
    void allOff();

private:
    bool connected_ = false;
    std::array<int, 4> last_{};
};
