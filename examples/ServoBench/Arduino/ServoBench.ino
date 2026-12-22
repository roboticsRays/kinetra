// Поворот SG90 на стенде. Светодиод горит при ходе вперёд.
#include <Servo.h>

Servo arm;

void setup() {
  arm.attach(9);
  pinMode(13, OUTPUT);
}

void loop() {
  digitalWrite(13, HIGH);
  for (int angle = 0; angle <= 180; angle++) {
    arm.write(angle);
    delay(14);
  }
  digitalWrite(13, LOW);
  for (int angle = 179; angle > 0; angle--) {
    arm.write(angle);
    delay(14);
  }
}
