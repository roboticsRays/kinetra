'use strict'
const $=(s,el=document)=>el.querySelector(s), $$=(s,el=document)=>[...el.querySelectorAll(s)]
const btn=cmd=>$('[data-cmd="'+cmd+'"]')
const svg=(name,n=17)=>'<svg class="ico" width="'+n+'" height="'+n+'" aria-hidden="true"><use href="#i-'+name+'"/></svg>'
const esc=v=>String(v).replaceAll('&','&amp;').replaceAll('<','&lt;').replaceAll('"','&quot;')
const paper=$('#paper'),work=$('#work'),sheet=$('#sheet'),menu=$('#menu'),dialog=$('#dialog')
const fields={code:'Обозначение',name:'Наименование',material:'Материал',org:'Организация',author:'Разработал',note:'Примечание'}
const parts={
 root:['Корпус','FilePenLine'],paper:['Лист 1','sheet'],
 section:['Разрез А–А','cut'],front:['Вид на фланец','projection'],detail:['Элемент Б','detail'],iso:['Изометрия','cube'],
 notes:['Тех. требования','AlignLeft'],stamp:['Основная надпись','table'],
 layers:['Слои','Layers'],dims:['Размеры','linear'],axis:['Осевые линии','center'],rough:['Шероховатость','finish'],hatch:['Штриховка','hatch'],frame:['Рамка листа','sheet']
}
const children={root:['paper','layers'],paper:['section','front','detail','iso','notes','stamp'],layers:['dims','axis','rough','hatch','frame']}
const flags={snap:true,ortho:false,grid:false,dims:true,hatch:true,axis:true,rough:true,hidden:true,frame:true,blue:true}
const collapsed=new Set(innerHeight>=1100 ? [] : ['layers']),hidden=new Set()
const targets={paper:'.projection,.frame,#additions',stamp:'.stamp',section:'[data-part=section]',front:'[data-part=front]',detail:'[data-part=detail]',iso:'[data-part=iso]',notes:'[data-part=notes]'}
let selected='paper',tool='choose',z=1,tx=0,ty=0,drag=null,space=false,toastTimer,mark=null
const bounds=(v,a,b)=>Math.min(Math.max(a,v),b)
function zoom(value=1,x=0,y=0,reset=false){
    const nz=bounds(value,.35,5)
    tx=reset?0:x+(tx-x)*nz/z
    ty=reset?0:y+(ty-y)*nz/z
    z=nz
    const width=Math.min(work.clientWidth-(work.clientWidth>900?128:86),(work.clientHeight-(innerHeight<950?24:42))*420/297)
    paper.style.width=Math.max(1,width*z)+'px'
    paper.style.transform='translate(calc(-50% + '+tx+'px),calc(-50% + '+ty+'px))'
    $('span',btn('zoom')).textContent=Math.round(z*100)+'%'
}
new ResizeObserver(()=>zoom(z)).observe(work)
function notice(s){
    clearTimeout(toastTimer)
    $('#toast').textContent=s
    $('#toast').hidden=false
    toastTimer=setTimeout(()=>$('#toast').hidden=true,2600)
}
const visible=k=>k in flags?flags[k]:!hidden.has(k)
function tree(){
    const filter=$('#filter').value.trim().toLowerCase()
    const node=(key,level)=>{
        let [label,icon]=parts[key],sub=children[key],fold=collapsed.has(key),on=visible(key)
        let meta=({detail:'2,5:1',section:'1:1',front:'1:1',iso:'1:2',paper:'А3',layers:'5'})[key]||''
        let rows=sub&&(!fold||filter)?sub.map(k=>node(k,level+1)).join(''):''
        if(filter&&!rows&&!label.toLowerCase().includes(filter))return ''
        return '<div class="branch '+(selected===key?'chosen ':'')+(on?'':'off ')+key+'" style="--level:'+level+'">'+
            (sub?'<button class="fold" data-fold="'+key+'" aria-label="Ветка '+esc(label)+'" aria-expanded="'+!fold+'">'+svg(fold?'ChevronRight':'ChevronDown',14)+'</button>':'<i class="fold"></i>')+
            '<button class="target" data-select="'+key+'">'+svg(icon,17)+'<span>'+esc(label)+'</span></button><span class="counter">'+meta+'</span>'+
            (!['root','paper','layers'].includes(key)?'<button class="eye" data-eye="'+key+'" title="'+(on?'Скрыть':'Показать')+'">'+svg(on?'Eye':'EyeOff',15)+'</button>':
            '<button class="eye" data-cmd="'+(key==='root'?'format':key==='paper'?'sheets':'layers')+'" title="Параметры">'+svg('Ellipsis',16)+'</button>')+'</div>'+rows
    }
    $('#tree').innerHTML=node('root',0)||'<p>Совпадений нет</p>'
}
function toggle(k,title){
    return '<label class="toggle">'+title+'<input type="checkbox" data-flag="'+k+'" '+(visible(k)?'checked':'')+'></label>'
}
const prop=(s,v,key)=>'<div class="prop-row">'+s+'<button class="val" data-cmd="'+key+'">'+v+svg('ChevronDown',14)+'</button></div>'
function props(){
    let p=''
    if(['paper','root'].includes(selected)){
        p=prop('Формат','А3','sheets')+prop('Ориентация','Альбомная','orientation')+prop('Масштаб','1:1','sheetScale')
          +toggle('axis','Осевые линии')+toggle('dims','Размеры')+toggle('hatch','Штриховка')
    }else if(['notes','stamp'].includes(selected)){
        p=toggle(selected,'Показывать на листе')+Object.keys(fields).filter(k=>selected==='notes'?k==='note':k!=='note').map(k=>'<div class="prop-row">'+fields[k]+'<input readonly data-cmd="format" value="'+esc($('[data-field='+k+']').textContent)+'"></div>').join('')
    }else if(selected==='layers'||children.layers.includes(selected)){
        p=children.layers.map(k=>toggle(k,parts[k][0])).join('')+toggle('hidden','Скрытые линии')
    }else{
        p=prop('Вид',parts[selected][0],'views')+prop('Масштаб',({detail:'2,5:1',iso:'1:2'})[selected]||'1:1','viewZoom')
            +toggle(selected,'Показывать на листе')+toggle('axis','Осевые линии')+toggle('dims','Размеры')+toggle('hidden','Скрытые линии')
    }
    $('#prop-body').innerHTML=p+'<button class="form-link" data-cmd="format">'+svg('SquarePen',16)+'Основная надпись</button>'
}
function viewBounds(part){
    const b=part.getBBox()
    // The title block has local coordinates translated to the bottom right corner.
    const origin=new DOMPoint(b.x,b.y).matrixTransform(sheet.getCTM().inverse().multiply(part.getCTM()))
    return {x:origin.x,y:origin.y,width:b.width,height:b.height}
}
function redraw(){
    for(const k of Object.keys(targets)){
        if(k==='paper')continue
        const part=$(targets[k])
        part.classList.toggle('is-active',selected===k)
        part.style.display=visible(k)?'':'none'
    }
    for(const k of ['dims','axis','rough','hatch','hidden','frame'])sheet.classList.toggle('no-'+k,!flags[k])
    sheet.classList.toggle('mono',!flags.blue)
    $('#selection')?.remove()
    const active=$('.is-active',sheet)
    if(active&&active.getClientRects().length){
        const b=viewBounds(active)
        const outline=document.createElement('div')
        outline.id='selection'
        Object.assign(outline.style,{left:b.x/4.2+'%',top:b.y/2.97+'%',width:b.width/4.2+'%',height:b.height/2.97+'%'})
        paper.append(outline)
    }
    work.classList.toggle('grid',flags.grid)
    for(const k of ['snap','ortho','grid','axis'])btn(k).classList.toggle('active',flags[k])
    $('footer [data-cmd=snap]').classList.toggle('enabled',flags.snap)
    tree();props()
}
function select(k){selected=k;redraw()}
function toggleKey(k){
    if(k in flags)flags[k]=!flags[k]
    else if(k in targets){if(hidden.has(k))hidden.delete(k);else hidden.add(k)}
    redraw()
}
if(innerWidth<810)document.body.classList.add('no-side')

