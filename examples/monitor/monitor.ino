// Контроль оборотов вала
#include "config.h"

volatile unsigned long pulses = 0;

void onPulse() {
  ++pulses;
}

void setup() {
  Serial.begin(9600);
  pinMode(SENSOR_PIN, INPUT_PULLUP);
  attachInterrupt(digitalPinToInterrupt(SENSOR_PIN), onPulse, FALLING);
}

void loop() {
  delay(1000);
  noInterrupts();
  unsigned long count = pulses;
  pulses = 0;
  interrupts();
  Serial.println(count * 60UL / PULSES_PER_TURN);
}
