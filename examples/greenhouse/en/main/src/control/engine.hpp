#pragma once
#include <algorithm>
#include <cmath>
#include <optional>
#include <vector>

#include "common/config.h"
#include "control/trend.hpp"

struct Outputs {
    double fan = 0;
    double blind = 0;
    double pump = 0;
    double lamp = 0;
};

class Smoother {
public:
    double feed(double value) {
        value_ = value_ ? *value_ + (value - *value_) * 0.3 : value;
        return *value_;
    }
    void reset() { value_.reset(); }

private:
    std::optional<double> value_;
};

// The control algorithm. Pure maths, no threads or hardware, so it is easy to test
class Engine {
public:
    explicit Engine(const Config& config) : config_(config) {}

    Outputs step(const std::vector<Reading>& all, Clock::time_point at) {
        const auto readings = dropOutliers(all);

        const bool complete = readings.size() >= 0.9 * config_.probes;

        double sum = 0;
        for (const auto& r : readings) sum += r.temperature;
        const double average = readings.empty() ? config_.temperature : sum / readings.size();
        const Trend trend = trend_.update(average, complete);

        double fan = 0;
        if (trend.sure) {
            const double ahead = config_.temperature - trend.per_minute * 2;
            for (int z = 0; z < config_.zones; ++z) {
                fan = std::max(fan, opening(readings, z, config_.zones, ahead));
            }
        } else {
            fan = last_fan_ + last_speed_;
        }

        Outputs out;
        smooth(out, fan, average, at);
        last_speed_ = std::clamp(out.fan - last_fan_, -5.0, 5.0);
        last_fan_ = out.fan;
        return out;
    }

    void reset() { *this = Engine(config_); }

private:
    static std::vector<Reading> dropOutliers(const std::vector<Reading>& all) {
        std::vector<Reading> good;
        for (const auto& r : all) {
            if (r.temperature > -30 && r.temperature < 70) good.push_back(r);
        }
        return good;
    }

    void smooth(Outputs& out, double fan, double average, Clock::time_point at) {
        if (at - last_at_ > std::chrono::seconds(30)) {
            fan_.reset();
            blind_.reset();
        }
        last_at_ = at;

        const double fan_now = fan_.feed(std::clamp(fan, 0.0, 100.0));
        const double blind_now = blind_.feed(average > config_.temperature ? 100 : 0);

        out = held_;
        if (std::abs(fan_now - held_.fan) < 2.0 && std::abs(blind_now - held_.blind) < 2.0) return;

        held_ = {fan_now, blind_now, fan_now > 60 ? 100.0 : 0.0, average < 18 ? 100.0 : 0.0};
        out = held_;
    }

    Config config_;
    TrendTracker trend_;
    Smoother fan_, blind_;
    Outputs held_;
    double last_fan_ = 0, last_speed_ = 0;
    Clock::time_point last_at_{};
};
