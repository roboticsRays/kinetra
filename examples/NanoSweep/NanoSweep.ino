// Плавный поворот SG90
#include <Servo.h>

Servo arm;

void setup() {
  arm.attach(9);
}

void loop() {
  for (int a = 0; a <= 180; a++) {
    arm.write(a);
    delay(12);
  }
  for (int a = 179; a > 0; a--) {
    arm.write(a);
    delay(12);
  }
}
