#pragma once
#include <fstream>
#include <string>

constexpr int kMaxLine = 2000;

class Logger {
public:
    explicit Logger(const std::string& path);
    void write(const std::string& s);
    static Logger& get();

private:
    std::string stamp() const;
    std::ofstream file_;
};

#define LOG(text) Logger::get().write(text)
