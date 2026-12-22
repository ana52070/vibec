#pragma once
#include <atomic>
#include <chrono>
#include <mutex>
#include <optional>
#include <thread>
#include <vector>

#include "common/logger.h"
#include "sensors/probe.h"

struct Snapshot {
    std::vector<Reading> readings;
    Clock::time_point at{};
};

// Holds the readings of every probe. One thread writes, the main thread reads
class SensorHub {
public:
    explicit SensorHub(int count) {
        for (int i = 0; i < count; ++i) probes_.emplace_back(i);
        table_.readings.resize(count);
        table_.online.resize(count, false);
    }
    ~SensorHub() { stop(); }

    void start() {
        running_ = true;
        thread_ = std::thread([this] { readLoop(); });
    }

    void stop() {
        running_ = false;
        if (thread_.joinable()) thread_.join();
    }

    // A complete and recent set of readings, or nothing. The main loop simply tries again
    std::optional<Snapshot> snapshot(std::chrono::milliseconds max_age) {
        std::unique_lock<std::mutex> lock(mutex_, std::try_to_lock);
        if (!lock.owns_lock()) return std::nullopt;

        for (size_t i = 0; i < table_.readings.size(); ++i) {
            if (!table_.online[i] || table_.readings[i].serial == 0) {
                ++table_.missing;
                return std::nullopt;
            }
        }

        const auto now = Clock::now();
        for (const auto& r : table_.readings) {
            if (now - r.at > max_age) {
                ++table_.stale;
                return std::nullopt;
            }
        }

        Snapshot snap;
        snap.readings = table_.readings;
        snap.at = now;
        return snap;
    }

private:
    void readLoop() {
        while (running_) {
            for (size_t i = 0; i < probes_.size(); ++i) {
                const Reading fresh = probes_[i].latest();
                std::lock_guard<std::mutex> lock(mutex_);
                table_.online[i] = probes_[i].online();
                if (fresh.serial > table_.readings[i].serial) {
                    table_.readings[i] = fresh;
                }
            }
            std::this_thread::sleep_for(std::chrono::milliseconds(50));
        }
        LOG("sensor thread stopped");
    }

    struct Table {
        std::vector<Reading> readings;
        std::vector<bool> online;
        long missing = 0;
        long stale = 0;
    };

    std::vector<Probe> probes_;
    std::mutex mutex_;
    Table table_;
    std::atomic<bool> running_{false};
    std::thread thread_;
};
