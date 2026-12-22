// Кинетра sketcher. All paths use the 3D ribbon's 24-unit grid and palette.
// The first pick is amber, centre marks have crosshairs, other picks are blue.
const solid = require('./view3d-icons.cjs')
const ink='#173966', edge='#1a5199', blue='#0564e6', sky='#5ca9ff', pale='#c0e3ff',
    ice='#e3f3ff', white='#ffffff', steel='#d3e2f2', slate='#587aa1',
    amber='#ffac32', rust='#bc5808', mint='#08a879', red='#d83546'
const path=(d,s=ink,w=1.65,f='none',more='')=>
    `<path d="${d}" fill="${f}" stroke="${s}" stroke-width="${w}" ${more}/>`
const dash=(d,s=slate,w=1.15)=>path(d,s,w,'none','stroke-dasharray="2.1 2"')
const shape=(d,f=ice,s=ink,w=1.55)=>path(d,s,w,f)
const oval=(x,y,r,h,f=ice,s=ink,w=1.55)=>
    `<ellipse cx="${x}" cy="${y}" rx="${r}" ry="${h}" fill="${f}" stroke="${s}" stroke-width="${w}"/>`
const ring=(x,y,r,f,s,w)=>oval(x,y,r,r,f,s,w)
const place=(body,x,y,k=1,rot=0)=>`<g transform="translate(${x} ${y}) rotate(${rot}) scale(${k})">${body}</g>`
const first=(x,y,r=2.25)=>ring(x,y,r,amber,rust,1.15)
const node=(x,y,r=2.05)=>ring(x,y,r,sky,ink,1.2)
const points=(...pairs)=>pairs.map(([x,y,r])=>node(x,y,r)).join('')
const ctr=(x=12,y=12)=>place(path('M-3.85 0H3.85M0-3.85V3.85',ink,1.45)+first(0,0,2.1),x,y)
const guide=(d)=>dash(d,blue,1.3)
const curve=(d)=>path(d,blue,2.05)
const triangle=(x,y,a=0,c=blue,k=1)=>place(shape('M0 0L-4.1-2.65V2.65Z',c,c,.65),x,y,k,a)
const arrow=(x,y,len,deg=0,c=blue,k=1)=>place(path('M0 0H'+(len-2),white,3.8)+path('M0 0H'+(len-2),c,1.85)+triangle(len,0,0,c,k),x,y,1,deg)
const plus=(x,y,c=mint)=>place(path('M-3.4 0H3.4M0-3.4V3.4',white,4.4)+path('M-3.4 0H3.4M0-3.4V3.4',c,2.15),x,y)
const sparkle=(x,y)=>place(shape('M0-5Q.5-.5 5 0Q.5.5 0 5Q-.5.5-5 0Q-.5-.5 0-5Z',amber,rust,1.1),x,y)
const cross=(x,y)=>place(path('M-3-3L3 3M-3 3L3-3',white,4.3)+path('M-3-3L3 3M-3 3L3-3',red,2.3),x,y)
const art={}, groups=[]
function draw(id,label,body) {
    if(!body || art[id])throw Error('Missing or duplicate artwork for '+id)
    art[id]={label,body:'<g stroke-linecap="round" stroke-linejoin="round">'+body+'</g>'}
}
function group(key,title,items) {
    groups.push({key,title,methods:items.map(([id,label,tip,body])=>{
        draw(id,title+' · '+label,body)
        return {id,label,tip}
    })})
}
const box=shape('M3.5 5.5H20.5V18.5H3.5Z')
const circle=ring(12,12,8.85)
const hex='M2 12 7 3.34H17L22 12 17 20.66H7Z'
const slot=shape('M7.5 6.7h9a5.3 5.3 0 0 1 0 10.6h-9a5.3 5.3 0 0 1 0-10.6Z')
const arcSlot=shape('M2 15A10 10 0 0 1 22 15a3 3 0 0 1-6 0 4 4 0 0 0-8 0 3 3 0 0 1-6 0Z')
const poles=path('M3 19 6 3H18L21 19',slate,1.2)
const bezier=curve('M3 19C6 3 18 3 21 19')
const bevel=d=>dash('M3 3H21V21')+path(d)
group('line','Отрезок',[
 ['line','По двум точкам','Начало · конец',path('M3.5 19 20.5 5',blue,2.2)+first(3.5,19)+node(20.5,5)],
 ['line.midpoint','От середины','Середина · конец',path('M2 18 22 6')+curve('M12 12 20.5 6.9')+ctr()+node(20.5,6.9)]
])
group('rectangle.','Прямоугольник',[
 ['rectangle.two_point','По двум точкам','Угол · противоположный угол',box+guide('M3.5 18.5 20.5 5.5')+first(3.5,18.5)+node(20.5,5.5)],
 ['rectangle.center','Из центра','Центр · угол',box+dash('M3.5 5.5 20.5 18.5M3.5 18.5 20.5 5.5')+curve('M12 12 20.5 5.5')+ctr()+node(20.5,5.5)],
 ['rectangle.edge_center','От середины ребра','Середина ребра · конец ребра · ширина',box+guide('M12 5.5V18.5')+curve('M12 18.5H20.5')+ctr(12,18.5)+points([20.5,18.5],[20.5,5.5])],
 ['rectangle.three_point','По трём точкам','Начало стороны · конец стороны · ширина',shape('M3 10 16 3.5 21 14 8 20.5Z')+curve('M8 20.5 21 14')+first(8,20.5)+points([21,14],[16,3.5])],
 ['rectangle.rounded','Со скруглением','Два противоположных угла · радиус',shape('M8 5H16Q21 5 21 10V14Q21 19 16 19H8Q3 19 3 14V10Q3 5 8 5Z')+path('M16 5Q21 5 21 10',blue,2.6)+dash('M3 13v6h6M16 5h5v5')+first(3,19)+node(21,5,1.65)]
])
group('circle.','Окружность',[
 ['circle.center','Из центра','Центр · точка на окружности',circle+curve('M12 12 18.26 5.74')+ctr()+node(18.26,5.74)],
 ['circle.two_point','По диаметру','Два конца диаметра',circle+curve('M3.15 12H20.85')+first(3.15,12)+node(20.85,12)],
 ['circle.three_point','По трём точкам','Три точки на окружности',circle+first(4.34,16.42)+points([12,3.15],[19.66,16.42])],
 ['circle.two_tangent','По двум касательным','Две кривые · радиус · положение центра',ring(11.25,12.75,7.25,ice,blue,1.85)+path('M4 2V20H22')+first(4,12.75,1.9)+first(11.25,20,1.9)],
 ['circle.three_tangent','По трём касательным','Три кривые · положение центра',shape('M1.6 20.5 12 2 22.4 20.5Z',white)+ring(12,14.4,6.1,ice,blue,1.75)+first(6.7,11.4,1.65)+first(17.3,11.4,1.65)+first(12,20.5,1.65)]
])
group('arc.','Дуга',[
 ['arc.center_point','Из центра','Центр · начало дуги · конец дуги',shape('M5 19V4A15 15 0 0 1 20 19Z',ice,'none')+dash('M5 4V19H20')+curve('M5 4A15 15 0 0 1 20 19')+ctr(5,19)+points([5,4],[20,19])],
 ['arc.three_point','По трём точкам','Начало · конец · точка на дуге',curve('M3 16A9 9 0 0 1 21 16')+first(3,16)+points([12,7],[21,16])],
 ['arc.tangent','Касательная дуга','Конец опорной кривой · конец дуги',path('M2 19H10')+dash('M10 19H22')+curve('M10 19A10 10 0 0 0 20 9V5')+first(10,19)+node(20,5)]
])
group('polygon.','Многоугольник',[
 ['polygon.inscribed','Вписанный','Центр · вершина',ring(12,12,10,'none',slate,1.1)+shape('M2 12 12 2 22 12 12 22Z',ice)+curve('M12 12V2.9')+ctr()+node(12,2.9,1.8)],
 ['polygon.circumscribed','Описанный','Центр · середина стороны',shape('M3 3H21V21H3Z')+ring(12,12,9,white,slate,1.25)+curve('M12 12V3')+ctr()+node(12,3,1.85)],
 ['polygon.edge','По стороне','Начало стороны · конец стороны',shape(hex)+curve('M7 20.66H17')+first(7,20.66)+node(17,20.66)]
])
group('slot.','Паз',[
 ['slot.center_to_center','По центрам','Центры двух дуг · ширина',slot+guide('M7.5 12H16.5')+first(7.5,12,1.9)+node(16.5,12,1.9)],
 ['slot.overall','По габариту','Крайние точки паза · ширина',slot+guide('M2.2 12H21.8')+first(2.4,12,1.8)+node(21.6,12,1.8)],
 ['slot.center_point','Из центра','Середина паза · центр дуги · ширина',slot+dash('M5 12H19')+curve('M12 12H17.2')+ctr()+node(17.2,12,1.7)],
 ['slot.arc_center','Дуговой из центра','Центр дуги · начало · конец · ширина',shape('M5 2A17 17 0 0 1 22 19a3 3 0 0 1-6 0A11 11 0 0 0 5 8a3 3 0 0 1 0-6Z')+guide('M5 5A14 14 0 0 1 19 19')+dash('M5 5V19H19')+ctr(5,19)+points([5,5,1.65],[19,19,1.65])],
 ['slot.arc_three_point','Дуговой по трём точкам','Начало · конец · точка на дуге · ширина',arcSlot+guide('M5 15A7 7 0 0 1 19 15')+first(5,15,1.75)+points([12,8,1.7],[19,15,1.7])]
])
group('spline.','Сплайн',[
 ['spline.fit_point','По точкам','Точки на кривой · Enter для завершения',curve('M3 18C6-6 17 30 21 6')+first(3,18)+points([7.7,9.7,1.85],[16.4,14.25,1.85],[21,6])],
 ['spline.control_point','По полюсам','Вершины управляющей ломаной · Enter',poles+bezier+first(3,19,1.85)+points([6,3,1.7],[18,3,1.7],[21,19,1.85])],
 ['spline.control_point_5','По полюсам, степень 5','Управляющие точки сплайна пятой степени · Enter',place(poles+bezier+first(3,19)+points([6,3],[18,3],[21,19]),0,3,.75)+path('M22 10H17V15Q22 13 22 18Q22 22 17 21',white,4.5)+path('M22 10H17V15Q22 13 22 18Q22 22 17 21',ink,2.05)]
])
group('chamfer.','Фаска',[
 ['chamfer.equal_distance','Равные расстояния','Один размер для обеих сторон',bevel('M3 3H11L21 13V21')+curve('M11 3 21 13')+path('M16 1.5V5M19 8H22',rust,1.8)],
 ['chamfer.two_distance','Два расстояния','Задайте отступ на каждой стороне',bevel('M3 3H6L21 10V21')+curve('M6 3 21 10')+path('M13 1.4V4.7M19.5 5.5H22.5M19.5 8H22.5',rust,1.55)],
 ['chamfer.distance_angle','Расстояние и угол','Отступ и угол наклона фаски',bevel('M2 4H6L21 17V22')+curve('M6 4 21 17')+path('M16 3A10 10 0 0 1 13.5 10.5',rust,1.8)+first(6,4,1.7)]
])

