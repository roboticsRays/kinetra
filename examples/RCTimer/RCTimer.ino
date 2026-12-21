// Заряд конденсатора на A0
// Следите за показаниями в Serial.
const int DRIVE = 9;
const int LED = 13;
bool charging = true;

void setup() {
  pinMode(DRIVE, OUTPUT);
  pinMode(LED, OUTPUT);
  Serial.begin(9600);
}

void loop() {
  int value = analogRead(A0);
  if (value >= 800) charging = false;
  if (value <= 200) charging = true;

  digitalWrite(DRIVE, charging);
  digitalWrite(LED, charging);
  Serial.println(value);
  delay(50);
}
