#pragma once
#include <string>

struct Config {
    int probes = 6;
    int zones = 2;
    double temperature = 24.0;
    double humidity = 65.0;
    bool photo = false;
    bool upload = false;

    // 认不出的行会跳过，读不到文件就用上面的默认值
    static Config fromFile(const std::string& path);
};
