const iconDefs=require('./icons.cjs')
const svg = (name,px=18) => `<svg class="ico" width="${px}" height="${px}" aria-hidden="true"><use href="#i-${name}"/></svg>`
const button=(id,txt,icon,cls='',size=18,title=txt,after='')=>`<button class="${cls}" data-cmd="${id}" title="${title}" aria-label="${title}">${icon?svg(icon,size):''}${txt?'<span>'+txt+'</span>':''}${after}</button>`
const ib=(cmd,icon,hint,cls='ib',size=18)=>button(cmd,'',icon,cls,size,hint)
const sep='<i class="sep"></i>', gap='<i class="grow"></i>', down=svg('ChevronDown',13)
const more=(id,name,icon,cls='tool',size=18)=>button(id,name,icon,cls,size,name,down)
const small=(id,name,icon)=>button(id,name,icon,'small',21)
const big=(id,name,icon)=>button(id,name,icon,'large',30)
const group=(key,label,body)=>`<div class="group ${key}"><div class="row">${body}</div>${more('menu-'+key,label,'','group-title')}</div>`
const stack=(...list)=>'<div class="stack">'+list.join('')+'</div>'
function ribbon(){
    return `<div id="ribbon">
    <div class="chooser">${more('choose','Выбор','choose','large active',30)}</div>
    ${group('geo','Геометрия',big('auto','Автолиния','auto')+stack(small('line','Отрезок','line'),small('circle','Окружность','circle'))+stack(small('rect','Прямоугольник','rect'),small('arc','Дуга','arc'))+stack(small('center','Осевая','center'),small('hatch','Штриховка','hatch')))}
    ${group('edit','Правка',stack(ib('trim','trim','Обрезать','tile',22),ib('move','move','Переместить','tile',22))+stack(ib('fillet','fillet','Скруглить','tile',22),ib('mirror','mirror','Симметрия','tile',22))+stack(ib('chamfer','chamfer','Фаска','tile',22),ib('offset','offset','Смещение','tile',22)))}
    ${group('dim','Размеры',big('linear','Линейный','linear')+big('diameter','Диаметр','diameter')+big('radius','Радиус','radius')+big('angular','Угловой','angular'))}
    ${group('mark','Обозначения',stack(small('leader','Выноска','leader'),small('finish','Шероховатость','finish'))+stack(small('datum','База','datum'),small('tolerance','Допуск формы','tolerance'))+stack(small('text','Текст','text'),small('table','Таблица','table')))}
    ${group('views','Виды и разрезы',big('model','Из модели','viewModel')+big('proj','Проекция','projection')+big('cut','Разрез','cut')+big('section','Сечение','section')+big('detail','Выносной','detail'))}
    ${group('doc','Документ',stack(small('spec','Спецификация','spec'),small('check','Проверить','issue'))+big('print','Печать','Printer'))}
    </div>`
}
function header(logo) {
    return `<header>
    <button class="brand" data-cmd="home" title="Главное меню"><img width="146" src="${logo}" alt="Кинетра"></button>
    ${sep}<nav>${['Файл','Правка','Вид','Вставка','Инструменты','Справка'].map((m,i)=>button('list-'+i,m)).join('')}</nav>
    <div class="name">${svg('FilePenLine',18)}<strong id="caption">Корпус</strong><span> / </span><span id="doc-code">КНТ.104.012</span>${ib('save','CloudCheck','Сохранить локальную копию','saved',19)}</div>
    ${gap}<div class="quick">${ib('save','Save','Сохранить копию (Ctrl+S)')}${ib('undo','Undo2','Отменить (Ctrl+Z)')}${ib('redo','Redo2','Повторить (Ctrl+Y)')}</div>
    <label class="find">${svg('Search',16)}<input id="search" placeholder="Поиск команд" aria-label="Поиск команд" autocomplete="off"><kbd>Ctrl K</kbd></label>
    ${more('export','Экспорт','Download','primary',17)}
    </header>${ribbon()}`
}
function controls(){
    return `<section class="controls">
    ${ib('showtree','PanelLeftOpen','Показать дерево чертежа')}
    <div class="paper-tab">${svg('sheet',18)}<b>Лист 1</b>${more('sheets','А3','','format')}</div>
    ${ib('new','Plus','Новый лист','plus',17)}
    ${sep}${more('layers','Основной слой','Layers','tool current-layer',16)}
    ${sep}<button data-cmd="stroke" class="tool stroke" title="Тип линии"><i></i><span>Основная</span>${down}</button>
    ${more('weight','0,7 мм','','tool weight')}${sep}
    ${ib('snap','Magnet','Привязки','ib active',17)}${ib('ortho','ortho','Ортогональный режим')}${ib('grid','Grid2X2','Сетка (G)','ib',16)}${ib('axis','center','Осевые линии','ib active',18)}
    ${gap}${ib('refresh','RefreshCw','Обновить виды')}${sep}${more('present','Отображение','Eye','tool look',17)}
    </section>`
}
function sidebar(){
   return `<aside>
   <div class="side-head"><h2>Дерево чертежа</h2>${gap}${ib('filter','Search','Найти в дереве','ib',17)}${ib('hidetree','PanelLeftClose','Скрыть панель','ib',17)}</div>
   <input id="filter" hidden placeholder="Название вида или слоя" aria-label="Фильтр по дереву">
   <div id="tree"></div>
   <section id="properties">
     <div class="side-head"><h2>Свойства</h2>${gap}${ib('settings','SlidersHorizontal','Оформление листа','ib',17)}${ib('collapse','ChevronDown','Свернуть или развернуть свойства','ib',17)}</div>
     <div id="prop-body"></div>
   </section>
   </aside>`
}
function footer(){
    return `<footer><nav>${[['home','Главное меню','House'],['sketch','Скетчер','PenTool'],['modelView','3D-вид','Box'],['code','Программирование','CodeXml'],['drawing','ЕСКД','DraftingCompass']].map(([k,v,i])=>button(k,v,i,k==='drawing'?'current':'',18)).join('')}</nav>
    ${gap}<span class="coords"><em>X</em> <span id="x">0,00</span><em>Y</em> <span id="y">0,00</span> мм</span>
    ${sep}<span class="scale">Масштаб <b>1:1</b></span>${sep}${button('snap','Привязки','Magnet','enabled',16)}${sep}
    <div class="zoom">${ib('minus','Minus','Уменьшить','ib',16)}${more('zoom','100%','','tool')}${ib('plus','Plus','Увеличить','ib',16)}</div>${sep}${ib('focus','Maximize','На весь экран (F)','ib',17)}</footer>`
}
const icons='cube SquarePen Cloud CloudCheck Check ChevronDown ChevronRight Asterisk Plus Minus PenTool ListFilter Eye EyeOff LockKeyhole LockKeyholeOpen Settings2 Box Pencil FilePenLine FileText SquareDashed RotateCcw Trash2 CircleCheck Save FileDown FileImage FileType2 Printer Search Copy X Hand MousePointer2 Maximize Minimize ZoomIn ZoomOut PanelLeftClose PanelLeftOpen PanelRightOpen FolderOpen Layers Crosshair RefreshCw Undo2 Redo2 CircleHelp Ellipsis SlidersHorizontal Type Grid2X2 Magnet EllipsisVertical CircleDot Link2 AlignLeft Component Ruler NotebookPen'.split(' ')
module.exports=(logo,art)=>{
    const main=header(logo)+`<main>${sidebar()}<article>${controls()}
    <div id="work"><div id="paper">${art}</div>
    <div class="rail">${ib('pan','Hand','Переместить лист (пробел)')}${sep}${ib('plus','ZoomIn','Увеличить')}${ib('minus','ZoomOut','Уменьшить')}${ib('fit','fit','Вписать лист (0)','ib',20)}${sep}${ib('focus','Maximize','Скрыть панели (F)','ib',17)}</div>
    <div id="hint" hidden></div></div></article></main>`+footer()+
    '<div id="menu" hidden></div><div id="toast" role="status" hidden></div><dialog id="dialog"></dialog>'
    return iconDefs(icons.concat([...main.matchAll(/href="#i-([\w]+)"/g)].map(m=>m[1])))+main
}
