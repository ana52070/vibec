#pragma once
#include <algorithm>
#include <cmath>
#include <deque>
#include <vector>

#include "sensors/probe.h"

struct Trend {
    double per_minute = 0;  // Degrees per minute, negative when cooling
    bool sure = false;
};

// Works out whether it is getting warmer or cooler
class TrendTracker {
public:
    Trend update(double average, bool complete) {
        history_.push_back(average);
        if (history_.size() > 120) history_.pop_front();
        double found = slope(history_.size());

        if (std::abs(found - current_.per_minute) < 0.4) {
            current_ = {found, complete && history_.size() > 10};
            pending_ = 0;
            return current_;
        }

        found = slope(std::min<size_t>(history_.size(), 20));

        if (++pending_ >= 3) {
            current_ = {found, complete};
            pending_ = 0;
        } else {
            current_.sure = false;
        }
        return current_;
    }

    void reset() { *this = TrendTracker(); }

private:
    double slope(size_t count) const {
        if (count < 2) return 0;
        const double first = history_[history_.size() - count];
        return (history_.back() - first) / (count - 1) * 60.0;
    }

    std::deque<double> history_;
    Trend current_;
    int pending_ = 0;
};

// How far to open one zone, from 0 to 100. A single bad probe does not matter
inline double opening(const std::vector<Reading>& all, int zone, int zones, double target) {
    std::vector<double> values;
    for (size_t i = 0; i < all.size(); ++i) {
        if (static_cast<int>(i) % zones == zone) values.push_back(all[i].temperature);
    }
    if (values.empty()) return 0;

    std::sort(values.begin(), values.end());
    if (values.size() > 2) {
        values.erase(values.begin());
        values.pop_back();
    }

    const double middle = values[values.size() / 2];
    return std::clamp((middle - target) * 20.0, 0.0, 100.0);
}
