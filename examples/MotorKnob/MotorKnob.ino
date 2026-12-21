// Стоп в центре, реверс слева
const int ENA = 9;
const int IN1 = 8;
const int IN2 = 7;

void setup() {
  pinMode(ENA, OUTPUT);
  pinMode(IN1, OUTPUT);
  pinMode(IN2, OUTPUT);
  Serial.begin(9600);
}

void loop() {
  int knob = analogRead(A0);
  int speed = 0;
  // Небольшая зона покоя в центре
  if (knob > 535) {
    speed = map(knob,535,1023,0,255);
  }
  if (knob < 488) {
    speed = map(knob,0,488,-255,0);
  }
  digitalWrite(IN1, speed < 0);
  digitalWrite(IN2, speed > 0);
  analogWrite(ENA, abs(speed));
  Serial.println(speed);
  delay(30);
}
