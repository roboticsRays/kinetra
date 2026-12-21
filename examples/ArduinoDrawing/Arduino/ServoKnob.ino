// Поворот MG996 от ручки на A6
#include <Servo.h>

Servo arm;

void setup() {
  arm.attach(9);
  Serial.begin(9600);
}

void loop() {
  int value = analogRead(A6);
  int angle = map(value,0,1023,0,180);
  arm.write(angle);
  Serial.println(arm.read());
  delay(20);
}
