#include <Adafruit_NeoPixel.h>

const int COUNT = 8;
Adafruit_NeoPixel strip(
  COUNT, 6, NEO_GRB + NEO_KHZ800
);

void setup() {
  strip.begin();
  Serial.begin(9600);
}

void loop() {
  int level = analogRead(A0);
  Serial.println(level);
  strip.setBrightness(level / 4);
  for (int i = 0; i < COUNT; i++) {
    int t = i * 32 + millis() / 12;
    t = t % 256;
    int g = 255 - abs(2*t - 255);
    strip.setPixelColor(i, t, g, 255-t);
  }
  strip.show();
  delay(40);
}
