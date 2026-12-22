#pragma once
#include <atomic>
#include <condition_variable>
#include <memory>
#include <mutex>
#include <optional>
#include <queue>
#include <thread>

#include "common/config.h"
#include "control/engine.hpp"
#include "photo/leaf.h"
#include "sensors/sensor_hub.h"

// Each round: take the readings and work out the outputs. Photo analysis is slow and has its own thread
class Climate {
public:
    explicit Climate(const std::string& config_path);
    ~Climate();

    void start();
    bool decide();
    std::optional<Outputs> latest() const;
    double leafHealth() const;

private:
    bool decideZones(const Snapshot& snap);
    void enqueuePhoto(Photo photo);
    void photoWorker();
    void upload(const Snapshot& snap);

    Config config_;
    SensorHub hub_;
    Engine engine_;
    Camera camera_;

    mutable std::mutex result_mutex_;
    std::optional<Outputs> outputs_;
    double leaf_health_ = 1.0;

    std::queue<Photo> photo_queue_;
    std::mutex photo_mutex_;
    std::condition_variable photo_cv_;
    std::atomic<bool> running_{false};
    std::thread photo_thread_;
};