// Preserve complete tool groups in their menus even when individual shortcuts no longer fit.
const ribbon=$('#ribbon')
function fitRibbon(){
    $$('.trimmed',ribbon).forEach(n=>n.classList.remove('trimmed'))
    for(const s of ['.mark .stack:last-child','.doc .stack','.geo .stack:last-child','.geo .large','.edit .stack:last-child','.dim .large:last-child','.views .large:nth-child(4)','.mark .stack:nth-child(2)','.geo .stack:nth-child(3)','.views .large:last-child','.dim .large:nth-child(3)']){
        if(ribbon.scrollWidth<=ribbon.clientWidth+1)break
        $(s,ribbon)?.classList.add('trimmed')
    }
}
window.addEventListener('resize',fitRibbon)
fitRibbon()
const allCommands=new Map($$('button[data-cmd]',ribbon).filter(b=>b.title).map(b=>[b.dataset.cmd,b.title]))
const groups={}
for(const g of $$('.group'))groups[$('.group-title',g).dataset.cmd]=$$('.row button',g).map(b=>b.dataset.cmd)
const labels={home:'Главное меню',save:'Сохранить копию',print:'Печать',undo:'Отменить',redo:'Повторить',svg:'Скачать SVG',pdf:'Печать / Сохранить PDF',png:'Скачать PNG',focus:'Скрыть панели',fit:'Вписать лист',pan:'Панорамирование',format:'Основная надпись',settings:'Оформление листа',axis:'Осевые линии',grid:'Сетка',snap:'Привязки',ortho:'Ортогональный режим',dims:'Размеры',rough:'Шероховатость',hatch:'Штриховка',hidden:'Скрытые линии',frame:'Рамка листа',blue:'Синяя рамка',help:'Управление макетом',layers:'Слои',hidetree:'Скрыть панель',showtree:'Показать дерево',new:'Новый лист',drawing:'Лист 1 · А3',refresh:'Обновить виды',modelView:'3D-вид',sheets:'Параметры листа',stroke:'Тип линии',reset:'Сбросить положение листа',clear:'Убрать добавленные линии'}
const menus={
 ...groups,'list-0':['home','save','format','pdf','svg','png'],'list-1':['undo','redo','clear','format'],
 'list-2':['fit','pan','focus','grid','axis','dims','layers'],'list-3':['model','proj','cut','section','detail','leader','text','table'],
 'list-4':['snap','ortho','settings','refresh','check'],'list-5':['help'],
 export:['pdf','svg','png'],present:['grid','dims','axis','hidden','rough','hatch','frame','blue'],layers:['dims','axis','rough','hatch','frame'],
 zoom:['50%','75%','100%','125%','150%','200%','fit'],sheets:['drawing','format','settings'],views:['section','front','detail','iso'].map(k=>'view-'+k),
 stroke:['Основная','Тонкая','Штриховая','Осевая'],weight:['0,25 мм','0,35 мм','0,5 мм','0,7 мм','1,0 мм']
}
const keys={save:'Ctrl+S',undo:'Ctrl+Z',redo:'Ctrl+Y',focus:'F',fit:'0',pan:'Пробел',grid:'G',line:'L',circle:'C',linear:'D',print:'Ctrl+P'}
function closeMenu(){menu.hidden=true}
function showMenu(anchor,items){
    menu.anchor=anchor
    menu.innerHTML=items.map(k=>{
        const tool=btn(k),name=labels[k]||allCommands.get(k)||(k.startsWith('view-')?parts[k.slice(5)][0]:k)
        let symbol=tool?.querySelector('use')?.getAttribute('href')?.slice(3)
        if(k in flags)symbol=flags[k]?'Check':''
        if(k==='pdf'||k==='svg')symbol='FileDown'
        if(k==='png')symbol='FileImage'
        return '<button data-cmd="'+k+'">'+(symbol?svg(symbol,17):'<i style="width:17px"></i>')+esc(name)+'<small>'+(keys[k]||'')+'</small></button>'
    }).join('')||'<p>Команда не найдена</p>'
    menu.hidden=false
    const box=anchor.getBoundingClientRect()
    menu.style.left=Math.max(6,Math.min(innerWidth-menu.offsetWidth-7,box.left))+'px'
    menu.style.top=(box.bottom+menu.offsetHeight+6<=innerHeight?box.bottom+4:Math.max(7,box.top-menu.offsetHeight-4))+'px'
}
function modal(title,content,submit,accept='Применить'){
    closeMenu()
    dialog.innerHTML='<form><div class="dialog-head"><h2>'+esc(title)+'</h2><button class="ib" type="button" aria-label="Закрыть">'+svg('X')+'</button></div>'+content+
        '<div class="dialog-actions">'+(submit?'<button type="button">Отмена</button>':'')+'<button type="submit" class="primary">'+(submit?accept:'Закрыть')+'</button></div></form>'
    $$('[type=button]',dialog).forEach(b=>b.onclick=()=>dialog.close())
    $('form',dialog).onsubmit=e=>{e.preventDefault();const data=new FormData(e.target);dialog.close();submit?.(data)}
    dialog.showModal()
}
const fieldState=()=>Object.fromEntries(Object.keys(fields).map(k=>[k,$('[data-field='+k+']').textContent]))
const undo=[],redo=[],added=$('#additions')
function state(){return {values:fieldState(),marks:added.innerHTML}}
function syncHistory(){
    btn('undo').disabled=!undo.length
    btn('redo').disabled=!redo.length
}
function remember(){
    undo.push(state());redo.length=0;syncHistory()
}
function restore({values,marks}){
    for(const [k,v] of Object.entries(values))$$('[data-field='+k+']').forEach(t=>t.textContent=v)
    $('#caption').textContent=parts.root[0]=values.name
    $('#doc-code').textContent=values.code
    document.title=values.name+' · Чертёж ЕСКД — Кинетра'
    added.innerHTML=marks
    redraw();syncHistory()
}
function editStamp(){
    const prev=state()
    modal('Основная надпись',Object.keys(fields).map((k,i)=>'<label class="formfield">'+fields[k]+'<input '+(i<2?'required':'')+' maxlength="'+[20,18,32,14,12,60][i]+'" name="'+k+'" value="'+esc(prev.values[k])+'"></label>').join(''),
      data=>{remember();restore({...prev,values:Object.fromEntries(data)})})
}
function cleanSheet(){
    const copy=sheet.cloneNode(true)
    $$('.is-active',copy).forEach(n=>n.classList.remove('is-active'))
    $('#preview',copy)?.remove()
    copy.removeAttribute('id')
    copy.id='sheet'
    copy.insertBefore(document.createComment($('#licenses').textContent.replaceAll('--','—')),copy.firstChild)
    return new XMLSerializer().serializeToString(copy)
}
function download(blob,ext){
    const link=document.createElement('a')
    link.href=URL.createObjectURL(blob)
    link.download=fieldState().code+' — '+fieldState().name+'.'+ext
    link.click()
    setTimeout(()=>URL.revokeObjectURL(link.href),8000)
}
async function output(kind){
    if(kind==='save'){
        // Keep a self-contained offline copy, including edited title and added objects.
        const doc=document.documentElement.cloneNode(true)
        $('#preview',doc)?.remove()
        $('#menu',doc).hidden=true
        $('#toast',doc).hidden=true
        $('#hint',doc).hidden=true
        $('body',doc).className=''
        const script=$$('script',doc).at(-1)
        const prefs=JSON.stringify({flags,hidden:[...hidden]})
        script.textContent=script.textContent.slice(0,script.textContent.lastIndexOf('// initial presentation'))+'// initial presentation\nrestorePrefs('+prefs+')'
        download(new Blob(['<!doctype html>'+doc.outerHTML],{type:'text/html;charset=utf-8'}),'html')
    }else{
        const blob=new Blob([cleanSheet()],{type:'image/svg+xml;charset=utf-8'})
        if(kind==='svg')return download(blob,kind)
        const img=new Image()
        img.src=URL.createObjectURL(blob)
        try{
            await img.decode()
            const c=document.createElement('canvas')
            c.width=3360;c.height=2376
            c.getContext('2d').drawImage(img,0,0,c.width,c.height)
            c.toBlob(file=>file?download(file,'png'):notice('Ошибка экспорта'),'image/png')
        }catch{notice('Не удалось получить PNG. Попробуйте SVG.')}
        finally{URL.revokeObjectURL(img.src)}
    }
}
function workspace(n){
    if(n===4)return fit()
    if(window.parent!==window)window.parent.postMessage({workspace:n},'*')
    else location.href='Кинетра.html#'+['home','sketch','model','code'][n]
}
const fit=()=>zoom(1,0,0,true)
function viewZoom(k){
    if(k==='paper'||!targets[k])return fit()
    if(k==='stamp')flags.frame=true
    hidden.delete(k);select(k)
    const b=viewBounds($(targets[k]))
    const base=paper.getBoundingClientRect().width/z/420
    const scale=Math.min(5,(work.clientWidth-140)/b.width/base,(work.clientHeight-70)/b.height/base)
    tx=(210-b.x-b.width/2)*base*z;ty=(148.5-b.y-b.height/2)*base*z
    zoom(scale)
}
function activate(k){
    $('#preview')?.remove()
    mark=null
    tool=k
    $$('.active',ribbon).forEach(el=>el.classList.remove('active'))
    btn(k)?.classList.add('active')
    btn('pan').classList.toggle('active',k==='pan')
    work.classList.toggle('pan',k==='pan')
    work.classList.toggle('drawing',!['pan','choose'].includes(k))
    const hint=$('#hint')
    hint.hidden=['choose','pan'].includes(k)
    hint.textContent=(allCommands.get(k)||'')+' · '+(k==='circle'?'Укажите центр, затем точку окружности':'Укажите две точки на листе')+'   ·   Esc — выбор'
}
function command(k,from){
    closeMenu()
    if(k in flags)return toggleKey(k)
    if(menus[k])return showMenu(from,menus[k])
    if(k.startsWith('view-'))return viewZoom(k.slice(5))
    if(k.endsWith('%'))return zoom(parseInt(k)/100)
    if(menus.stroke.includes(k)){
        $('.stroke span').textContent=k
        $('.stroke i').style.borderTopStyle=['Штриховая','Осевая'].includes(k)?'dashed':'solid'
        return
    }
    if(menus.weight.includes(k)){$('.weight span').textContent=k;return}
    switch(k){
    case 'home':case 'sketch':case 'modelView':case 'code':case 'drawing':return workspace(['home','sketch','modelView','code','drawing'].indexOf(k))
    case 'focus':document.body.classList.toggle('focus');fitRibbon();fit();return
    case 'showtree':case 'hidetree':document.body.classList.toggle('no-side');return fit()
    case 'collapse':$('#properties').classList.toggle('folded');return
    case 'format':return editStamp()
    case 'filter':{
        const input=$('#filter')
        input.hidden=!input.hidden;input.value='';tree()
        if(!input.hidden)input.focus()
        return
    }
    case 'settings':
        return modal('Оформление листа',['blue','frame','hidden','axis','dims','rough','hatch'].map(k=>'<label class="toggle">'+labels[k]+'<input type="checkbox" name="'+k+'" '+(flags[k]?'checked':'')+'></label>').join(''),d=>{
           for(const k of ['blue','frame','hidden','axis','dims','rough','hatch'])flags[k]=d.has(k)
           redraw()
        })
    case 'plus':return zoom(z*1.2)
    case 'minus':return zoom(z/1.2)
    case 'fit':return fit()
    case 'viewZoom':return viewZoom(selected)
    case 'sheetScale':case 'orientation':return modal('Параметры листа','<p>А3 · 420 × 297 мм · Альбомная ориентация</p><p>Основной масштаб 1:1, элемент Б — 2,5:1, изометрия — 1:2. Масштаб просмотра можно менять колёсиком мыши.</p>')
    case 'refresh':redraw();fit();return notice('Виды обновлены')
    case 'check':{
        const empty=Object.entries(fieldState()).filter(([,v])=>!v.trim()).map(([k])=>fields[k])
        return modal('Проверка заполнения','<p>'+ (empty.length?'Не заполнены поля '+empty.join(', '):'Все поля основной надписи заполнены.')+'</p><p>Видимых проекций — '+['section','front','detail','iso'].filter(visible).length+' из 4.</p>')
    }
    case 'help':return modal('Чертёж · Кинетра','<p>Колёсико меняет масштаб, пробел и перетаскивание двигают лист. Нажмите 0 для показа листа целиком или F для скрытия панелей.</p><p>Щёлкните вид в дереве, чтобы открыть его свойства. Двойной щелчок увеличивает вид. Дважды щёлкните основную надпись для редактирования.</p><p>Это интерактивный макет. На листе можно провести отрезок, окружность, прямоугольник или линейный размер. Esc возвращает инструмент выбора.</p>')
    case 'pdf':case 'print':return window.print()
    case 'svg':case 'png':case 'save':return output(k)
    case 'undo':if(undo.length){redo.push(state());restore(undo.pop())}return
    case 'redo':if(redo.length){undo.push(state());restore(redo.pop())}return
    case 'clear':if(added.children.length){remember();added.replaceChildren()}return
    case 'pan':return activate(tool==='pan'?'choose':'pan')
    case 'choose':case 'line':case 'circle':case 'rect':case 'linear':case 'auto':case 'center':return activate(k)
    case 'cut':case 'section':case 'detail':case 'proj':case 'model':return viewZoom(({cut:'section',section:'section',detail:'detail',proj:'front',model:'iso'})[k])
    default:notice((allCommands.get(k)||labels[k]||k)+' · Команда показана для примера')
    }
}

