#pragma once
#include <vector>

struct Photo {
    int width = 0;
    int height = 0;
    std::vector<unsigned char> green;
};

// A simulated camera
class Camera {
public:
    Photo shoot();

private:
    int count_ = 0;
};

// How healthy the leaves look, from 0 to 1
double leafScore(const Photo& photo);
