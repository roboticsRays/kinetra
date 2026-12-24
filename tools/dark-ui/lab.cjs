// Vector art for the electronics bench and the robot test course. Coordinates match
// the 438 × 314 pin layout in tools/uno-art.cjs. Only demo data is used.
const seq=(n,fn)=>Array.from({length:n},(_,i)=>fn(i)).join('')
const rect=(x,y,w,h,fill,rx=0,stroke='none',sw=1)=>`<rect x="${x}" y="${y}" width="${w}" height="${h}" rx="${rx}" fill="${fill}" stroke="${stroke}" stroke-width="${sw}"/>`
const dot=(x,y,r,fill,stroke='none',w=1)=>`<circle cx="${x}" cy="${y}" r="${r}" fill="${fill}" stroke="${stroke}" stroke-width="${w}"/>`
const text=(x,y,s,size=13,c='var(--quiet)',align='middle')=>`<text x="${x}" y="${y}" fill="${c}" font-size="${size}" text-anchor="${align}">${s}</text>`
const part=(img,x,y,w,h,cls='')=>`<image href="${img}" class="${cls}" x="${x}" y="${y}" width="${w}" height="${h}"/>`
function robot(uno){
    const wheel=(x,y)=>`<g transform="translate(${x} ${y})">
    ${rect(-34,-15,68,30,'#0d131e',6,'#6885a4',1)}${rect(-31,-13.5,62,27,'url(#rubber)',4)}
    ${seq(12,i=>`<path d="M${-28+i*5} -13l1.5 9 -2 9 2 7" stroke="#060e18" stroke-width="2"/>`)}
    <path d="M-25 -14H26M-25 14H26" stroke="#909eac" opacity=".65"/></g>`
    const motor=y=>`<g transform="translate(0 ${y})">
    ${rect(-47,-11,48,22,'url(#silv)',3)}${rect(-27,-13,46,26,'#d58b23',3,'#9b610f')}
    ${rect(-26,-13,42,21,'#ffd13f',3)}${rect(-22,-10,2,17,'#ffe58f')}${dot(8,-2,6,'#ce841b')}${dot(8,-2,3,'#fce888')}</g>`
    const screw=(x,y)=>dot(x,y,4.2,'#172a43')+dot(x,y,3,'url(#silv)')+`<path d="M${x-1.6} ${y+1}l3.2 -2" stroke="#31415d"/>`
    return `<g id="drive-car">
    <g class="sensor">
     <path d="M76 0L295 -81a234 234 0 0 1 0 162Z" fill="url(#cone)"/>
     ${seq(4,i=>{let r=61+57*i;return '<path d="M'+(76+r*.94)+' '+(-r*.34)+'a'+r+' '+r+' 0 0 1 0 '+r*.68+'" fill="none" stroke="#38daca" opacity="'+(.53-i*.11)+'"/>'})}
     <path d="M295 -81L76 0L295 81" fill="none" stroke="#36d6c5" opacity=".52" stroke-dasharray="6 4"/>
    </g>
    <g class="lifted">
    ${rect(-65,-56,132,112,'#0e2243',14,'#536888',2)}
    ${rect(-67,-59,134,115,'url(#plate)',13,'#6fb9ff',1.25)}
    ${rect(-61,-54,122,105,'none',10,'#91ccff',.7)}
    ${rect(-40,-63,12,126,'url(#silv)')}${rect(30,-63,12,126,'url(#silv)')}
    ${[-60,60].map(y=>wheel(-39,y)+wheel(39,y)).join('')}
    ${motor(-34)+motor(34)}
    ${rect(-60,-31,95,66,'#132f52',5)}
    ${part(uno,-62,-33,94,67)}
    ${rect(36,-31,21,62,'#bc3532',2,'#f27356')}
    ${seq(5,i=>rect(38+i*3.4,-12,2.4,24,'#1c2633',.4,'#60717c',.5))}
    ${[-24,16].map(y=>rect(38,y,16,8,'#2585c5',1)+dot(42,y+4,2.2,'url(#silv)')+dot(50,y+4,2.2,'url(#silv)')).join('')}
    <path d="M-8 -29C4 -52 39 -45 43 -23M-3 -28Q23 -51 45 -22" stroke="#fe8357" stroke-width="1.8" fill="none"/>
    <path d="M-6 31Q19 50 42 21" stroke="#fad54b" stroke-width="2" fill="none"/>
    ${[[-58,-40],[-58,40],[52,-40],[52,40]].map(p=>screw(...p)).join('')}
    ${rect(63,-28,6,56,'#31a4d5',1)}
    ${[-17,17].map(y=>rect(67,y-9,15,18,'url(#silv)',2,'#21324a')+rect(80,y-9,2,18,'#bacedd')).join('')}
    <path d="M91 -10L102 0L91 10" stroke="#5df4d0" stroke-width="4" fill="none" stroke-linejoin="round" stroke-linecap="round"/>
    ${dot(-34,-15,2.8,'#65ff76','#daf99f')}
    </g></g>`
}
function course(uno){
    const block=(x,y,w,h)=>`<g class="lifted">
        ${rect(x,y+5,w,h,'#733916',6,'#9b5b28')}${rect(x,y,w,h,'url(#block)',5,'#ffb456',1.4)}
        ${rect(x+5,y+5,w-10,h-10,'url(#warning)',2,'#ba6e24',.6)}
        ${[[x+8,y+8],[x+w-8,y+8],[x+8,y+h-8],[x+w-8,y+h-8]].map(([u,v])=>dot(u,v,1.9,'#744825')).join('')}
    </g>`
    const route='M104 465H296 C404 465 377 341 482 304 S627 276 651 180 C669 108 730 110 787 110H898'
    return `<svg viewBox="-38 -30 1070 663" class="course" role="img" aria-label="Полигон и маршрут робота DriveBot">
    <defs>
      <pattern id="grid50" width="50" height="50" patternUnits="userSpaceOnUse"><path d="M0 50V0H50" stroke="var(--map-line)" stroke-width="1.4" fill="none"/></pattern>
      <pattern id="major" width="200" height="200" patternUnits="userSpaceOnUse"><path d="M0 200V0H200" stroke="var(--map-line)" stroke-width="2.1" fill="none"/><path d="M97 100h6M100 97v6" stroke="var(--quiet)" opacity=".6"/></pattern>
      <pattern id="warning" width="13" height="13" patternTransform="rotate(45)" patternUnits="userSpaceOnUse"><rect width="6" height="13" fill="#84401b" opacity=".21"/></pattern>
      <linearGradient id="rubber" x2="0" y2="1"><stop stop-color="#303744"/><stop offset=".35" stop-color="#5a6475"/><stop offset="1" stop-color="#0b1019"/></linearGradient>
      <linearGradient id="silv" x2="0" y2="1"><stop stop-color="#66778b"/><stop offset=".32" stop-color="#e6f4ff"/><stop offset="1" stop-color="#66798f"/></linearGradient>
      <linearGradient id="plate" x2="1" y2="1"><stop stop-color="#287dff"/><stop offset="1" stop-color="#0a45b0"/></linearGradient>
      <linearGradient id="block" x2=".6" y2="1"><stop stop-color="#f8a642"/><stop offset="1" stop-color="#cc7429"/></linearGradient>
      <linearGradient id="cone"><stop stop-color="#40e7cf" stop-opacity=".48"/><stop offset="1" stop-color="#19c9d2" stop-opacity=".04"/></linearGradient>
    </defs>
    ${rect(0,0,1000,600,'var(--map)',6,'var(--strong)',1.55)}
    <g id="arena-grid">${rect(0,0,1000,600,'url(#grid50)')+rect(0,0,1000,600,'url(#major)')}</g>
    ${seq(11,i=>text(i*100,622,i*100,12))}${seq(6,i=>text(-12,504-i*100,100*(i+1),12,'var(--quiet)','end'))}
    <path d="M0 26V0H26M974 0H1000V26M1000 574V600H974M26 600H0V574" fill="none" stroke="var(--quiet)" stroke-width="2"/>
    ${block(132,197,174,79)+block(455,70,75,113)+block(724,295,91,178)}
    <g id="trajectory">
      <path d="${route}" id="drive-route" fill="none" stroke="var(--dash)" stroke-width="3" stroke-linecap="round" stroke-dasharray="9 10"/>
      <path d="${route}" id="covered" fill="none" stroke="#388fff" stroke-width="5" stroke-linecap="round"/>
      ${dot(104,465,17,'#358aff33')+dot(104,465,8,'#489eff','#c4ddff',2)+text(104,505,'Старт',15,'var(--txt)')}
      ${dot(898,110,17,'#23dcac28')+dot(898,110,8,'#25ba92','#bffdec',2)+text(898,150,'Финиш',15,'var(--txt)')}
    </g>
    ${robot(uno)}
    </svg>`
}

