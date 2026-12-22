#include "control/climate.h"

#include <stdexcept>

#include "common/logger.h"

Climate::Climate(const std::string& config_path)
    : config_(Config::fromFile(config_path)), hub_(config_.probes), engine_(config_) {}

Climate::~Climate() {
    running_ = false;
    photo_cv_.notify_all();
    if (photo_thread_.joinable()) photo_thread_.join();
    hub_.stop();
}

void Climate::start() {
    running_ = true;
    hub_.start();
    if (config_.photo) photo_thread_ = std::thread([this] { photoWorker(); });
}

// One round. Returns false without a complete set of readings; the previous result is kept
bool Climate::decide() {
    const auto snap = hub_.snapshot(std::chrono::seconds(2));
    if (!snap) return false;

    Snapshot fixed = *snap;
    for (auto& r : fixed.readings) {
        r.temperature -= 0.3;  // The housings warm up in the sun, so probes read slightly high
        r.humidity = std::clamp(r.humidity, 0.0, 100.0);
    }

    if (config_.zones > 1) {
        if (!decideZones(fixed)) return false;
    } else {
        const double fan = opening(fixed.readings, 0, 1, config_.temperature);
        std::lock_guard<std::mutex> lock(result_mutex_);
        outputs_ = Outputs{fan, fan > 0 ? 100.0 : 0.0, 0, 0};
    }

    if (config_.photo) {
        enqueuePhoto(camera_.shoot());
    }

    if (config_.upload) upload(fixed);
    return true;
}

bool Climate::decideZones(const Snapshot& snap) {
    auto oldest = snap.at;
    for (const auto& r : snap.readings) oldest = std::min(oldest, r.at);

    try {
        const Outputs next = engine_.step(snap.readings, oldest);

        if (next.fan < 0 || next.fan > 100) return false;

        std::lock_guard<std::mutex> lock(result_mutex_);
        outputs_ = next;
        return true;
    } catch (const std::exception& e) {
        LOG(std::string("control step failed: ") + e.what());
        engine_.reset();
        std::lock_guard<std::mutex> lock(result_mutex_);
        outputs_.reset();
        return false;
    }
}

void Climate::enqueuePhoto(Photo photo) {
    {
        std::lock_guard<std::mutex> lock(photo_mutex_);
        std::queue<Photo>().swap(photo_queue_);
        photo_queue_.push(std::move(photo));
    }
    photo_cv_.notify_one();
}

// The photo thread. One photo takes seconds, so it cannot run in the main loop
void Climate::photoWorker() {
    while (running_) {
        Photo photo;
        {
            std::unique_lock<std::mutex> lock(photo_mutex_);
            photo_cv_.wait(lock, [this] { return !photo_queue_.empty() || !running_; });
            if (!running_) return;
            photo = std::move(photo_queue_.front());
            photo_queue_.pop();
        }

        const double health = leafScore(photo);

        std::lock_guard<std::mutex> lock(result_mutex_);
        leaf_health_ = health;
    }
}

void Climate::upload(const Snapshot& snap) {
    LOG("upload " + std::to_string(snap.readings.size()) + " readings");
}

std::optional<Outputs> Climate::latest() const {
    std::lock_guard<std::mutex> lock(result_mutex_);
    return outputs_;
}

double Climate::leafHealth() const {
    std::lock_guard<std::mutex> lock(result_mutex_);
    return leaf_health_;
}
