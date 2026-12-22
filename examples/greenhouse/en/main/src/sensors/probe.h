#pragma once
#include <chrono>
#include <cmath>

using Clock = std::chrono::steady_clock;

struct Reading {
    double temperature = 0;
    double humidity = 0;
    long serial = 0;  // Goes up with every read, so we can tell what is new
    Clock::time_point at{};
};

// A simulated probe: the temperature drifts slowly and it drops out now and then
class Probe {
public:
    explicit Probe(int id) : id_(id) {}

    bool online() const { return serial_ % 200 != 199; }

    Reading latest() {
        ++serial_;
        Reading r;
        r.temperature = 24.0 + 3.0 * std::sin(serial_ * 0.01 + id_);
        r.humidity = 65.0 + 8.0 * std::cos(serial_ * 0.008 + id_);
        r.serial = serial_;
        r.at = Clock::now();
        return r;
    }

private:
    int id_;
    long serial_ = 0;
};
