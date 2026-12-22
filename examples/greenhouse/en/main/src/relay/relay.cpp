#include "relay/relay.h"

#include <string>

#include "common/logger.h"

bool Relay::connect() {
    connected_ = true;
    LOG("relay connected");
    return connected_;
}

bool Relay::write(const std::array<int, 4>& registers) {
    if (!connected_) return false;
    if (registers == last_) return true;
    last_ = registers;
    LOG("fan " + std::to_string(registers[0]) + " blind " + std::to_string(registers[1]) +
        " pump " + std::to_string(registers[2]) + " lamp " + std::to_string(registers[3]));
    return true;
}

void Relay::allOff() { write({0, 0, 0, 0}); }
