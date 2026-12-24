// The depth handle is registered to the existing isometric product rendering.
function panel(icon){
    const small=(text,value)=>'<div class="item">'+text+'<i class="spacer"></i><b>'+value+'</b></div>'
    const block=(s,content)=>'<section class="prop"><button data-prop>'+s+'<i class="spacer"></i>'+icon('ChevronUp',15)+'</button><div>'+content+'</div></section>'
    return `<aside class="right pull-panel">
        <h2>Выдавливание<i class="spacer"></i><button title="Закрыть" class="ib" data-close-pull>${icon('X')}</button></h2>
        <div class="picked">${icon('Layers',23)}<div><b>Торцевая грань</b><small>Фланец · Тело 1</small></div><i class="spacer"></i>${icon('Check',18)}</div>
        ${block('Профиль',small('Начало','От грани')+small('Направление','В одну сторону'))}
        ${block('Глубина','<label class="field">Расстояние<span class="fieldval focus"><input id="pull-mm" type="number" min="1" max="60" step="1" value="28"> мм</span></label>'+
        '<input type="range" min="1" max="60" id="pull-size" value="28" aria-label="Глубина выдавливания">'+small('Угол уклона','0°'))}
        ${block('Результат',small('Операция','Объединить')+small('Тело','Тело 1')+
          '<button class="check yes" id="show-pull">'+icon('Check',15)+'Предпросмотр</button>')}
        <div class="hint">${icon('MousePointer2',16)}Потяните стрелку на модели или введите глубину в миллиметрах.</div>
        <i class="spacer"></i>
        <div class="tree-foot"><button data-close-pull class="btn outline">Отмена</button><button data-apply-pull class="btn primary">${icon('Check',16)}Применить</button></div>
    </aside>`
}
const art=`<svg viewBox="0 0 1088 762" class="pull-art" aria-label="Предпросмотр выдавливания">
    <defs>
      <linearGradient id="pullwall" x1="0" y1="0" x2=".8" y2="1"><stop stop-color="#84dbff"/><stop offset=".23" stop-color="#56b6ff"/><stop offset=".53" stop-color="#1474eb"/><stop offset="1" stop-color="#174ca7"/></linearGradient>
    </defs>
    <g transform="translate(453 340)">
        <g id="pull-surface"></g>
        <path id="pull-line" fill="none" stroke="#f4fbff" stroke-width="2.1" stroke-dasharray="6 4"/>
        <circle cx="0" cy="0" r="4" fill="white" stroke="#1458ab" stroke-width="2"/>
        <g id="pull-tip">
            <g transform="rotate(149)" class="pull-grip">
                <path d="M-19 -6H4V-15L28 0L4 15V6H-19Z" fill="#1489ff" stroke="#f4fcff" stroke-width="2.7" stroke-linejoin="round"/>
                <rect x="-20" y="-20" width="50" height="40" fill="transparent"/>
            </g>
            <path d="M-24 15L-50 31H-87" stroke="#87c1ff" stroke-width="1.5" fill="none"/>
            <rect x="-176" y="12" width="105" height="38" rx="6" class="pull-label"/>
            <text id="pull-readout" fill="var(--ink)" text-anchor="middle" x="-123" y="37" font-size="17" font-weight="600"></text>
        </g>
    </g></svg>`
module.exports={panel,art}