// Construct overlays in drawing units so that exports, zoom and mouse coordinates agree.
function point(e){
    const r=paper.getBoundingClientRect()
    const round=n=>flags.snap?Math.round(n):Math.round(n*100)/100
    const p={x:round((e.clientX-r.left)*420/r.width),y:round((e.clientY-r.top)*297/r.height)}
    if(mark&&flags.ortho&&['line','center','auto'].includes(tool)){
        if(Math.abs(p.x-mark.x)>Math.abs(p.y-mark.y))p.y=mark.y
        else p.x=mark.x
    }
    return p
}
function overlay(a,b){
    const dx=b.x-a.x,dy=b.y-a.y,len=Math.hypot(dx,dy)
    const style=$('.stroke span').textContent
    const dashed={'Осевая':'10 1.7 1.1 1.7','Штриховая':'4 1.5'}[style]||'none'
    let w=parseFloat($('.weight span').textContent.replace(',','.'))
    let start=a.x+' '+a.y
    let shape='<path d="M'+start+'L'+b.x+' '+b.y+'"/>'
    if(tool==='circle')shape='<circle cx="'+a.x+'" cy="'+a.y+'" r="'+len+'"/>'
    if(tool==='rect')shape='<path d="M'+start+'h'+dx+'v'+dy+'h'+(-dx)+'Z"/>'
    if(tool==='center')return '<path d="M'+start+'L'+b.x+' '+b.y+'" class="axis"/>'
    if(tool==='linear'){
        const angle=Math.atan2(dy,dx)*180/Math.PI
        const caption=len.toLocaleString('ru-RU',{maximumFractionDigits:2})
        return '<g transform="translate('+start+') rotate('+angle+')" class="dims">'+
          '<path class="thin" d="M0 0V-12M'+len+' 0V-12M0 -10H'+len+'"/>'+
          '<path class="tip" d="M0 -10l4 -.6v1.2ZM'+len+' -10l-4 -.6v1.2Z"/>'+
          '<text font-size="5.5" text-anchor="middle" transform="translate('+len/2+' -12) rotate('+(Math.abs(angle)>90?180:0)+') skewX(-13)">'+caption+'</text></g>'
    }
    if(style==='Тонкая')w=Math.min(.35,w)
    return '<g stroke="currentColor" stroke-width="'+w+'" stroke-dasharray="'+dashed+'" fill="none">'+shape+'</g>'
}
const hit=target=>target.closest('[data-part]')?.dataset.part||(target.closest('.stamp')?'stamp':'paper')
work.addEventListener('pointerdown',e=>{
    if(e.target.closest('.rail'))return
    closeMenu()
    if(e.button===1||e.button===0&&(space||tool==='pan')){
        e.preventDefault()
        drag={id:e.pointerId,x:e.clientX-tx,y:e.clientY-ty}
        work.setPointerCapture(e.pointerId)
        work.classList.add('dragging')
        return
    }
    if(e.button!==0)return
    if(tool==='choose')return select(hit(e.target))
    if(!sheet.contains(e.target))return
    const p=point(e)
    if(mark){
        if(p.x===mark.x&&p.y===mark.y)return
        const shape=overlay(mark,p)
        remember()
        added.insertAdjacentHTML('beforeend',shape)
        mark=tool==='auto'?p:null
        $('#preview')?.remove()
    }else mark=p
})
work.addEventListener('dblclick',e=>{
    if(tool!=='choose'||!sheet.contains(e.target))return
    const k=hit(e.target)
    if(k==='stamp'||k==='notes')editStamp()
    else viewZoom(k)
})
work.addEventListener('pointermove',e=>{
    if(drag){
        tx=e.clientX-drag.x;ty=e.clientY-drag.y;zoom(z)
        return
    }
    const p=point(e)
    for(const [id,n] of [['x',p.x],['y',297-p.y]])$('#'+id).textContent=n.toFixed(2).replace('.',',')
    if(!mark)return
    if(!$('#preview'))sheet.insertAdjacentHTML('beforeend','<g pointer-events="none" id="preview" color="#0866ee"></g>')
    $('#preview').innerHTML=overlay(mark,p)
})
work.addEventListener('lostpointercapture',()=>{drag=null;work.classList.remove('dragging')})
work.addEventListener('wheel',e=>{
    e.preventDefault()
    const r=work.getBoundingClientRect()
    zoom(z*(e.deltaY>0?1/1.14:1.14),e.clientX-r.left-r.width/2,e.clientY-r.top-r.height/2)
},{passive:false})
let previousPick
document.addEventListener('click',e=>{
    if(e.target.closest('dialog'))return
    const cmd=e.target.closest('[data-cmd]')
    if(cmd){
        if(!menu.hidden&&cmd===menu.anchor){closeMenu();return}
        return command(cmd.dataset.cmd,cmd)
    }
    if(e.target.closest('.find'))return
    closeMenu()
    const row=e.target.closest('[data-select],[data-eye],[data-fold]')
    if(!row)return
    const {fold,select:key,eye}=row.dataset
    if(eye)return toggleKey(eye)
    if(fold){
        if(collapsed.has(fold))collapsed.delete(fold)
        else collapsed.add(fold)
        return tree()
    }
    if(previousPick?.key===key&&e.timeStamp-previousPick.time<420){
        previousPick=null
        if(key==='stamp'||key==='notes')return editStamp()
        if(targets[key])return viewZoom(key)
    }
    previousPick={key,time:e.timeStamp}
    select(key)
})
document.addEventListener('change',e=>{
    if(e.target.dataset.flag)toggleKey(e.target.dataset.flag)
})
$('#filter').oninput=tree
const search=$('#search')
search.oninput=()=>{
    const q=search.value.trim().toLowerCase()
    const options=[...allCommands.keys(),...Object.keys(labels)].filter(k=>(allCommands.get(k)||labels[k]).toLowerCase().includes(q))
    if(q)showMenu($('.find'),[...new Set(options)].slice(0,12))
    else closeMenu()
}
search.onkeydown=e=>{
    if(e.key==='Enter'&&!menu.hidden){
        e.preventDefault()
        const action=$('button',menu)
        if(action){search.value='';search.blur();action.click()}
    }
}
window.addEventListener('keydown',e=>{
    if(dialog.open)return
    if(e.key==='Escape'){
        closeMenu();activate('choose');select('paper')
        if(document.activeElement===search){search.value='';search.blur()}
        if(document.activeElement===$('#filter'))command('filter')
        if(document.body.classList.contains('focus'))command('focus')
        return
    }
    if(e.target.matches('input,textarea'))return
    const ctrl=e.ctrlKey||e.metaKey
    if(ctrl&&e.code==='KeyK'){e.preventDefault();search.focus();return}
    const k=ctrl?({KeyS:'save',KeyY:'redo',KeyZ:e.shiftKey?'redo':'undo'})[e.code]:
        ({Digit0:'fit',KeyL:'line',KeyD:'linear',KeyC:'circle',KeyG:'grid',KeyF:'focus',Equal:'plus',Minus:'minus',NumpadAdd:'plus',NumpadSubtract:'minus'})[e.code]
    if(k){e.preventDefault();command(k);return}
    if(!ctrl&&e.code==='Space'){e.preventDefault();space=true;work.classList.add('pan')}
    if(!ctrl&&/^[1-5]$/.test(e.key))workspace(+e.key-1)
})
function release(){space=false;work.classList.toggle('pan',tool==='pan')}
window.addEventListener('keyup',e=>{if(e.code==='Space')release()})
window.addEventListener('blur',release)
window.addEventListener('resize',closeMenu)
function restorePrefs(p){
    Object.assign(flags,p.flags)
    for(const k of p.hidden)hidden.add(k)
    restore(state());activate('choose');fit()
}
// initial presentation
restorePrefs({flags:{},hidden:[]})
