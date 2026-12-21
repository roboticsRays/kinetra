// NEMA 17 · четверть оборота
const int STEP_PIN = 2;
const int DIR_PIN = 5;
bool clockwise = true;

void setup() {
  pinMode(STEP_PIN, OUTPUT);
  pinMode(DIR_PIN, OUTPUT);
}

void loop() {
  digitalWrite(DIR_PIN, clockwise);
  for (int i = 0; i < 50; i++) {
    digitalWrite(STEP_PIN, HIGH);
    delay(5);
    digitalWrite(STEP_PIN, LOW);
    delay(5);
  }
  clockwise = !clockwise;
  delay(500);
}
