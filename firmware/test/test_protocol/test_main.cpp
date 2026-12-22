// Reads the same example messages as the brain's tests. Run with: pio test -e native
#include <ArduinoJson.h>
#include <unity.h>

#include <fstream>
#include <sstream>

#include "../../src/adpcm.h"
#include "../../src/lift.h"
#include "../../src/protocol.h"

using namespace protocol;

void setUp() {}
void tearDown() {}

static std::string fixture(const std::string& name) {
    std::ifstream file("../protocol/fixtures/" + name + ".json");
    TEST_ASSERT_TRUE_MESSAGE(file.good(), name.c_str());
    std::stringstream text;
    text << file.rdbuf();
    std::string result = text.str();
    while (!result.empty() && result.back() == '\n') result.pop_back();
    return result;
}

template <typename T>
static T parsed(const std::string& name) {
    const std::string json = fixture(name);
    const auto message = parse(json.c_str(), json.size());
    TEST_ASSERT_TRUE_MESSAGE(message.has_value(), name.c_str());
    const T* result = std::get_if<T>(&*message);
    TEST_ASSERT_NOT_NULL_MESSAGE(result, name.c_str());
    return *result;
}

static void test_perform() {
    const auto perform = parsed<Perform>("perform");
    TEST_ASSERT_TRUE(perform.face->eyes == Eyes::Half && perform.face->mouth == Mouth::Flat);
    TEST_ASSERT_TRUE(perform.face->brow == Brow::Raised && perform.face->extra == Extra::None);
    TEST_ASSERT_TRUE(perform.leds->pattern == Pattern::Blink);
    TEST_ASSERT_EQUAL(1200, perform.leds->periodMs);
    TEST_ASSERT_EQUAL(2, perform.leds->colors.size());
    TEST_ASSERT_EQUAL_HEX8(0xff, perform.leds->colors[0].r);
    TEST_ASSERT_EQUAL_HEX8(0xaa, perform.leds->colors[0].g);
    TEST_ASSERT_EQUAL_HEX8(0x00, perform.leds->colors[0].b);
    TEST_ASSERT_TRUE(perform.head->repeat);
    TEST_ASSERT_EQUAL(2, perform.head->frames.size());
    TEST_ASSERT_EQUAL(-5, perform.head->frames[1].yaw);
    TEST_ASSERT_EQUAL(40, perform.head->frames[1].pitch);
    TEST_ASSERT_EQUAL(400, perform.head->frames[1].ms);
    TEST_ASSERT_EQUAL(2, perform.sound->size());
    TEST_ASSERT_EQUAL(220, perform.sound->at(0).hz);
}

static void test_missing_parts_stay_missing() {
    const auto perform = parsed<Perform>("perform_lights_only");
    TEST_ASSERT_TRUE(perform.leds->pattern == Pattern::Off);
    TEST_ASSERT_FALSE(perform.face || perform.head || perform.sound);
}

static void test_small_messages() {
    const auto settings = parsed<Settings>("settings");
    TEST_ASSERT_EQUAL(160, settings.volume);
    TEST_ASSERT_EQUAL(80, settings.ledBrightness);
    TEST_ASSERT_EQUAL(140, settings.screenBrightness);
    const auto start = parsed<SpeechStart>("speech_start");
    TEST_ASSERT_EQUAL(7, start.id);
    TEST_ASSERT_EQUAL(24000, start.sampleRate);
    TEST_ASSERT_EQUAL(7, parsed<SpeechEnd>("speech_end").id);
    TEST_ASSERT_TRUE(parsed<Listen>("listen").open);
}

static void test_messages_to_the_brain() {
    TEST_ASSERT_EQUAL_STRING(fixture("hello").c_str(), hello("0.1.0", -58).c_str());
    TEST_ASSERT_EQUAL_STRING(fixture("touched").c_str(), touched(1).c_str());
    TEST_ASSERT_EQUAL_STRING(fixture("lifted").c_str(), lifted().c_str());
    TEST_ASSERT_EQUAL_STRING(fixture("status").c_str(), status(3920, -310, -74, 47).c_str());
    TEST_ASSERT_EQUAL_STRING(fixture("listen_start").c_str(), listenStart().c_str());
    TEST_ASSERT_EQUAL_STRING(fixture("listen_end").c_str(), listenEnd().c_str());
    TEST_ASSERT_EQUAL_STRING(fixture("speech_done").c_str(), speechDone(7).c_str());
}

static void test_nonsense_is_ignored() {
    for (const std::string text : {"", "{", "[]", "{\"type\":\"dance\"}",
                                   "{\"type\":\"perform\",\"leds\":{\"pattern\":\"disco\"}}"}) {
        TEST_ASSERT_FALSE_MESSAGE(parse(text.c_str(), text.size()).has_value(), text.c_str());
    }
}

static void test_speech_is_unpacked() {
    JsonDocument example;
    deserializeJson(example, fixture("adpcm"));
    const auto packed = example["adpcm"].as<JsonArray>();
    const auto expected = example["decoded"].as<JsonArray>();
    TEST_ASSERT_EQUAL(48, expected.size());
    adpcm::Decoder decoder;
    for (size_t i = 0; i < expected.size(); ++i) {
        const auto byte = packed[i / 2].as<uint8_t>();
        TEST_ASSERT_EQUAL(expected[i].as<int>(), decoder.next(i % 2 ? byte & 15 : byte >> 4));
    }
}

// Counts the lifts noticed in `ms` of movement that sways by `sway` g.
static int lifts(LiftDetector& detector, uint32_t& now, uint32_t ms, float sway, bool headMoving = false) {
    int count = 0;
    for (const uint32_t end = now + ms; now < end; now += 20) {
        const float x = sway * std::sin(now * 0.012f);  // about 2 Hz
        count += detector.update(x, 0, 1, headMoving, now);
    }
    return count;
}

static void test_lifting_is_noticed_once() {
    LiftDetector detector;
    uint32_t now = 1000;
    TEST_ASSERT_EQUAL(0, lifts(detector, now, 5000, 0.03f));  // someone types
    TEST_ASSERT_EQUAL(0, lifts(detector, now, 200, 0.5f));    // a bump against the desk
    TEST_ASSERT_EQUAL(0, lifts(detector, now, 3000, 0));
    TEST_ASSERT_EQUAL(1, lifts(detector, now, 5000, 0.3f));  // carried
    TEST_ASSERT_EQUAL(0, lifts(detector, now, 20000, 0));
    TEST_ASSERT_EQUAL(1, lifts(detector, now, 2000, 0.3f));  // and again
}

static void test_its_own_head_movements_do_not_count() {
    LiftDetector detector;
    uint32_t now = 1000;
    TEST_ASSERT_EQUAL(0, lifts(detector, now, 5000, 0.3f, true));
    TEST_ASSERT_EQUAL(0, lifts(detector, now, 5000, 0));
}

int main() {
    UNITY_BEGIN();
    RUN_TEST(test_perform);
    RUN_TEST(test_missing_parts_stay_missing);
    RUN_TEST(test_small_messages);
    RUN_TEST(test_messages_to_the_brain);
    RUN_TEST(test_nonsense_is_ignored);
    RUN_TEST(test_speech_is_unpacked);
    RUN_TEST(test_lifting_is_noticed_once);
    RUN_TEST(test_its_own_head_movements_do_not_count);
    return UNITY_END();
}
