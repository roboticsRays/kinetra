// Run from the repository root with Node and lucide. All assets are embedded in the demo.
const fs=require('node:fs'),path=require('node:path')
const lucide=require('lucide')
const dir=path.resolve(__dirname,'../../output/Kinetra-UI')
const read=file=>fs.readFileSync(path.join(__dirname,file),'utf8')
const asset=file=>'data:image/'+(file.endsWith('svg')?'svg+xml':'png')+';base64,'+fs.readFileSync(path.resolve(__dirname,'../../',file)).toString('base64')
const icon=(name,size=18,cls='icon')=>{
    if(!lucide[name])throw Error(name)
    return '<svg class="'+cls+'" width="'+size+'" height="'+size+'" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">'+
        lucide[name].map(([tag,attr])=>'<'+tag+' '+Object.entries(attr).map(([k,v])=>k+'="'+v+'"').join(' ')+'/>').join('')+'</svg>'
}
const themeButton='<button class="ib theme-switch" title="Включить светлую тему" aria-label="Включить светлую тему">'+icon('Sun',19,'daylight')+icon('Moon',18,'moonlight')+'</button>'
const palette=read('palette.css').replace('@@MARK@@',asset('website/logo.svg'))
const themeScript=`
function changeTheme(night){
    document.documentElement.classList.toggle('night',night)
    const label=night?'Включить светлую тему':'Включить тёмную тему'
    document.querySelectorAll('.theme-switch').forEach(button=>{
        button.title=label
        button.setAttribute('aria-label',label)
        button.onclick=e=>{
            e.stopPropagation()
            if(window===window.parent)changeTheme(!night)
            else window.parent.postMessage({theme:!night},'*')
        }
    })
    const child=document.querySelector('#eskd iframe')
    if(child)child.contentWindow.postMessage({theme:night},'*')
}
changeTheme(document.documentElement.classList.contains('night'))
`
function drawing(){
    const paper='<button class="ib" id="palette-paper" title="Цвет бумаги" aria-label="Белая бумага" aria-pressed="false">'+icon('Contrast',17,'ico')+'</button>'
    return fs.readFileSync(path.join(dir,'Чертёж.html'),'utf8')
        .replace('<html lang="ru">','<html class="night" lang="ru">')
        .replace('</head>',()=>'<style>'+palette+read('drawing.css')+'</style></head>')
        .replace('<div class="quick">',()=>paper+themeButton+'<div class="quick">')
        .replace('if(innerWidth<810)','if(innerWidth>0&&innerWidth<810)')
        .replace(/<symbol\b[\s\S]*?<\/symbol>/g,s=>s.replace(/(stroke|fill)="#([a-f0-9]{6})"/g,'$1="var(--symbol-$2,#$2)"'))
        .replace('<span>ЕСКД</span></button></nav>',()=>'<span>ЕСКД</span></button><button data-cmd="sim">'+icon('Orbit',18,'ico')+'<span>Симуляция</span></button></nav>')
        .replace("else location.href='Кинетра.html#'+['home','sketch','model','code'][n]","else location.href='Кинетра-Тёмная.html#'+['home','sketch','model','code','eskd','sim'][n]")
        .replace("case 'home':case 'sketch':","case 'sim':return workspace(5)\n    case 'home':case 'sketch':")
        .replace('/^[1-5]$/','/^[1-6]$/')
        // The drawing editor's Save action replaces the final initialisation block.
        .replace('// initial presentation\nrestorePrefs(',()=>themeScript+`
window.addEventListener('message',e=>{
    if(e.source===parent&&typeof e.data?.theme==='boolean')changeTheme(e.data.theme)
})
document.getElementById('palette-paper').onclick=e=>{
    const on=document.documentElement.classList.toggle('white-paper')
    e.currentTarget.setAttribute('aria-pressed',String(on))
    e.currentTarget.classList.toggle('active',on)
}
// initial presentation
restorePrefs(`)
}
const simulationIcon='<svg class="pict" viewBox="0 0 56 56" fill="none" stroke-linecap="round"><circle cx="28" cy="28" r="13" fill="#287cf3"/><g stroke="#65bdff" stroke-width="2.8" transform="rotate(-32 28 28)"><ellipse cx="28" cy="28" rx="26" ry="12"/><ellipse cx="28" cy="28" rx="12" ry="26"/></g><circle cx="12" cy="44" r="4" fill="#b9ddff"/></svg>'
const source=fs.readFileSync(path.join(dir,'Кинетра.html'),'utf8')
const frame=/<iframe [\s\S]*?<\/iframe>/
if(!frame.test(source))throw Error('Missing drawing screen')
const pull=require('./pull.cjs')
const lab=require('./lab.cjs')({asset,icon})
const homeButton='<button data-go="5">'+simulationIcon+'<div><b>Симуляция</b><small>Робот и полигон</small></div><i class="spacer"></i>'+icon('ChevronRight',15)+'</button>'
const simTab='<button class="btn " data-go="5">'+icon('Orbit')+'Симуляция</button>'
const segmented='<div class="modes"><button class="active" data-go="3">'+icon('CodeXml',16)+'Код</button><button data-go="6">'+icon('CircuitBoard',16)+'Схема</button></div>'
const clip='<svg width="0" height="0" style="position:absolute" aria-hidden="true"><defs><clipPath id="motor-bounds" clipPathUnits="objectBoundingBox"><path transform="scale(.00166667 .0025)" d="M66 297 Q65 285 74 282 L97 269 C86 228 96 186 121 171 L150 157 Q162 153 174 156 L199 144 Q207 132 223 125 L248 115 Q262 110 275 113 L422 47 Q426 43 437 40 L463 31 C532 11 584 185 517 207 L489 221 L344 285 L326 295 L309 307 Q298 312 287 310 L261 323 Q255 334 243 339 L202 355 C167 364 134 335 121 310 L97 323 C79 331 65 312 66 297Z"/></clipPath></defs></svg>'
let page=source.replace(frame,'<!--DRAWING-->')
    .replace('<html lang="ru">','<html class="night" lang="ru">')
    .replace('Кинетра — Макет интерфейса','Кинетра · Тёмная тема')
    .replace('</head>',()=>'<style>'+palette+read('night.css')+read('lab.css')+'</style></head>')
    .replace(/(<img src="#iso.png"[^>]+>)/,s=>s+pull.art)
    .replace(/<main class="screen model"[\s\S]*?<\/aside><\/div><footer>/,s=>s.replace('</aside></div><footer>','</aside>'+pull.panel(icon)+'</div><footer>'))
    .replace('<body>','<body>'+clip)
    .replaceAll('<div class="account">','<div class="account">'+themeButton)
    .replace(/(<div class="quick">[\s\S]*?)(<\/div>\s*<div class="section-title projects">)/,(_,a,b)=>a+homeButton+b)
    .replace('СК.01.004  ·  Опора вала</b><span>ЕСКД</span><span>Опора вала','КНТ.104.012  ·  Корпус</b><span>ЕСКД</span><span>Корпус')
    .replaceAll('</nav>',simTab+'</nav>')
    .replace('<div class="codetools">','<div class="codetools">'+segmented+'<i class="vr"></i>')
    .replace('["home","sketch","model","code","eskd"]','["home","sketch","model","code","eskd","sim","circuit"]')
    .replace("Программирование','ЕСКД']","Программирование','ЕСКД','Симуляция']")
    .replace('e.data.workspace>4','e.data.workspace>6')
    .replace('function openWorkspace(e){',`addEventListener('message',e=>{
        if(e.source===document.querySelector('#eskd iframe').contentWindow&&typeof e.data?.theme==='boolean')changeTheme(e.data.theme)
    })
    function openWorkspace(e){`)
    .replace('Пять экранов','Шесть разделов').replaceAll('1–5','1–6').replace('/^[1-5]$/','/^[1-6]$/')
    .replace("['Чертёж ЕСКД',()=>visit(4)]","['Чертёж ЕСКД',()=>visit(4)],['Симуляция',()=>visit(5)],['Схема Arduino',()=>visit(6)]")
    .replace(" if('go' in d)"," if('config' in d)return show(b,[['Тёмная тема',()=>changeTheme(true)],['Светлая тема',()=>changeTheme(false)]])\n if('go' in d)")
