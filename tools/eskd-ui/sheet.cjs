// Sheet coordinates and line weights are expressed in millimetres.
const p = (d,cls='thin',attrs='') => `<path class="${cls}" d="${d}" ${attrs}/>`
const circle = (x,y,r,cls='edge',attrs='') => `<circle class="${cls}" cx="${x}" cy="${y}" r="${r}" ${attrs}/>`
const g = (cls,body,attrs='') => `<g class="${cls}" ${attrs}>${body}</g>`
const text = (x,y,str,size=5.5,anchor='middle',a=0,attrs='') =>
 `<text transform="translate(${x} ${y}) rotate(${a}) skewX(-13)" font-size="${size}" text-anchor="${anchor}" ${attrs}>${str}</text>`
const field = (x,y,key,s,size,anchor,a) => text(x,y,s,size,anchor,a,'data-field="'+key+'"')
const arrow = (x,y,angle=0,k=1) => p('M0 0L4 -.62V.62Z','tip',`transform="translate(${x} ${y}) rotate(${angle}) scale(${k})"`)
function dim(a,b,y,u,v,label=b-a,place) {
    const dir = (y < u ? -1 : 1)
    const outer=place!==undefined
    const l=outer?Math.min(place-6,a-6):a, r=outer?Math.max(place+6,b+6):b
    return p(`M${a} ${u}V${y+dir*2.6}M${b} ${v}V${y+dir*2.6}M${l} ${y}H${r}`)
        +arrow(a,y,outer?180:0)+arrow(b,y,outer?0:180)+text(place??(a+b)/2,y-1.6,label)
}
const hor=(...args)=>g('dims',dim(...args))
const ver=(x,a,b,u,v,label,place)=>g('dims',dim(-b,-a,x,v,u,label,place===undefined?undefined:-place),'transform="rotate(-90)"')
function leader(x,y,x1,y1,x2,str,sz=5.2) {
    return g('dims',p(`M${x} ${y}L${x1} ${y1}H${x2}`)+arrow(x,y,Math.atan2(y1-y,x1-x)*180/Math.PI)+text((x1+x2)/2,y1-1.45,str,sz))
}
function rough(x,y,n,k=1) {
    return g('rough',p('M-3.5 -5L0 0L5 -8.7H22M-2.7 -3.8H2.2','mid')+text(6,-10,n,5.1,'start'),
        `transform="translate(${x} ${y}) scale(${k})"`)
}
function frame(d) {
    let a=p('M20 5H415V292H20Z M20 19H90V5','border')+field(54,10,'code',d.code,6.6,'middle',180)
    for (const [y,cells] of [[5,[[60,'Перв. примен.'],[60,'Справ. №']]], [147,[[25,'Инв. № дубл.'],[35,'Подп. и дата'],[25,'Взам. инв. №'],[35,'Подп. и дата'],[25,'Инв. № подл.']]]]) {
        let i=y
        for(const [h,s] of cells){
            a+=p(`M20 ${i}H8v${h}H20M13 ${i}v${h}`,'rules')+text(11.9,i+h/2,s,3.55,'middle',-90)
            i+=h
        }
    }
    let b=p('M0 0H185V55H0ZM65 0V55M65 15H185M65 40H135M135 15V55M135 20H185M135 32H185M135 37H185M150 15V32M167 15V32M155 32V37M0 20H65 M0 25H65 M0 45H65','border')
    for(const x of [7,17,40,55])b+=p('M'+x+' 0V55','rules')
    b+=p('M140 20V32M145 20V32M17 25V55','rules')
    for(const y of [5,10,15,30,35,40,50])b+=p(`M0 ${y}H65`,'rules')
    ;['Изм.','Лист','№ докум.','Подп.','Дата'].forEach((s,i)=>b+=text([3.5,12,28.5,47.5,60][i],23.85,s,3.25))
    ;['Разраб.','Пров.','Т. контр.','','Н. контр.','Утв.'].forEach((s,i)=>b+=text(1.3,28.9+i*5,s,3.45,'start'))
    b+=field(18.5,28.9,'author','Иванов',3.55,'start')+text(18.5,33.9,'Петров',3.55,'start')
    b+=field(125,10.8,'code',d.code,9.3)+field(100,31,'name',d.name,10.8)
        +field(100,49.7,'material',d.material,5.15)+field(160,48.5,'org',d.org,7)
        +text(142.5,18.95,'Лит.',3.5)+text(158.5,18.95,'Масса',3.5)+text(176,18.95,'Масштаб',3.5)
        +text(158.5,28.7,'1,40',5.9)+text(176,28.7,'1:1',5.9)
        +text(145,35.9,'Лист  1',3.75)+text(170,35.9,'Листов  1',3.75)
    return g('frame',a+g('stamp',b,'transform="translate(230 237)"')+text(398,296,'Формат А3',3.65))
}
function longitudinal(){
    let a=text(136,23,'А–А',9)
    // Six through holes in the flange. The section plane cuts the upper and lower holes.
    // Both halves belong to one part. Reflect the outline but keep one hatch direction.
    for (const sign of [-1,1]) {
        const [r18,r20,r24,r36,r15,r9,r13,lo,hi,mid]=[18,20,24,36,15,9,13,33.5,26.5,30].map(r=>97+sign*r)
        const wall=`M62 ${r18}H90V${r20}H168V${r24}H194V${r36}H210V${lo}H194V${hi}H210V${r15}H178V${r9}H80V${r13}H62Z`
        a+=p(wall,'cut')+p(`M191 ${mid}H214`,'axis')
    }
    a+=p('M54 97H220','axis')+p('M80 84V88M80 106V110M178 82V88M178 106V112','thin')
    a+=hor(62,210,35,78,61)+hor(62,90,54,78,76)+hor(168,210,45,72,61)+hor(194,210,53,60,61)
    a+=hor(62,80,138,115,110)+hor(178,210,150,112,133)+hor(90,168,142,117,121)
    a+=ver(36,79,115,62,62,'Ø36')+ver(49,84,110,62,62,'Ø26 H7')
        +ver(233,61,133,210,210,'Ø72')+ver(222,82,112,210,210,'Ø30 H7')
        +ver(105,77,117,96,96,'Ø40')+ver(150,88,106,145,145,'Ø18')+ver(185,73,121,168,168,'Ø48')
    a+=rough(131,77,'Ra 3,2')+g('',rough(119,0,'Ra 1,6',.94),'transform="translate(0 106)"')
    a+=circle(201,68,12.3,'thin')+p('M211 60L227 43H242')+text(234,41,'Б',7.4)
    a+=g('dims',p('M116 117V129H164V120M129 120V129M116 120H164','mid')+p('M118 127L127 122','mid')+text(146,126.8,'0,03',5.5))
    return a
}
function front() {
    let a=circle(322,97,36)+circle(322,97,15)+circle(322,97,9)+circle(322,97,30,'axis')
    a+=circle(322,97,24,'hiddenline')+circle(322,97,20,'hiddenline')+circle(322,97,18,'hiddenline')
    for(let i=0;i<6;i++)a+=g('',circle(322,67,3.5)+p('M322 61.5V72.5M316.7 67H327.3','axis'),'transform="rotate('+(i*60)+' 322 97)"')
    a+=p('M277 97H367M322 54V140','axis')
    a+=g('dims',p('M322 43V53M322 141V151','plane')+p('M306 47H322M306 147H322','mid')+arrow(322,47,180,1.5)+arrow(322,147,180,1.5)
        +text(302,49,'А',7.6)+text(302,149,'А',7.6))
    a+=hor(292,352,39,96,96,'Ø60')+ver(374,61,133,322,322,'Ø72')
    a+=leader(350.5,79.7,366,56,396,'6 отв. Ø7')
    a+=leader(332.6,107.6,347,148,370,'Ø30 H7')
    a+=leader(315.65,103.35,296,151,279,'Ø18')
    a+=g('rough',p('M355 20L359 26L366 14H389M355.6 21H362','mid')+text(377.5,12.6,'Ra 6,3',6)+text(393.5,22,'(',8)+p('M396 18L400 24L406 14H409','mid')+text(409,22,')',8))
    return a
}
function detail() {
    // Window on the upper end of the longitudinal section, centred on the drill axis.
    let a=text(84,181,'Б (2,5:1)',8)
    a+=`<clipPath id="windowB"><circle cx="84" cy="228" r="32"/></clipPath>`
    a+=g('',p('M64 213H104V219.25H64ZM64 236.75H104V265H36V243H64Z','cut')
        +p('M104 216V219.25M64 216V219.25','thin'),'clip-path="url(#windowB)"')
    a+=p('M48 228H119','axis')+circle(84,228,32,'thin')
    a+=hor(64,104,193,213,213,'16')+ver(129,219.25,236.75,104,104,'Ø7')
    a+=leader(93,236.75,105,260,125,'Ra 3,2')+rough(74,213,'Ra 1,6',.84)
    return a
}
function iso() {
    // Axial projection of the same four cylinders, looking into the counterbore.
    const k=.62, axial=Math.sqrt(1-k*k)
    const ellipse=(x,y,r,fill='none',w=.76)=>`<ellipse cx="${x}" cy="${y}" rx="${r*k}" ry="${r}" fill="${fill}" stroke-width="${w}"/>`
    function bore(x,y,r,inside=false) {
        const d=r*.42
        return ellipse(x,y,r,'url(#bore)')+p(`M${x} ${y-r}a${r*k} ${r} 0 0 1 0 ${2*r}a${r*k+d} ${r} 0 0 0 0 ${-2*r}`,'light')
            +(inside?ellipse(x,y,9,'#354f6d'):'')
    }
    let a=''
    for(const [start,end,r] of [[0,28,18],[28,106,20],[106,132,24],[132,148,36]]){
        let s=start*axial,e=end*axial
        a+=`<path d="M${s} ${-r}H${e}V${r}H${s}A${r*k} ${r} 0 0 1 ${s} ${-r}Z" fill="url(#steel)"/>`
        a+=ellipse(e,0,r,'url(#face)')
    }
    const e=148*axial
    for(let i=0;i<6;i++){
        const th=i*Math.PI/3
        a+=bore(e+Math.sin(th)*30*k,Math.cos(th)*30,3.5)
    }
    a+=bore(e,0,15,true)
    return text(184,181,'Изометрия (1:2)',7)+g('isometric',a,'transform="translate(183 230) scale(.5) rotate(30) translate(-64 -3)"')
}
function sheet(doc,font){
    const d=doc.drawing
    const study=(id,s)=>g('projection',s,`data-part="${id}"`)
    const body=study('section',longitudinal())+study('front',front())+study('detail',detail())+study('iso',iso())
    const notes=field(244,196,'note',d.note,5.3,'start')+text(244,205,'2. Неуказанные предельные отклонения размеров',5.3,'start')+text(249,214,'отверстий H14, валов h14, остальных ±IT14/2.',5.3,'start')
    return `<svg id="sheet" xmlns="http://www.w3.org/2000/svg" width="420mm" height="297mm" viewBox="0 0 420 297" role="img" aria-label="Корпус. Чертёж детали. Лист А3">
<defs>
<style>
@font-face{font-family:OpenGost;src:url(data:font/ttf;base64,${font}) format('truetype');font-display:swap}
#sheet text{font-family:OpenGost,sans-serif;fill:var(--ink-d,#182735);stroke:none}
#sheet{--cad:#172738;--ruler:#246b99;--cut:#142c40;--midline:#3a5772;--dim:#1d3043;--color-iso:#253e5d;background:#fff}
#sheet .border,#sheet .rules{fill:none;stroke:var(--ruler);stroke-width:.45}
#sheet .rules{stroke-width:.24}
#sheet .edge,#sheet .cut{stroke:var(--cad);stroke-width:.57;fill:none;stroke-linejoin:round}
#sheet .cut{fill:url(#hatch)}
#sheet .thin,#sheet .axis,#sheet .hiddenline,#sheet .mid,#sheet .plane{stroke:var(--dim);stroke-width:.245;fill:none}
#sheet .hiddenline{stroke:var(--midline);stroke-dasharray:3 1.65;stroke-width:.27}
#sheet .axis{stroke:var(--midline);stroke-dasharray:10 1.7 1.1 1.7;stroke-width:.225}
#sheet .mid{stroke-width:.38}#sheet .plane{stroke-width:1}
#sheet .tip{fill:var(--dim)}
#sheet .isometric{stroke:var(--color-iso);stroke-width:.8;stroke-linejoin:round}#sheet .light{fill:#7894b0;stroke:none}
#sheet.no-hatch .cut{fill:none}
#sheet.no-axis .axis,#sheet.no-dims .dims,#sheet.no-rough .rough,#sheet.no-hidden .hiddenline,#sheet.no-frame .frame{display:none}
#sheet.mono{--ruler:#172738;--midline:#172738}
</style>
<pattern id="hatch" width="2.8" height="2.8" patternTransform="rotate(45)" patternUnits="userSpaceOnUse"><path d="M0 0V2.8" stroke="#25435d" stroke-width=".42"/></pattern>
<linearGradient id="steel" x2="0" y2="1"><stop stop-color="#7895b7"/><stop offset=".18" stop-color="#dce8f4"/><stop offset=".32" stop-color="#f2f7fc"/><stop offset=".56" stop-color="#9bb6d3"/><stop offset=".82" stop-color="#597596"/><stop offset="1" stop-color="#8ba6c2"/></linearGradient>
<linearGradient id="face" x2=".95" y2=".8"><stop stop-color="#e6f0fa"/><stop offset=".65" stop-color="#c5d6e8"/><stop offset="1" stop-color="#adc4df"/></linearGradient>
<linearGradient id="bore" x2=".45" y2="1"><stop stop-color="#314964"/><stop offset=".58" stop-color="#587392"/><stop offset="1" stop-color="#bacde1"/></linearGradient>
</defs>
<rect width="420" height="297" fill="white"/>${frame(d)}${body}${study('notes',notes)}
<g id="additions"></g></svg>`
}
module.exports=sheet
