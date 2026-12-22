#include "common/logger.h"

#include <chrono>
#include <cstdio>
#include <ctime>

Logger::Logger(const std::string& path) {
    file_.open(path, std::ios::app);
}

void Logger::write(const std::string& s) {
    if (!file_) return;
    file_ << stamp() << s.substr(0, kMaxLine) << '\n';
    file_.flush();
}

// Timestamp, down to the millisecond
std::string Logger::stamp() const {
    const auto now = std::chrono::system_clock::now();
    const std::time_t seconds = std::chrono::system_clock::to_time_t(now);
    const auto ms = std::chrono::duration_cast<std::chrono::milliseconds>(now.time_since_epoch()).count() % 1000;
    char text[32], full[48];
    std::strftime(text, sizeof text, "%H:%M:%S", std::localtime(&seconds));
    std::snprintf(full, sizeof full, "%s.%03d ", text, static_cast<int>(ms));
    return full;
}

Logger& Logger::get() {
    static Logger one("greenhouse.log");
    return one;
}
