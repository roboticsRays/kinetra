// CNC Shield V3 · гнездо X
const int STEP_PIN = 2;
const int DIR_PIN = 5;
const int EN_PIN = 8;
const int STEPS = 200;

void setup() {
  pinMode(STEP_PIN, OUTPUT);
  pinMode(DIR_PIN, OUTPUT);
  pinMode(EN_PIN, OUTPUT);
  digitalWrite(EN_PIN, LOW);
}

void turn(int direction) {
  digitalWrite(DIR_PIN, direction);
  for (int i = 0; i < STEPS; i++) {
    digitalWrite(STEP_PIN, HIGH);
    delayMicroseconds(500);
    digitalWrite(STEP_PIN, LOW);
    delayMicroseconds(4500);
  }
  delay(500);
}

void loop() {
  turn(HIGH);
  turn(LOW);
}
