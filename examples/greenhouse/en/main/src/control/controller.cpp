#include "control/controller.h"

#include <array>
#include <cmath>

#include "common/logger.h"

namespace {
// The relay cabinet takes whole numbers from 0 to 1000
std::array<int, 4> toRegisters(const Outputs& o) {
    auto scale = [](double percent) { return static_cast<int>(std::lround(percent * 10)); };
    return {scale(o.fan), scale(o.blind), scale(o.pump), scale(o.lamp)};
}
}  // namespace

void Controller::controlOnce() {
    if (climate_.decide()) {
        const auto outputs = climate_.latest();
        if (!outputs) {
            relay_.allOff();
            return;
        }
        const auto registers = toRegisters(*outputs);
        if (!relay_.write(registers)) LOG("relay write failed");
    } else if (!climate_.latest()) {
        relay_.allOff();
    }
}
