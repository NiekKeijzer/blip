// Unpacks speech: IMA ADPCM, 4 bits per sample. The brain packs it in brain/src/adpcm.rs.
#pragma once
#include <algorithm>
#include <cstdint>

namespace adpcm {

constexpr int16_t kSteps[89] = {
    7,     8,     9,     10,    11,    12,    13,    14,    16,    17,    19,    21,    23,    25,    28,
    31,    34,    37,    41,    45,    50,    55,    60,    66,    73,    80,    88,    97,    107,   118,
    130,   143,   157,   173,   190,   209,   230,   253,   279,   307,   337,   371,   408,   449,   494,
    544,   598,   658,   724,   796,   876,   963,   1060,  1166,  1282,  1411,  1552,  1707,  1878,  2066,
    2272,  2499,  2749,  3024,  3327,  3660,  4026,  4428,  4871,  5358,  5894,  6484,  7132,  7845,  8630,
    9493,  10442, 11487, 12635, 13899, 15289, 16818, 18500, 20350, 22385, 24623, 27086, 29794, 32767};
constexpr int8_t kIndexChange[8] = {-1, -1, -1, -1, 2, 4, 6, 8};

// One per line of speech. Each byte holds two samples, the first in its high half.
class Decoder {
public:
    int16_t next(uint8_t nibble) {
        const int step = kSteps[index_];
        int change = step >> 3;
        if (nibble & 4) change += step;
        if (nibble & 2) change += step >> 1;
        if (nibble & 1) change += step >> 2;
        predicted_ = std::clamp(nibble & 8 ? predicted_ - change : predicted_ + change, -32768, 32767);
        index_ = std::clamp(index_ + kIndexChange[nibble & 7], 0, 88);
        return static_cast<int16_t>(predicted_);
    }

private:
    int predicted_ = 0;
    int index_ = 0;
};

}  // namespace adpcm