const header=page.match(/<main class="screen model" id="model">(<header>[\s\S]*?<\/header>)/)[1]
const nav=page.match(/<footer>(<nav>[\s\S]*?<\/nav>)/)[1].replace('btn on','btn ')
function screen(id,index,name,content){
    const tabs=nav.replace('class="btn " data-go="'+index+'"','class="btn on" data-go="'+index+'"')
    return '<main class="screen '+id+'" id="'+id+'">'+header.replace('Опора вала',name)+content.body+
        '<footer>'+tabs+'<i class="spacer"></i><div class="status">'+content.status+'</div></footer></main>'
}
const extra=screen('sim',5,'DriveBot',lab.sim)+screen('circuit',3,'Светодиод',lab.circuit)
const doc=drawing().replaceAll('&','&amp;').replaceAll('"','&quot;').replaceAll('<','&lt;')
page=page.replace('<div id="pop"',()=>extra+'<div id="pop"')
    .replace('</script></body>',()=>'\n'+themeScript+read('app.js')+'</script></body>')
    .replace('<!--DRAWING-->',()=>'<iframe title="Чертёж ЕСКД" style="border:0;width:100%;height:100%" srcdoc="'+doc+'"></iframe>')
if(!page.includes('id="sim"')||!page.includes('class="night"')||!page.includes('function changeTheme(night)'))throw Error('Failed to assemble the demo')
fs.writeFileSync(path.join(dir,'Кинетра-Тёмная.html'),page)
