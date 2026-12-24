{

// Prototype playback is independent of the CAD engine and of real Arduino hardware.
const sim=$('#sim'),bench=$('#circuit')
const timecode=t=>'00:'+ (t/1000).toFixed(1).padStart(4,'0').replace('.',',')
const setText=(id,text)=>document.getElementById(id).textContent=text
const timeline=$('#position')
const drivePath=$('#drive-route')
const lengthMM=drivePath.getTotalLength()
const clamp=(v,min,max)=>Math.max(min,Math.min(v,max))
function pose(t){
    const s=clamp(t/6000,0,1)*lengthMM
    const a=drivePath.getPointAtLength(Math.max(0,s-1)),p=drivePath.getPointAtLength(s),b=drivePath.getPointAtLength(Math.min(lengthMM,s+1))
    return {x:p.x,y:p.y,s,theta:Math.atan2(b.y-a.y,b.x-a.x)}
}
function drawCourse(t){
    timeline.value=t
    timeline.style.setProperty('--progress',t/60+'%')
    const p=pose(t)
    $('#drive-car').setAttribute('transform','translate('+p.x+' '+p.y+') rotate('+(p.theta*180/Math.PI)+')')
    $('#covered').setAttribute('stroke-dasharray',p.s+' '+(lengthMM+1))
    setText('sx',Math.round(p.x));setText('sy',600-Math.round(p.y))
    setText('yaw',Math.round(-p.theta*180/Math.PI)||0)
    setText('distance',Math.round(p.s))
    setText('sim-time',timecode(t))
    const turn=(pose(t+20).theta-pose(t-20).theta)/.04
    for(const i of [1,2]){
        const speed=t===6000?0:Math.round((lengthMM/6+turn*(i===1?60:-60))*60/(65*Math.PI))
        setText('m'+i,speed)
        $('#rpm'+i).style.width=clamp(speed,0,100)+'%'
    }
}
function drawLED(t){
    const on=t%1000<500
    setText('blink-time',timecode(t))
    setText('readout',on?'5,0 В':'0,0 В')
    setText('logic',on?'HIGH':'LOW')
    setText('pinstate',on?'D13 · HIGH':'D13 · LOW')
    bench.classList.toggle('low',!on)
    $('#signal-time').setAttribute('transform','translate('+(70+912*(t%4000)/4000)+' 0)')
    all('.loc',bench).forEach((el,i)=>el.classList.toggle('active',i===(on?9:11)))
}
function playback(host,run,label,draw,start,duration,initial){
    const playButton=$(run,host),playIcon=playButton.firstElementChild.cloneNode(true)
    const pauseIcon=playIcon.cloneNode(false)
    pauseIcon.innerHTML='<path fill="currentColor" d="M5 4h4v16H5zM15 4h4v16h-4z"/>'
    let t=start,rate=1,playing=false,last=0,frame
    const set=v=>{t=duration?clamp(v,0,duration):v;draw(t)}
    function update(now){
        set(t+Math.max(0,now-last)*rate)
        last=now
        if(t===duration)stop()
        else frame=requestAnimationFrame(update)
    }
    function stop(){
        playing=false
        cancelAnimationFrame(frame)
        playButton.replaceChildren(playIcon,t===duration?'Повторить':initial)
        label.classList.remove('running')
        label.textContent=t===duration?'Завершено':'Пауза'
    }
    playButton.onclick=()=>{
        if(playing)return stop()
        if(t===duration)set(0)
        playing=true
        last=performance.now()
        label.textContent='Воспроизведение'
        label.classList.add('running')
        playButton.replaceChildren(pauseIcon,'Пауза')
        frame=requestAnimationFrame(update)
    }
    const step=$('[data-step],[data-blink-step]',host)
    step.onclick=()=>{set(t===duration?0:t+(duration?100:500));stop()}
    if(duration){
        timeline.oninput=()=>{set(+timeline.value);stop()}
        $('[data-reset]',host).onclick=()=>{set(0);stop()}
        all('[data-speed]',host).forEach(b=>b.onclick=()=>{
            rate=+b.dataset.speed
            all('[data-speed]',host).forEach(el=>el.classList.toggle('active',el===b))
        })
    }
    window.addEventListener('hashchange',()=>{if(!host.classList.contains('current'))stop()})
    document.addEventListener('visibilitychange',()=>{if(document.hidden)stop()})
    set(start)
}
playback(sim,'[data-run]',$('#sim-label'),drawCourse,3020,6000,'Продолжить')
playback(bench,'[data-blink]',$('#blink-label'),drawLED,2200,0,'Запустить')
all('[data-layer]',sim).forEach(b=>b.onclick=()=>{
    const enabled=b.classList.toggle('yes')
    const layer=b.dataset.layer
    const el=layer==='sensor'?$('.sensor',sim):document.getElementById(layer)
    el.style.visibility=enabled?'visible':'hidden'
})
all('[data-branch]',sim).forEach(b=>b.onclick=e=>{
    e.stopPropagation()
    const hide=b.closest('.row').classList.toggle('closed')
    let r=b.closest('.row').nextElementSibling
    while(r&&r.dataset.level==='1'){r.hidden=hide;r=r.nextElementSibling}
})
const parts=[
    [['Обозначение','A1'],['Модель','Uno R3'],['Питание','5 В']],
    [['Обозначение','BB1'],['Контакты','270'],['Шаг','2,54 мм']],
    [['Обозначение','HL1'],['Цвет','Красный'],['Диаметр','5 мм']],
    [['Обозначение','R1'],['Номинал','330 Ом'],['Допуск','±5 %']],
    [['Сигнал','D13'],['Общий','GND'],['Проводов','2']]
]
function choosePart(i){
    all('[data-part-id]').forEach((b,j)=>b.classList.toggle('current-part',i===j))
    $('#component-params').innerHTML=parts[i].map(([k,v])=>'<div class="item">'+k+'<i class="spacer"></i><b>'+v+'</b></div>').join('')
}
choosePart(2)
all('[data-part-id]').forEach((b,i)=>b.onclick=()=>choosePart(i))
$('.catalog-search input').oninput=e=>{
    const term=e.target.value.toLowerCase().trim()
    all('[data-part-id]').forEach(b=>b.hidden=!b.textContent.toLowerCase().includes(term))
}
$('[data-dots]').onclick=e=>{
    e.currentTarget.classList.toggle('outline')
    $('.bench').classList.toggle('nodots')
}
// Keep the drawing theme in sync even when the frame initialises in the background.
$('#eskd iframe').addEventListener('load',e=>e.target.contentWindow.postMessage({theme:document.documentElement.classList.contains('night')},'*'))

}
{
    const model=$('#model'),canvas=$('.modelspace'),number=$('#pull-mm'),slider=$('#pull-size')
    const trigger=all('.rib button',model).find(b=>b.textContent.trim()==='Выдавить')
    const grip=$('.pull-grip')
    const layer=$('#pull-surface')
    const ellipse=(cx,cy,r)=>'M'+(cx-r)+' '+cy+'a'+r+' '+r+' 0 1 0 '+(2*r)+' 0a'+r+' '+r+' 0 1 0 '+(-2*r)+' 0Z'
    const ring=ellipse(0,0,1)+ellipse(0,0,.68)+[[-.602,-.606],[.602,-.606],[-.602,.606],[.602,.606]].map(([x,y])=>ellipse(x,y,.092)).join('')
    function preview(depth){
        const d=Math.min(60,Math.max(1,Math.round(depth)))
        slider.value=d
        slider.style.setProperty('--progress',(d-1)/59*100+'%')
        if(document.activeElement!==number)number.value=d
        const dx=-3.25*d,dy=1.95*d
        const transform='matrix(1 .2456 0 1 0 0)'
        const wall=side=>'M-68.4 -100.8A114 126 0 0 '+side+' 68.4 100.8l'+dx+' '+(dy-.2456*dx)+'A114 126 0 0 '+(1-side)+' '+(dx-68.4)+' '+(dy-100.8-.2456*dx)+'Z'
        // Rear wall is visible through the translucent face.
        layer.innerHTML='<path d="'+wall(0)+'" transform="'+transform+'" fill="#1452a5" fill-opacity=".29" stroke="#78b8ff" stroke-width="1"/>'+
          '<path d="'+wall(1)+'" transform="'+transform+'" fill="url(#pullwall)" opacity=".8" stroke="#a9e3ff" stroke-width="1.5"/>'+
          '<path d="'+ring+'" transform="matrix(114 28 0 126 '+dx+' '+dy+')" stroke="#abe4ff" stroke-width=".017" fill-rule="evenodd" fill="#197cfe" fill-opacity=".72"/>'
        $('#pull-line').setAttribute('d','M0 0L'+(dx-41)+' '+(dy+24.6))
        $('#pull-tip').setAttribute('transform','translate('+(dx-41)+' '+(dy+24.6)+')')
        $('#pull-readout').textContent=d+',00 мм'
    }
    function exitPull(){
        model.classList.remove('pulling')
        trigger.classList.remove('chosen')
    }
    trigger.addEventListener('click',()=>{
        $('.left',model).classList.remove('collapsed')
        model.classList.add('pulling')
        view('iso')
        $('.view',model).style.opacity=1
        const row=all('.row',model).find(r=>r.textContent.trim()==='Фланец')
        if(row)active(row,'.row')
        preview(+slider.value)
    })
    number.oninput=()=>{if(number.value)preview(+number.value)}
    number.onchange=()=>number.value=slider.value
    slider.oninput=()=>preview(+slider.value)
    $('#show-pull').onclick=e=>{layer.style.visibility=e.currentTarget.classList.toggle('yes')?'visible':'hidden'}
    all('[data-close-pull]').forEach(b=>b.onclick=exitPull)
    $('[data-apply-pull]').onclick=e=>{e.stopPropagation();exitPull();info('Предпросмотр завершён. В макете геометрия детали не меняется.')}
    all('.rib button',model).filter(b=>b!==trigger).forEach(b=>b.addEventListener('click',exitPull))
    window.addEventListener('keydown',e=>{if(e.key==='Escape')exitPull()})
    window.addEventListener('hashchange',exitPull)
    let start
    grip.onpointerdown=e=>{
        e.stopPropagation()
        grip.setPointerCapture(e.pointerId)
        const matrix=$('.pull-art').getScreenCTM().inverse()
        start={matrix,p:new DOMPoint(e.clientX,e.clientY).matrixTransform(matrix),d:+slider.value}
    }
    grip.onpointermove=e=>{
        if(!grip.hasPointerCapture(e.pointerId))return
        const p=new DOMPoint(e.clientX,e.clientY).matrixTransform(start.matrix)
        preview(start.d+(-3.25*(p.x-start.p.x)+1.95*(p.y-start.p.y))/(3.25**2+1.95**2))
    }
}