draw('ellipse','Эллипс',oval(12,12,9.7,6.4)+dash('M2.3 12H21.7M12 5.6V18.4')+ctr()+points([21.2,12,1.8],[12,5.6,1.8]))
draw('conic','Коническая кривая',dash('M3 19 12 3 21 19')+curve('M3 19Q12-4 21 19')+first(3,19)+points([12,3],[21,19]))
draw('point','Точка',path('M12 2V7M12 17V22M2 12H7M17 12H22')+first(12,12,3.3))
draw('text','Текст',path('M3 8V4H16V8M9.5 4V20M6 20H13',ink,2.4)+path('M18 10H22M20 10V21M18 21H22',blue,1.75))
draw('mirror','Зеркальное отражение',shape('M9 5V19H2Z',steel)+shape('M15 5V19H22Z',pale,blue)+dash('M12 2V22',rust,1.45))
draw('pattern.circular','Круговой массив',ring(12,12,7.9,'none',slate,1.05)+first(12,12,1.75)+Array.from({length:6},(_,i)=>place(ring(0,-8,2.45,i?sky:steel,i?edge:ink,1.2),12,12,1,i*60)).join(''))
draw('pattern.rectangular','Прямоугольный массив',dash('M5 5H19V19H5Z')+shape('M2 16H8V22H2Z',steel)+shape('M2 2H8V8H2ZM16 2H22V8H16ZM16 16H22V22H16Z',pale,edge)+arrow(4,13,4,-90,blue,.58)+arrow(10,20,4,0,blue,.58))
const dim=path('M3 5V20M21 5V20')+path('M3 11H21',blue,1.5)+triangle(3,11,180,blue,.95)+triangle(21,11,0,blue,.95)
draw('dimension','Размер эскиза',dim+path('M3 19H21',slate,1.25)+points([3,19,1.6],[21,19,1.6]))
draw('fillet','Скругление',dash('M3 3H21V21')+path('M3 3H10M21 14V21')+curve('M10 3A11 11 0 0 1 21 14')+path('M10 14 17.8 6.2',rust,1.3)+first(10,14,1.75))
draw('blend_curve','Сопряжение кривых',path('M2 20Q5 20 7 15M17 9Q19 4 22 4')+curve('M7 15C11 4 13 20 17 9')+first(7,15,1.75)+node(17,9,1.75))
draw('offset','Смещение',path('M21 3H11A9 9 0 0 0 11 21H21')+curve('M21 8H11A4 4 0 0 0 11 16H21')+path('M16 3V8',rust,1.6)+triangle(16,3,-90,rust,.68))
const scissors=ring(6,17.5,3.15,ice,edge,1.8)+ring(18,17.5,3.15,ice,edge,1.8)+path('M8.2 15.3 21 3M15.8 15.3 3 3')+first(12,11.6,1.5)
draw('trim','Обрезать',path('M2 8H9M9 2V21')+dash('M9 8H22',red,1.75)+place(scissors,8.2,7,.665))
draw('extend','Продлить',path('M2 17 10 13M21 2V21')+curve('M10 13 21 7.5')+triangle(20,8,-27)+first(10,13,1.7))
draw('break','Разорвать',path('M2 17 9 13.5M15 10.5 22 7')+points([9,13.5],[15,10.5])+path('M9 5 11 8M13 16 15 19',rust))
draw('scale','Масштабировать эскиз',shape('M3 3H21V21H3Z',ice,blue)+shape('M3 13H11V21H3Z',steel)+arrow(12.5,11.5,8,-45)+first(3,21,1.65))
draw('move','Переместить или копировать',shape('M3 12H12V21H3Z',steel)+shape('M12 3H21V12H12Z',pale,edge)+arrow(6,13,10,-55)+plus(18.5,18.3))
draw('auto_constrain','Автозависимости',shape('M3 4V20H20',white)+path('M3 13H10V20',blue)+node(3,20,1.8)+sparkle(16,7))
draw('auto_constrain_from_datum','Автозависимости от базы',path('M2 18H22M6 22V2')+shape('M3 18 6 13 9 18Z',sky,edge)+sparkle(16,8))
const rule=(name,label,body)=>draw('constraint.'+name,label,body)
rule('horizontal_vertical','Горизонтальность / вертикальность',path('M5 3V19H21')+path('M2 6 5 3 8 6M18 16 21 19 18 22',blue,1.95)+first(5,19,1.9))
rule('horizontal','Горизонтальность',curve('M3 12H21')+points([3,12],[21,12]))
rule('vertical','Вертикальность',curve('M12 3V21')+points([12,3],[12,21]))
rule('coincident','Совпадение',path('M2 20 12 12 21 3')+curve('M3 3 12 12 21 20')+ring(12,12,4,white,ink,1.35)+first(12,12,2.1))
rule('tangent','Касание',ring(9,15,6.8)+curve('M6.5 2.9 21 17.4')+first(13.8,10.2,1.95))
rule('equal','Равенство',path('M4 8H20',ink,2.75)+path('M4 16H20',blue,2.75))
rule('parallel','Параллельность',path('M2 19 14 3',ink,2.3)+path('M10 21 22 5',blue,2.3))
rule('perpendicular','Перпендикулярность',path('M2 19H22',ink,2.1)+curve('M10 19V2')+path('M10 12H17V19',rust))
rule('fix','Зафиксировать / освободить',path('M7 10V7a5 5 0 0 1 10 0V10',ink,2)+shape('M4 10H20V21H4Z',pale)+path('M12 14V17',ink,2.3))
rule('midpoint','Середина',path('M2 9H22')+shape('M6 20 12 9 18 20Z',pale,edge)+first(12,9)+points([3,9,1.45],[21,9,1.45]))
rule('concentric','Концентричность',ring(12,12,9.6)+ring(12,12,5.4,white,blue,1.8)+first(12,12,1.5))
rule('collinear','Коллинеарность',dash('M2 20 22 4',rust,1.45)+path('M2 20 8.5 14.8',ink,2.4)+path('M15.5 9.2 22 4',blue,2.4)+points([8.5,14.8,1.5],[15.5,9.2,1.5]))
rule('symmetry','Симметрия',path('M8 5H3V19H8')+curve('M16 5H21V19H16')+dash('M12 2V22',rust,1.6)+path('M4 12H20',slate,1.15))
rule('curvature','Непрерывность кривизны',path('M2 20Q4 12 12 12')+curve('M12 12Q20 12 22 4')+path('M3 17 1.5 16M5 14 2 11M8 13 6 7M12 12V5M16 11 15 6M19 9 17 6',slate,1.1)+first(12,12,1.6))
rule('polygon','Правильный многоугольник',shape(hex)+path('M3 6 7 8M17 8 21 6M10 1.6V5M10 19V22.3M3 18 7 16M17 16 21 18',blue,1.9))
const plane=shape('M2 16 12 10 22 16 12 22Z',steel)
draw('@project','Проецировать',plane+oval(12,16,5.3,2.5,pale,blue)+oval(12,5,5.3,2.5,ice)+dash('M6.7 5V16M17.3 5V16')+arrow(12,8,7.5,90,blue,.82))
draw('include_3d','Включить 3D-геометрию',place(solid.box,.5,0,.84)+plus(18.5,18.5))
const surf=shape('M2 16Q7 10 13 14T22 12L19 19Q16 22 10 19T2 21Z',pale)
draw('project_to_surface','Проекция на поверхность',surf+path('M3 6H21')+arrow(12,6,9,90)+curve('M4 17Q7 13 12 16T20 15'))
draw('intersection_curve','Линия пересечения',plane+shape('M5 3 18 7V20L5 16Z',pale,ink)+path('M5 16Q11 12 18 17',blue,2.6))
draw('isoparametric_curve','Изопараметрическая кривая',shape('M2 8Q6 1 12 5T22 3L19 17Q14 21 10 18T2 21Z',ice)+path('M7 4 6 18M12 5 10 18M17 6 15 19',slate,1.1)+curve('M2 14Q6 8 11 11T20 10'))
const cursor=shape('M5 3 21 10 14 12 19 19 16 21 11 14 7 20Z',white,ink)
draw('@select','Выбор',guide('M3 14V3H18V8H3Z')+place(cursor,3,3,.91))
draw('@region','Выбор области',shape('M3 8 14 3 21 11 16 20 5 18Z',pale,blue)+place(cursor,9,8,.64))
draw('$filters','Фильтры выбора',shape('M2 4H22L15 12V19L9 22V12Z',pale)+path('M6 8H18',blue,1.8))
draw('@files','Вставить SVG / DXF',shape('M3 2H14L20 8V22H3ZM14 2V8H20',ice)+curve('M6 16Q9 9 13 15')+points([6,16,1.25],[13,15,1.25])+arrow(22,16,6.5,180,blue,.72))
draw('cut','Вырезать',scissors)
draw('copy','Копировать',shape('M3 3H15V15H3Z',steel)+shape('M9 9H21V21H9Z',pale,edge))
draw('paste','Вставить',shape('M4 5H20V22H4Z',ice)+shape('M8 2H16V8H8Z',steel)+path('M8 13H16M8 17H14',blue))
draw('construction','Вспомогательная линия',dash('M3 19 21 5',blue,1.9)+points([3,19],[21,5]))
draw('centerline','Осевая линия',ring(12,12,7.5,'none',slate)+path('M12 1V8M12 11V13M12 16V23M1 12H8M11 12H13M16 12H23',blue))
draw('infinite','Бесконечная прямая',path('M2 20 22 4',blue,1.9)+triangle(22,4,-38)+triangle(2,20,142))
draw('point.divide','Разделить',path('M2 12H22')+points([3,12,1.55],[9,12,1.55],[15,12,1.55],[21,12,1.55]))
draw('merge_lines','Объединить отрезки',path('M2 15H22')+arrow(2,8,8,0)+arrow(22,8,8,180)+first(12,15))
draw('trim.path','Обрезать росчерком',path('M5 3V21M12 3V21M19 3V21')+path('M2 9Q9 21 22 7',red,2.2))
draw('equation_curve','Кривая по уравнению',path('M3 2V20H22')+curve('M4 6Q10 30 21 3'))
draw('loose_ends','Разрывы',path('M2 20 9 12M15 12 22 4')+first(9,12)+first(15,12))
draw('loose_ends.tie','Связать концы',path('M2 20 9 12M15 12 22 4')+curve('M9 12H15')+plus(12,7))
draw('chain','Цепочка',path('M3 17 9 5 15 19 21 7',blue,1.9)+points([3,17,1.7],[9,5,1.7],[15,19,1.7],[21,7,1.7]))
draw('spline.insert_point','Вставить узел',bezier+node(12,7)+plus(12,16))
draw('spline.remove_point','Удалить узел',bezier+node(12,7)+cross(12,16))
draw('spline.reverse','Обратить сплайн',bezier+arrow(18,16,12,180))
draw('spline.control_polygon','Каркас сплайна',poles+bezier+points([6,3],[18,3]))
draw('spline.handles','Показать ручки',bezier+path('M3 7H21')+points([3,7,1.7],[21,7,1.7])+first(12,7))
draw('spline.reset_handles','Сброс ручек',bezier+path('M3 7H21')+cross(12,16))

