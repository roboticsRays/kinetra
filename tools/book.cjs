// Сборка автономного справочника из файлов docs/NN-*.md.
const fs=require('node:fs');
const path=require('node:path');
const {marked}=require('marked');
const {pathToFileURL}=require('node:url');
process.chdir(path.join(__dirname,'..'));
const read=f=>fs.readFileSync(f,'utf8').replace(/\r/g,'').trim();
const pad=n=>String(n).padStart(2,'0');
const files=fs.readdirSync('docs').filter(f=>/^\d\d-.*\.md$/.test(f)).sort();
let page=2;
const chapters=files.map((f,i)=>{
  const raw=read('docs/'+f);
  const title=raw.split('\n')[0].slice(2);
  const sections=raw.slice(raw.indexOf('\n')).trim().split('\n---\n').map(md=>{
    const heading=md.trim().split('\n')[0].slice(3);
    return {heading,content:marked.parse(md.trim()),n:++page};
  });
  return {title,sections,no:pad(i+1),n:sections[0].n};
});
const anchor=n=>'p'+n;
const links=chapters.map(c=>`<a href="#p${c.n}"><b>${c.no}</b><span>${c.title}</span><em>${pad(c.n)}</em></a>`).join('');
const footer=n=>`<footer><span>Кинетра &nbsp; / &nbsp; Проектирование &nbsp; · &nbsp; 15.12.2026</span><strong>${pad(n)} &nbsp; / &nbsp; ${page}</strong></footer>`;
const sheets=chapters.flatMap(c=>c.sections.map(s=>`
<section id="${anchor(s.n)}" data-chapter="${c.no}" class="sheet chapter c${c.no}">
<header><b>${c.no}</b><span>${c.title}</span></header>
<article>${s.content}</article>${footer(s.n)}</section>`)).join('');
const html=`<!DOCTYPE html>
<html lang="ru"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
<title>Кинетра · Архитектура и план реализации</title>
<style>${read('tools/book.css')}</style></head>
<body>
<aside><a class="brand" href="#p1">Кинетра</a>
<label for="search">Поиск по разделам</label><input id="search" type="search" placeholder="Например, ЕСКД" autocomplete="off">
<div id="status" role="status"></div>
<nav>${links}</nav><div id="results"></div>
<button type="button" id="print">Печать документа</button></aside>
<main>
<section class="sheet cover" id="p1">
<div class="kicker"><b>ПРОЕКТНАЯ ДОКУМЕНТАЦИЯ</b><span>РЕДАКЦИЯ 01 &nbsp; / &nbsp; 15.12.2026</span></div>
<h1>Кинетра</h1>
<p class="subtitle">Архитектура и план реализации</p>
<p class="lead">Параметрическая САПР для рабочего стола. От эскиза детали до выпуска чертежей и программирования Arduino.</p>
<svg viewBox="0 0 640 290" role="img" aria-label="Контрольная пластина с двумя отверстиями. Переменная ширина W, межосевое расстояние W минус 20.">
<defs><pattern id="grid" width="16" height="16" patternUnits="userSpaceOnUse"><path d="M16 0 H0 V16" stroke="#255568" fill="none" stroke-width="1"/></pattern></defs>
<rect width="640" height="290" rx="8" fill="#103348"/><rect width="640" height="290" rx="8" fill="url(#grid)"/>
<g fill="#15475d" fill-rule="evenodd" stroke="#e1f6fc" stroke-width="2">
<path d="M144 38h352v220H144Z M174.8 148a13.2 13.2 0 1 0 26.4 0a13.2 13.2 0 1 0 -26.4 0 M438.8 148a13.2 13.2 0 1 0 26.4 0a13.2 13.2 0 1 0 -26.4 0"/></g>
<g stroke="#a8d7e3" stroke-width="1" fill="none">
<path d="M125 148H515 M188 119V183 M452 119V183" stroke-dasharray="14 4 2 4"/>
<path d="M144 30V12 M496 30V12 M144 18H300 M340 18H496 M137 38H92 M137 258H92 M100 38V130 M100 166V258 M188 182V227 M452 182V227 M188 219H276 M364 219H452 M462 138L535 76H598"/>
</g>
<path d="M144 18l11 -3v6Z M496 18l-11 -3v6Z M188 219l10 -3v6Z M452 219l-10 -3v6Z M100 38l3 11h-6Z M100 258l3 -11h-6Z" fill="#a8d7e3"/>
<g fill="#79edcf" font-family="Arial" font-size="17" text-anchor="middle">
<text x="320" y="24">W</text><text x="320" y="225">W − 20</text><text x="100" y="154">50</text><text x="568" y="68">2 × Ø6</text>
</g></svg>
<div class="caption">01 &nbsp; / &nbsp; Контрольная деталь · размеры в мм · учебная схема</div>
<div class="stats"><div><b>12</b>глав</div><div><b>10</b>этапов</div><div><b>61</b>задача</div><div><b>19</b>стандартов</div></div>
<div class="note">Статус · предварительный технический проект. Реализация и стендовые испытания запланированы.</div>
${footer(1)}</section>
<section class="sheet toc" id="p2">
<header><b>00</b><span>Навигация</span></header><h2>Содержание</h2>
<p>Для обзора начните с целей и сценария. Для оценки трудозатрат перейдите к главе 10, для начала разработки — к главе 12.</p>
<div class="index">${links}</div>
<div class="note">В главе 2 приведены ссылки на конкретный снимок исходников. Главы 6, 7 и 9 содержат ссылки на первичные источники. Предлагаемые решения и оценки относятся к Кинетра.</div>
${footer(2)}</section>
${sheets}
</main>
<script>${read('tools/search.js')}</script></body></html>`;
fs.mkdirSync('output/pdf',{recursive:true});
const file=path.resolve('output/Kinetra.html');
fs.writeFileSync(file,html);
console.log(page+' страниц, '+chapters.length+' глав');
async function printBook(){
  const {chromium}=require('playwright');
  const browser=await chromium.launch({channel:process.env.BOOK_BROWSER||'msedge',headless:true});
  try {
    const tab=await browser.newPage({viewport:{width:1440,height:970}});
    tab.on('pageerror',err=>{throw err});
    await tab.goto(pathToFileURL(file).href);
    const errors=await tab.evaluate(()=>Array.from(document.links).filter(a=>a.hash&&a.protocol==='file:'&&!document.querySelector(a.hash)).map(a=>a.href));
    if(errors.length) throw Error(errors.join(', '));
    await tab.fill('#search','ЕСКД');
    const matches=await tab.locator('#results a').count();
    if(matches<3)throw Error('Проверить поиск');
    await tab.locator('#results a').first().click();
    await tab.fill('#search','');
    await tab.evaluate(()=>{location.hash='p1';window.scrollTo(0,0)});
    fs.mkdirSync('tmp/pdfs',{recursive:true});
    await tab.screenshot({path:'tmp/pdfs/book.png'});
    await tab.setViewportSize({width:390,height:840});
    if(await tab.evaluate(()=>document.documentElement.scrollWidth>window.innerWidth)) throw Error('Переполнение мобильного экрана');
    await tab.setViewportSize({width:1440,height:970});
    await tab.emulateMedia({media:'print'});
    await tab.evaluate(()=>document.fonts.ready);
    const metrics=await tab.evaluate(()=>Array.from(document.querySelectorAll('.sheet')).map(s=>{
      const last=s.querySelector('article')||s.querySelector('.note');
      const space=s.querySelector('footer').getBoundingClientRect().top-last.getBoundingClientRect().bottom;
      return [s.id,Math.round(space),s.scrollWidth-s.clientWidth];
    }));
    console.log('Резерв до колонтитула и выход по ширине, px',JSON.stringify(metrics));
    await tab.pdf({path:'output/pdf/Kinetra.pdf',printBackground:true,preferCSSPageSize:true,outline:true,tagged:true});
    if(metrics.some(([,s,o])=>s<6||o>1))throw Error('Проверить поля страниц');
  } finally {await browser.close()}
}
if(process.argv.includes('--pdf'))printBook().catch(e=>{console.error(e);process.exitCode=1});