// Columns on each side of the centre channel correspond to separate five-pin strips.
function bread(){
    const socket=(x,y)=>`<use href="#bread-hole" x="${x}" y="${y}"/>`
    const rail=y=>`<g transform="translate(0 ${y})">
    ${rect(23,0,368,1.65,'#ef6466')+rect(23,41,368,1.65,'#4e8acc')}
    ${text(13,17,'+',16,'#e2484c')+text(13,35,'−',17,'#4483cd')+text(401,17,'+',16,'#e2484c')+text(401,35,'−',17,'#4483cd')}
    ${seq(25,i=>{const x=39+i*12+Math.floor(i/5)*12;return socket(x,13)+socket(x,29)})}</g>`
    return `<g class="lifted">
    <defs>
      <linearGradient id="ceramic" x2=".22" y2="1"><stop stop-color="#f8fafc"/><stop offset="1" stop-color="#d5dde6"/></linearGradient>
      <g id="bread-hole">${rect(-4.4,-4.4,8.8,8.8,'#a8b7c8',1.7,'#fbfcff',.6)+rect(-3.3,-3.3,6.6,6.6,'#536071',1.5)+rect(-2.7,-2.5,5.5,5.1,'#243142',1.25)}</g>
    </defs>
    ${rect(0,5,414,304,'#9aa7b8',8)+rect(0,0,414,304,'url(#ceramic)',8,'#93a3b6')}
    ${rail(7)+rail(255)+rect(0,54,414,1.8,'#b0bac6')+rect(0,249,414,1.8,'#b0bac6')+rect(0,144,414,16,'#b7c3ce',0)+rect(0,147,414,12,'#cad3dd',0)}
    ${seq(10,i=>{const y=i<5?78+i*14:170+(i-5)*14,row='abcdefghij'[i]
        return text(14,y+3,row,10,'#4a5a72')+text(400,y+3,row,10,'#4a5a72')+seq(27,j=>socket(25+j*14,y))})}
    ${[1,5,10,15,20,25,27].map(i=>text(25+(i-1)*14,67,i,10,'#4a5a72')+text(25+(i-1)*14,242,i,10,'#4a5a72')).join('')}
    </g>`
}
function wiring(uno,resistor,led){
    const wire=(d,color)=>`<g fill="none" stroke-linecap="round" stroke-linejoin="round"><path d="${d}" stroke="#0c1527bb" stroke-width="9"/><path d="${d}" stroke="${color}" stroke-width="6.8"/><path d="${d}" stroke="white" opacity=".23" stroke-width="1.8" transform="translate(0 -1)"/></g>`
    // Arduino D13 → column 9 (a–e) → 330 Ω → column 17 (a–e) → LED → 19 (a–e) → GND.
    return `<svg viewBox="0 0 1010 525" class="wiring" role="img" aria-label="Arduino Uno, резистор 330 Ом, макетная плата и красный светодиод на выводе D13">
    ${part(uno,35,135,438,314,'lifted')}
    <g transform="translate(552 139)">${bread()}</g>
    ${wire('M229 151V91Q229 80 240 80H678Q689 80 689 91V217','#ff595f')}
    ${wire('M214 151V60Q214 49 225 49H902Q913 49 913 60V262Q913 273 902 273H829','#4894ff')}
    <g transform="translate(689 273) rotate(-90)">${part(resistor,-11.6,0,23.2,112)}</g>
    ${part(led,771,103,88,142,'bulb')}
    <radialGradient id="led-light"><stop stop-color="#fff5c3"/><stop offset=".18" stop-color="#ffae6d" stop-opacity=".85"/><stop offset=".39" stop-color="#ff442e" stop-opacity=".65"/><stop offset="1" stop-color="#ff3828" stop-opacity="0"/></radialGradient>
    <g class="led-glow">${dot(815,136,82,'url(#led-light)')}${dot(815,135,11,'#ffecb887')}</g>
    ${text(252,491,'Arduino Uno R3',16,'var(--txt)')+text(759,491,'Макетная плата',16,'var(--txt)')}
    ${tag(264,80,'D13','#d94953')+tag(264,49,'GND','#2a71c7')}
    </svg>`
}
function tag(x,y,label,c){
    return rect(x,y-12,54,24,c,5)+text(x+27,y+4,label,12,'#fff')
}
function graph(){
    const lines=seq(9,i=>`<path d="M${70+i*114} 0v75" stroke="var(--edge)"/>`+text(70+i*114,95,(i*.5).toFixed(1).replace('.',',')+' с',12))
    return `<svg viewBox="0 0 1010 100" class="signal" role="img" aria-label="Четыре периода сигнала на D13">
    ${lines+text(43,13,'5 В',12)+text(43,74,'0 В',12)}
    <path d="M70 9H982M70 69H982" stroke="var(--edge)"/>
    ${seq(4,i=>rect(70+i*228,9,114,60,'#348cf425'))}
    <path d="M70 69${'v-60h114v60h114'.repeat(4)}" fill="none" stroke="var(--accent)" stroke-width="2.6" stroke-linejoin="round"/>
    <path id="signal-time" d="M0 0v79" stroke="var(--positive)" stroke-dasharray="4 3" stroke-width="1.4"/>
    </svg>`
}

