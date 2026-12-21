// Потенциометр меняет яркость
const int LED = 9;
const int KNOB = A0;

void setup() {
  pinMode(LED, OUTPUT);
  Serial.begin(9600);
}

void loop() {
  int level = analogRead(KNOB) / 4;
  analogWrite(LED, level);
  Serial.println(level);
  delay(50);
}
