//! IMA ADPCM: speech at 4 bits per sample instead of 16, so it keeps flowing over poor Wi-Fi.

const STEPS: [i32; 89] = [
    7, 8, 9, 10, 11, 12, 13, 14, 16, 17, 19, 21, 23, 25, 28, 31, 34, 37, 41, 45, 50, 55, 60, 66, 73, 80, 88, 97, 107,
    118, 130, 143, 157, 173, 190, 209, 230, 253, 279, 307, 337, 371, 408, 449, 494, 544, 598, 658, 724, 796, 876, 963,
    1060, 1166, 1282, 1411, 1552, 1707, 1878, 2066, 2272, 2499, 2749, 3024, 3327, 3660, 4026, 4428, 4871, 5358, 5894,
    6484, 7132, 7845, 8630, 9493, 10442, 11487, 12635, 13899, 15289, 16818, 18500, 20350, 22385, 24623, 27086, 29794,
    32767,
];
const INDEX_CHANGE: [i32; 8] = [-1, -1, -1, -1, 2, 4, 6, 8];

/// One per line of speech; it carries over from one piece of audio to the next.
#[derive(Default)]
pub struct Encoder {
    predicted: i32,
    index: i32,
}

impl Encoder {
    /// Every two samples (s16le) become one byte, the first sample in its high half.
    pub fn encode(&mut self, pcm: &[u8]) -> Vec<u8> {
        let samples: Vec<i32> = pcm.as_chunks().0.iter().map(|&sample| i16::from_le_bytes(sample).into()).collect();
        samples.chunks(2).map(|pair| self.nibble(pair[0]) << 4 | self.nibble(*pair.last().unwrap())).collect()
    }

    fn nibble(&mut self, sample: i32) -> u8 {
        let mut step = STEPS[self.index as usize];
        let mut left = (sample - self.predicted).abs();
        let sign = if sample < self.predicted { 8 } else { 0 };
        let mut code = 0;
        let mut change = step >> 3;
        for bit in [4, 2, 1] {
            if left >= step {
                code |= bit;
                left -= step;
                change += step;
            }
            step >>= 1;
        }
        self.predicted += if sign == 0 { change } else { -change };
        self.predicted = self.predicted.clamp(i16::MIN.into(), i16::MAX.into());
        self.index = (self.index + INDEX_CHANGE[code as usize]).clamp(0, 88);
        code | sign
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The firmware decodes the same example. It was made with Python's `audioop`, not with this code.
    #[test]
    fn encodes_the_shared_example() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../protocol/fixtures/adpcm.json");
        let example: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        let numbers = |name: &str| example[name].as_array().unwrap().iter().map(|n| n.as_i64().unwrap()).collect();
        let (pcm, expected): (Vec<i64>, Vec<i64>) = (numbers("pcm"), numbers("adpcm"));
        let pcm: Vec<u8> = pcm.iter().flat_map(|&sample| (sample as i16).to_le_bytes()).collect();

        // In two parts, to check that the state carries over.
        let mut encoder = Encoder::default();
        let mut encoded = encoder.encode(&pcm[..40]);
        encoded.extend(encoder.encode(&pcm[40..]));
        assert_eq!(encoded.into_iter().map(i64::from).collect::<Vec<_>>(), expected);
    }
}
