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

const features = {
  model: {
    text: document.querySelector('#feature-text').textContent,
    alt: document.querySelector('#shot').alt,
    file: 'Манипулятор'
  },
  sketch: {
    text: 'Постройте контур из дуг и отрезков. Задайте размеры и связи, чтобы при изменении радиуса отверстия оставались на общей оси.',
    alt: 'Эскиз с двумя монтажными отверстиями, осями и размерными линиями',
    file: 'Эскиз фланца'
  },
  drawing: {
    text: 'Разместите на листе три связанных вида, добавьте размеры и заполните основную надпись. Экспортируйте чертёж в PDF или SVG.',
    alt: 'Лист А3 с тремя видами детали и параметрами оформления по ЕСКД',
    file: 'Фланец'
  },
  arduino: {
    text: 'Подключите сервопривод SG90 к Arduino Nano. В примере «SG90 через Serial» отправьте угол через монитор порта и проследите за поворотом рычага.',
    alt: 'Симулятор Arduino Nano с подключённым сервоприводом SG90',
    file: 'SG90 через Serial'
  }
};
const tabs = Array.from(document.querySelectorAll('[role=tab]'));
const screenImage = document.querySelector('#shot');
function showFeature(tab) {
  const item = features[tab.id];
  for (const el of tabs) {
    el.tabIndex = el === tab ? 0 : -1;
    el.setAttribute('aria-selected', el === tab);
  }
  document.querySelector('#showcase').setAttribute('aria-labelledby', tab.id);
  document.querySelector('#feature-text').textContent = item.text;
  document.querySelector('#feature-file code').textContent = item.file;
  screenImage.src = tab.id + '.png';
  screenImage.alt = item.alt;
}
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
