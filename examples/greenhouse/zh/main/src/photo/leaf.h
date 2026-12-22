#pragma once
#include <vector>

struct Photo {
    int width = 0;
    int height = 0;
    std::vector<unsigned char> green;
};

// 模拟的相机
class Camera {
public:
    Photo shoot();

private:
    int count_ = 0;
};

// 叶片有多健康，0 到 1
double leafScore(const Photo& photo);