module.exports=({icon,asset})=>{
    const png=n=>asset('assets/ui/uno-r3/'+n+'.png')
    const uno=png('uno2'),resistor=png('resistor'),led=png('led')
    const btn=(name,s,options='',kind='btn')=>`<button class="${kind}" ${options}>${name?icon(name):''}${s}</button>`
    const toggle=(s,c)=>btn('Check',s,'data-layer="'+c+'"','check yes')
    const sep='<i class="vr"></i>',grow='<i class="spacer"></i>'
    const group=(s,inner)=>'<section class="prop"><button data-prop>'+s+grow+icon('ChevronUp',15)+'</button><div>'+inner+'</div></section>'
    const item=(s,v)=>'<div class="item">'+s+grow+'<b>'+v+'</b></div>'
    const h=(s)=>'<h2>'+s+'</h2>'
    const tool=(name,s,opts)=>btn(name,'','title="'+s+'" aria-label="'+s+'" '+opts,'ib')
    const motor=(s,i)=>`<article class="engine"><div class="item">${icon('Cog',18)}${s}${grow}<span>M${i}</span></div>
        <div class="rpm"><b id="m${i}">108</b> об/мин${grow}<span>${icon('ArrowUp',15)} Вперёд</span></div><div class="level"><i id="rpm${i}"></i></div></article>`
    const scenes=[['Bot','DriveBot'],['CircuitBoard','Arduino Uno R3'],['Box','Шасси'],['Cog','Левый мотор'],['Cog','Правый мотор'],['Radar','Дальномер'],['Map','Полигон'],['Flag','Старт и финиш'],['Boxes','Препятствия'],['Route','Маршрут']]
    const tree=scenes.map(([name,s],i)=>{
        const root=i===0||i===6
        return `<div class="row${i===0?' sel':''}" data-level="${root?0:1}" style="--level:${root?0:1}">
        ${root?tool('ChevronDown','Свернуть','data-branch="'+i+'"'):'<i class="gap"></i>'}${icon(name,17)}
        <button data-row>${s}</button>${i===8?'<small>3</small>':''}</div>`
    }).join('')
    const play=tool('RotateCcw','В начало','data-reset')+btn('Play','Продолжить','data-run','btn primary')+tool('StepForward','Шаг 0,1 с','data-step')+sep+
        '<div class="modes">'+[.5,1,2].map(n=>btn('',String(n).replace('.',',')+'×','data-speed="'+n+'"',n===1?'active':'')).join('')+'</div>'
    const sim={
        body:`<section class="labbar">${play+sep}
        <span class="time">${icon('Timer')}<b id="sim-time">00:02,4</b></span>
        ${grow+btn('CodeXml','Код','data-go="3"')+btn('CircuitBoard','Схема','data-go="6"')+sep+btn('Box','К модели','data-go="2"','btn outline')}</section>
        <div class="work">
        <aside class="left">${h('Сцена')}<div class="scene-list">${tree}</div>
            <div class="sim-measure">${h('Телеметрия')}
            <div class="travel"><b id="distance">0</b> мм<small>Пройденный путь</small></div>
            ${item('Координата X','<span id="sx"></span> мм')+item('Координата Y','<span id="sy"></span> мм')+item('Курс','<span id="yaw"></span>°')}</div>
        </aside>
        <section class="deck">
            <div class="map-bar">${icon('Map',18)}<b>Полигон</b><span>1000 × 600 мм</span>${grow+icon('Scan',17)}Вид сверху</div>
            <div class="world">${course(uno)}</div>
            <div class="scrub"><div class="ticks">${seq(7,i=>'<span>'+i+' с</span>')}</div>
              <input aria-label="Время воспроизведения" type="range" min="0" max="6000" value="3020" step="10" id="position">
            </div>
        </section>
        <aside class="right">${h('Параметры робота')}
          <div class="picked">${icon('Bot',23)}<div><b>DriveBot</b><small>Колёсное шасси</small></div>${grow+icon('Box',18)}</div>
          ${group('Геометрия',item('Диаметр колеса','65 мм')+item('Колея','120 мм')+item('Длина','140 мм')+item('Ширина','145 мм'))}
          ${group('Приводы',motor('Левый мотор',1)+motor('Правый мотор',2))}
          ${group('Отображение',toggle('Сетка 50 мм','arena-grid')+toggle('Траектория','trajectory')+toggle('Зона датчика','sensor'))}
        </aside></div>`,
        status:'<span class="run-state" id="sim-label">Пауза</span>'+sep+icon('CircleDot',16)+' Arduino Uno R3'+sep+'мм'+sep+'100 %'
    }
    const parts=[['thumb','Arduino Uno R3','Контроллер'],['bread','Макетная плата','270 контактов'],['led','Светодиод','Красный · 5 мм'],['res-thumb','Резистор','330 Ом'],['cable','Перемычка','Провод']]
    const catalog=parts.map(([src,title,desc],i)=>{
        const art=i===1?'<svg viewBox="0 0 414 309">'+bread().replaceAll('bread-hole','mini-hole').replaceAll('ceramic','mini-case')+'</svg>':
            i===4?'<svg viewBox="0 0 50 42"><path d="M7 36V13Q7 6 14 6H35Q43 6 43 14V36" stroke="#62aaff" stroke-width="4" fill="none"/><path d="M7 23V35M43 23V35" stroke="#8594ac" stroke-width="6"/></svg>':'<img alt="" src="'+png(src)+'"/>'
        return `<button class="catalog-row${i===2?' current-part':''}" data-part-id="${i}"><i>${art}</i><span>${title}<small>${desc}</small></span></button>`
    }).join('')
    const program=[
        '<span class="cm">// Светодиод на D13</span>',
        '<span class="kw">const int</span> led = <span class="num">13</span>;',
        '',
        '<span class="kw">void</span> <span class="func">setup</span>() {',
        '  <span class="func">pinMode</span>(led, <span class="const">OUTPUT</span>);',
        '}','',
        '<span class="kw">void</span> <span class="func">loop</span>() {',
        '  <span class="func">digitalWrite</span>(led, <span class="const">HIGH</span>);',
        '  <span class="func">delay</span>(<span class="num">500</span>);',
        '  <span class="func">digitalWrite</span>(led, <span class="const">LOW</span>);',
        '  <span class="func">delay</span>(<span class="num">500</span>);',
        '}'
    ].map((line,i)=>'<div class="loc"><i class="ln">'+(i+1)+'</i><code>'+line+'</code></div>').join('')
    const circuit={
        body:`<section class="labbar">
        <div class="modes">${btn('CodeXml','Код','data-go="3"','')+btn('CircuitBoard','Схема','data-go="6"','active')}</div>
        ${sep+btn('Play','Запустить','data-blink','btn primary')+tool('StepForward','Шаг 0,5 с','data-blink-step')+sep}
        <span class="time">${icon('Timer')}<b id="blink-time">00:02,2</b></span>
        ${grow+btn('Grid2X2','Сетка','data-dots','btn outline')+btn('Box','В сборку','data-go="2"')+sep+btn('Orbit','Симуляция','data-go="5"','btn outline')}</section>
        <div class="work"><aside class="left">${h('Компоненты')}
            <label class="catalog-search">${icon('Search',16)}<input type="search" placeholder="Найти компонент" aria-label="Найти компонент"></label>
            <div class="catalog">${catalog}</div>
            <div class="device-info">${h('Свойства')}<div id="component-params"></div></div>
        </aside>
        <section class="deck">
            <div class="bench"><div class="map-bar">${icon('CircuitBoard')}<b>Монтажная схема</b>${grow}<span id="pinstate">D13 · HIGH</span></div>
                <div class="workmat">${wiring(uno,resistor,led)}</div>
            </div>
            <div class="oscillo"><div class="map-bar">${icon('Activity')}<b>Осциллограф</b><i></i>D13${grow}500 мс/дел.</div>${graph()}</div>
        </section>
        <aside class="right">
            <div class="filetabs">${btn('FileCode2','Blink.ino','','btn tabon')}</div>
            <div class="editor">${program}</div>
            ${group('Параметры сигнала',item('Вывод','D13')+item('Период','1 с')+item('Частота','1 Гц')+item('Заполнение','50 %'))}
            <div class="logical">${h('Уровень сигнала')}
                <div><i class="diode-dot"></i><b id="readout">5,0 В</b>${grow}<small id="logic">HIGH</small></div></div>
        </aside></div>`,
        status:'<span class="run-state" id="blink-label">Пауза</span>'+sep+icon('Cpu',16)+' Arduino Uno R3'+sep+'C++'+sep+'100 %'
    }
    return {sim,circuit}
}
