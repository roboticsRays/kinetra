// Два отрезка по пять пикселей
#include <Adafruit_NeoPixel.h>
const int COUNT = 10;
Adafruit_NeoPixel bar(
  COUNT, 6, NEO_GRB + NEO_KHZ800
);

void setup() {
  bar.begin();
  Serial.begin(9600);
}

void loop() {
  int value = analogRead(A0);
  int lit = (value*COUNT + 511) / 1023;
  bar.clear();
  for (int i = 0; i < lit; i++) {
    if (i < 6) {
      bar.setPixelColor(i, 0, 210, 80);
    } else if (i < 8) {
      bar.setPixelColor(i, 255, 155, 0);
    } else {
      bar.setPixelColor(i, 255, 25, 0);
    }
  }
  bar.show();
  Serial.println(lit);
  delay(40);
}
