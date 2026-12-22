#pragma once
#include <chrono>
#include <cmath>

using Clock = std::chrono::steady_clock;

struct Reading {
    double temperature = 0;
    double humidity = 0;
    long serial = 0;  // 每读一次加一，用来看是不是新的
    Clock::time_point at{};
};

// 模拟的探头：温度慢慢起伏，偶尔掉线一次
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
