#include "common/logger.h"

#include <ctime>

Logger::Logger(const std::string& path) {
    file_.open(path, std::ios::app);
}

void Logger::write(const std::string& s) {
    file_ << s.substr(0, kMaxLine);
}

// Timestamp
std::string Logger::stamp() const {
    char text[32];
    const std::time_t now = std::time(nullptr);
    std::strftime(text, sizeof text, "%H:%M ", std::localtime(&now));
    return text;
}

Logger& Logger::get() {
    static Logger one("greenhouse.log");
    return one;
}
