// Введите угол в мониторе порта.
#include <Servo.h>

Servo arm;
int angle = 0;
bool pending = false;
bool invalid = false;
unsigned long lastByte = 0;

void setup() {
  arm.attach(9);
  arm.write(90);
  Serial.begin(9600);
  Serial.println("Введите угол от 0 до 180");
}

void applyAngle() {
  if (!pending) return;
  if (invalid) {
    Serial.println("Нужно целое число от 0 до 180");
  } else {
    arm.write(angle);
    Serial.print("Задан угол ");
    Serial.print(angle);
    Serial.println("°");
  }
  angle = 0;
  pending = false;
  invalid = false;
}

void loop() {
  if (Serial.available() > 0) {
    char c = Serial.read();
    if (c == '\r' || c == '\n') {
      applyAngle();
    } else {
      pending = true;
      lastByte = millis();
      if (c < '0' || c > '9') {
        invalid = true;
      } else if (!invalid) {
        angle = angle * 10 + (c - '0');
        if (angle > 180) invalid = true;
      }
    }
  } else if (pending && millis() - lastByte >= 80) {
    // Режим «Без окончания».
    applyAngle();
  }
}
