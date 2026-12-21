// Амперметр в разрыве цепи, вольтметр на резисторе 1 кОм.
const int OUT = 9;

void setup() {
  pinMode(OUT, OUTPUT);
}

void loop() {
  analogWrite(OUT, 255);  // 5 В, 5 мА
  delay(3000);
  analogWrite(OUT, 128);  // около 2,5 В и 2,5 мА
  delay(3000);
  analogWrite(OUT, 0);
  delay(1500);
}
