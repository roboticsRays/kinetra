// Красный, жёлтый, зелёный
#include <Adafruit_NeoPixel.h>
Adafruit_NeoPixel lamps(
  3, 6, NEO_GRB + NEO_KHZ800
);

void setup() {
  lamps.begin();
}

void phase(int r, int y, int g, int ms) {
  lamps.clear();
  if (r) lamps.setPixelColor(0,255,0,0);
  if (y) lamps.setPixelColor(1,255,120,0);
  if (g) lamps.setPixelColor(2,0,230,70);
  lamps.show();
  delay(ms);
}

void loop() {
  phase(1, 0, 0, 3000);
  phase(1, 1, 0, 1000);
  phase(0, 0, 1, 3000);
  phase(0, 1, 0, 1000);
}
