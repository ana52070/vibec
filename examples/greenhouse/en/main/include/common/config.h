#pragma once
#include <string>

struct Config {
    int probes = 6;
    int zones = 2;
    double temperature = 24.0;
    double humidity = 65.0;
    bool photo = false;
    bool upload = false;

    // Unknown lines are skipped. Without a file the defaults above are used
    static Config fromFile(const std::string& path);
};
