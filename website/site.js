'use strict';

const menu = document.querySelector('.menu');
const nav = document.querySelector('nav');
function toggleMenu(open) {
  menu.setAttribute('aria-expanded', open);
  nav.classList.toggle('open', open);
}
menu.addEventListener('click', () => {
  toggleMenu(!nav.classList.contains('open'));
  if (nav.classList.contains('open')) nav.querySelector('a').focus({preventScroll:true});
});
document.addEventListener('click', event => {
  if (!menu.contains(event.target)) toggleMenu(false);
});
document.addEventListener('keydown', event => {
  if (event.key === 'Escape' && nav.classList.contains('open')) {
    toggleMenu(false);
    menu.focus();
  }
});
document.addEventListener('focusin', event => {
  if (!nav.contains(event.target) && !menu.contains(event.target)) toggleMenu(false);
});

const diagram = document.querySelector('.assembly');
const controls = document.querySelectorAll('[data-view]');
for (const button of controls) {
  button.addEventListener('click', () => {
    diagram.classList.toggle('joined', button.dataset.view === 'joined');
    for (const other of controls) other.setAttribute('aria-pressed', other === button);
  });
}

const tabs = Array.from(document.querySelectorAll('[role=tab]'));
const screenImage = document.querySelector('#shot');
const caption = document.querySelector('#feature-text');
const examples = document.querySelector('#feature-file');
const panel = document.querySelector('#showcase');
const housing = {
  text: 'На разрезе А–А видно ступенчатое отверстие в корпусе. Выносной элемент Б показывает кромку в масштабе 2,5:1.',
  alt: 'Чертёж корпуса КНТ.104.012 на листе А3 с разрезом, размерами и выносным элементом Б',
  preview: true
};
const features = {
  model: [
    {label: 'Шарнир', src: 'hinge.png', preview: true,
     text: 'Закрепите основание и соедините его с планкой. Поверните планку вокруг оси шарнира и зафиксируйте нужное положение.',
     alt: 'Синяя планка поворачивается вокруг оси шарнира на неподвижном основании'},
    {label: 'Манипулятор', src: 'model.png', text: caption.textContent, alt: screenImage.alt}
  ],
  sketch: [
    {label: 'Пластина', src: 'plate.png', preview: true,
     text: 'Расположите центры трёх отверстий на одной оси. Задайте диаметр каждого отверстия прямо на эскизе.',
     alt: 'Эскиз пластины с тремя отверстиями диаметром 14, 16 и 30 мм'},
    {label: 'Фланец', src: 'sketch.png',
     text: 'Постройте контур фланца из дуг и отрезков. Задайте размеры и связи, чтобы при изменении радиуса отверстия оставались на общей оси.',
     alt: 'Эскиз фланца с двумя монтажными отверстиями, осями и размерными линиями'}
  ],
  drawing: [
    {...housing, label: 'Светлая тема', src: 'drawing.png', alt: housing.alt + ' в светлой теме'},
    {...housing, label: 'Тёмная тема', src: 'drawing-dark.png', alt: housing.alt + ' в тёмной теме'}
  ],
  arduino: [
    {label: 'Светодиод', src: 'blink.png', preview: true,
     text: 'Подключите светодиод через резистор к выводу D13 на Arduino Uno. Измените задержку в коде Blink и проверьте, как меняется частота мигания.',
     alt: 'Схема Arduino Uno со светодиодом на макетной плате и код программы Blink'},
    {label: 'Сервопривод', src: 'arduino.png',
     text: 'Подключите сервопривод SG90 к Arduino Nano. Отправьте угол через монитор порта и проследите за поворотом рычага.',
     alt: 'Симулятор Arduino Nano с подключённым сервоприводом SG90'}
  ]
};
const note = document.createElement('p');
note.className = 'preview-note';
note.textContent = 'Снимок из тестовой сборки. В текущем выпуске интерфейс может отличаться.';
panel.append(note);
examples.classList.add('switch');
examples.setAttribute('role', 'group');
const selected = new Map();
function showExample(tab, index) {
  const item = features[tab.id][index];
  selected.set(tab, index);
  caption.textContent = item.text;
  screenImage.src = item.src;
  screenImage.alt = item.alt;
  note.hidden = !item.preview;
  Array.from(examples.children).forEach((button, i) => button.setAttribute('aria-pressed', i === index));
}
function showFeature(tab) {
  for (const el of tabs) {
    el.tabIndex = el === tab ? 0 : -1;
    el.setAttribute('aria-selected', el === tab);
  }
  panel.setAttribute('aria-labelledby', tab.id);
  examples.setAttribute('aria-label', tab.id === 'drawing' ? 'Тема чертежа' : 'Пример проекта');
  examples.replaceChildren(...features[tab.id].map((item, index) => {
    const button = document.createElement('button');
    button.type = 'button';
    button.textContent = item.label;
    button.addEventListener('click', () => showExample(tab, index));
    return button;
  }));
  showExample(tab, selected.get(tab) ?? 0);
}
function tabFromHash() {
  return tabs.find(tab => '#' + tab.id === location.hash);
}
showFeature(tabFromHash() || tabs[0]);
window.addEventListener('hashchange', () => {
  const tab = tabFromHash();
  if (tab) showFeature(tab);
});
tabs.forEach((tab, i) => {
  tab.addEventListener('click', () => showFeature(tab));
  tab.addEventListener('keydown', event => {
    const next = { ArrowRight: i+1, ArrowLeft: i-1, Home: 0, End: tabs.length-1 }[event.key];
    if (next === undefined) return;
    event.preventDefault();
    const target = tabs[(next + tabs.length) % tabs.length];
    target.focus();
    showFeature(target);
  });
});

const dialog = document.querySelector('dialog');
const large = dialog.querySelector('img');
document.querySelector('.screen').addEventListener('click', () => {
  large.src = screenImage.src;
  large.alt = screenImage.alt;
  dialog.classList.remove('zoom');
  dialog.showModal();
});
dialog.querySelector('.close').addEventListener('click', () => dialog.close());
dialog.addEventListener('click', e => {
  if (e.target === dialog) dialog.close();
});
large.addEventListener('click', e => {
  const x = e.offsetX / large.clientWidth;
  const y = e.offsetY / large.clientHeight;
  dialog.classList.toggle('zoom');
  dialog.scrollLeft = large.width * x - dialog.clientWidth / 2;
  dialog.scrollTop = large.height * y - dialog.clientHeight / 2;
});