// Extended command palette: guides and spatial drawing tools.
const guideLine=(name,label,body)=>draw('construction_line'+name,label,body)
guideLine('','По точкам',guide('M1 20 23 4')+first(6.5,16)+node(17.5,8))
guideLine('.horizontal','Горизонтальная прямая',guide('M1 12H23')+first(12,12))
guideLine('.vertical','Вертикальная прямая',guide('M12 1V23')+first(12,12))
guideLine('.angle','Прямая под углом',path('M2 19H22')+guide('M2 21 21 2')+path('M14 19Q14 15 11 12',rust)+first(4,19))
guideLine('.parallel','Параллельная прямая',path('M3 20 20 9')+guide('M2 14 20 2')+first(11,8))
guideLine('.perpendicular','Перпендикулярная прямая',path('M2 17H22')+guide('M10 2V22')+path('M10 12H15V17',rust)+first(10,6,1.7))
guideLine('.bisector','Биссектриса',path('M4 3V20H21')+guide('M4 20 21 3')+path('M4 11Q12 11 13 20',rust,1.25)+first(4,20,1.7))
guideLine('.tangent_at','Касательная в точке',ring(11,14,7)+guide('M3 3 22 10')+first(13.45,7.44))
guideLine('.tangent_external','Из внешней точки',ring(8,15,6)+guide('M2 9H22')+first(21,9)+node(8,9,1.55))
guideLine('.tangent_two','Общая касательная',ring(7,12,5)+ring(17.5,11,4)+guide('M1 7H23')+first(7,7,1.65)+first(17.5,7,1.65))
draw('crosshairs','Оси начала',path('M2 16H22M8 22V2')+triangle(22,16,0,blue,.8)+triangle(8,2,-90,blue,.8)+first(8,16))
const pen=shape('M3 21 5 14 17 2 22 7 10 19Z',pale)+shape('M3 21 5 14 10 19Z',amber)+path('M14 5 19 10')
const inkStroke=curve('M2 18Q8 23 11 16T22 14')
const small=(body)=>place(body,0,1,.76)
const pencil=place(pen,10,9,.61)
draw('brush_3d','Кисть',inkStroke+small(pen))
draw('edit_ink','Стиль штриха',small(inkStroke)+pencil)
draw('move_ink','Перенос штриха',inkStroke+arrow(4,8,16))
draw('scale_ink','Масштаб штриха',inkStroke+small(inkStroke)+arrow(12,10,9,-45))
draw('paste_ink','Копия штриха',inkStroke+place(inkStroke,0,-8))
draw('erase_ink','Стереть штрих',inkStroke+shape('M3 13 14 2 21 9 10 20H8Z',steel)+path('M9 7 16 14',blue))
const space=path('M6 3V17L21 21M6 17 2 21',slate,1.35)
draw('point3d','Точка XYZ',space+dash('M6 17 15 19V7H6')+first(15,7))
draw('line3d','Отрезок XYZ',space+curve('M9 15 20 5')+first(9,15)+node(20,5))
draw('arc3d','Дуга XYZ',space+curve('M9 5Q21 3 20 16')+first(9,5)+node(20,16))
draw('spline3d','Сплайн XYZ',space+curve('M9 14C12-10 18 27 21 4')+points([9,14,1.6],[15,8.6,1.6],[21,4,1.6]))
draw('spline3d.control_point','По полюсам XYZ',space+place(poles+bezier,6.6,2,.72)+points([11,4,1.45],[19.6,4,1.45]))
draw('blend_curve3d','Сопряжение XYZ',space+place(art.blend_curve.body,7,1,.7))
rule('along_axis','Вдоль оси',space+arrow(11,5,11,90)+node(11,5))
rule('on_plane','На плоскости',plane+first(12,16)+arrow(12,2,10,90))
draw('move3d','Сместить точку',space+arrow(10,13,13,-45)+first(10,13))
draw('dimension_tolerance','Допуск размера',small(dim)+plus(18,13,blue)+path('M15 19H21',blue,2.1))
draw('toggle_driven','Справочный размер',small(dim)+path('M8 15Q4 19 8 23M15 15Q19 19 15 23',blue))
draw('toggle_diameter','Диаметр или радиус',ring(12,12,7.6)+curve('M3 21 21 3')+first(12,12))
draw('offset.break','Разорвать смещение',small(art.offset.body)+cross(18,16))
draw('equation_curve.edit','Править формулу',small(art.equation_curve.body)+pencil)
draw('spline.control_knots','Узловой сплайн',poles+bezier+node(12,7)+points([3,19,1.65],[21,19,1.65]))
draw('spline.fit_tolerance','Аппроксимация',bezier+dash('M3 22C6 6 18 6 21 22M3 16C6 0 18 0 21 16',rust))
draw('edit_text','Править текст',small(art.text.body)+pencil)
draw('transform','Преобразование',shape('M2 10H14V22H2Z',steel)+shape('M8 7 18 2 22 12 12 17Z',pale,edge))
draw('move_point','Точка в U,V',path('M3 3V21H21')+guide('M3 8H16V21')+first(16,8))
draw('move_points','Сдвиг точек',points([4,8],[4,16])+arrow(9,8,12)+arrow(9,16,12))
draw('detach_point','Отделить точку',path('M2 18H22')+first(10,18)+arrow(10,14,9,-40)+node(18,7))
draw('constrainer','Близкое ограничение',path('M2 17H22')+first(11,8)+arrow(11,11,5,90,blue,.75))
draw('dimension_text','Сброс подписи',small(dim)+place(art.text.body,10,10,.56))
const pair=shape('M4 6H12V14H4Z',steel)+ring(15,14,4.4,pale,edge)
const frame=dash('M1 3H21V21H1Z')
draw('group.make','Группа',frame+pair)
draw('group.open','Открыть группу',pair+path('M7 2H2V7M17 2H22V7M2 17V22H7M17 22H22V17',blue))
draw('group.close','Закрыть группу',pair+place(art['constraint.fix'].body,11,0,.56))
draw('group.ungroup','Разгруппировать',small(pair)+arrow(13,15,10,40))
draw('group.properties','Свойства группы',small(pair)+place(solid.variant,9,10,.6))
draw('unlink_curve_group','Исключить из связи',small(pair)+cross(18,16))
draw('inspect','Диагностика',ring(10,10,7.6)+path('M15 16 21 22',ink,2.55)+path('M10 6V10M10 13.5v.1',rust,2.4))
draw('@more','Команды',path('M9 5H21M9 12H21M9 19H21')+points([4,5,1.4],[4,12,1.4],[4,19,1.4]))
draw('project','Проекция со связью',small(art['@project'].body)+plus(18,16))
draw('intersect','Сечение',plane+path('M5 14 16 19',blue,2.35)+path('M7 3V15L16 19V7Z',edge,1.2))
rule('pierce','Прокол',plane+path('M12 2V16',blue,2.2)+first(12,16))
draw('fit_curves_to_section','Контур сечения',plane+oval(12,16,5.6,2.7,pale,blue)+path('M6.4 16V6M17.6 16V6',slate))
draw('spun_profile','Профиль вращения',dash('M11 1V23',rust)+shape('M11 3H17V9H21V17H11Z',pale,edge)+curve('M4 10Q-3 20 13 21')+triangle(15,21))
draw('replace','Заменить эскиз',small(box)+arrow(6,18,16)+arrow(22,12,12,180))
const link=place(path('M8 3H6a4 4 0 0 0 0 8H9a4 4 0 0 0 3-1M16 11H18a4 4 0 0 0 0-8H15a4 4 0 0 0-3 1',edge,2.15)+path('M8 7H16',blue,2.1),-2,9,.89,-26)
draw('references','Показать ссылки',place(link,1,3))
draw('update_references','Обновить ссылки',link+path('M12 17A5 5 0 1 0 15 13',blue)+triangle(12,17,-50,blue,.75))
draw('freeze_link','Заморозить связь',link+path('M15 15V21M20 15V21',blue,2.75))
draw('resume_link','Возобновить связь',link+triangle(22,18,0,mint,1.45))
draw('break_link','Разорвать связь',link+place(scissors,10,10,.6))
draw('link_visibility','Видимость связи',link+shape('M10 18Q16 10 23 18Q16 26 10 18Z',ice)+node(16.5,18,1.7))
draw('repair_link','Переназначить связь',link+pencil)
draw('remove_link','Удалить связь',link+cross(18,18))
draw('options','Отображение',shape('M2 12Q12-3 22 12Q12 27 2 12Z',ice)+ring(12,12,4.7,sky,edge)+ring(12,12,1.7,ink))
draw('set_color','Цвет',ring(12,7.5,5.3,amber,rust)+ring(7.5,15,5.3,sky,edge)+ring(16.5,15,5.3,mint,ink))
draw('auto_project','Автопроекция',small(art['@project'].body)+sparkle(18,9))
draw('snap','Проверка привязки',path('M4 3V14A8 8 0 0 0 20 14V3',ink,3.8)+path('M4 3V7M20 3V7',sky,3.8)+first(12,6))
draw('solve','Решение',path('M2 6H12M2 12H12',ink,2.4)+path('M10 17 14 21 22 10',mint,2.65))
draw('glyphs','Значки связей',shape('M2 3H22V21H2Z',ice)+small(place(art['constraint.parallel'].body,4,4)))
draw('drawing_bounds','Габариты SVG / DXF',frame+curve('M4 17 12 6 18 14Z')+points([2,3,1.6],[21,21,1.6]))

// Reuse identical operations from the 3D workspace, also in the sketcher's analysis menu.
const shared={
 '$params':'formula', '$config':'configNew', '#table':'table', '@measure':'measure',
 '@intersect':'section', '#interference':'interference3', '#mass':'mass3', '#comb':'comb',
 '#map':'map','#draft':'draft','#env':'env','#iso':'iso','#zebra':'zebra','#access':'access',
 '#radius':'radius','$navigator':'navigator3','#colors':'colors','#groups':'groups3',
 '$history':'history3','#eco':'eco','#image':'canvas3','#mesh':'mesh','$assembly':'joint3',
 '$components':'components3','$clear':'clear3','delete':'delete3'
}
module.exports={art,groups,shared}
