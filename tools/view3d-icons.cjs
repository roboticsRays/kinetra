// Кинетра 3D tool glyphs. Coordinates in a 24 x 24 viewBox.
// Steel = existing geometry, cobalt = result, amber = reference or cutting tool.
const ink='#173966', edge='#1a5199', blue='#0564e6', deep='#114eaa', face='#5ca9ff',
      top='#c0e3ff', side='#247ffd', ice='#e3f3ff', white='#ffffff',
      steel='#d3e2f2', shade='#89a8ce', slate='#587aa1',
      amber='#ffac32', rust='#bc5808', mint='#08a879', red='#e34b56'
const path=(d,fill='none',s=ink,w=1.15,more='')=>
    '<path d="'+d+'" fill="'+fill+'" stroke="'+s+'" stroke-width="'+w+'" '+more+'/>'
const line=(d,s=ink,w=1.3)=>path(d,'none',s,w)
const fill=(d,c)=>path(d,c,'none',0)
const dash=(d,s=slate,w=1.2)=>path(d,'none',s,w,'stroke-dasharray="2 2"')
const oval=(x,y,r,h,f=white,s=ink,w=1.15)=>'<ellipse cx="'+x+'" cy="'+y+'" rx="'+r+'" ry="'+h+'" fill="'+f+'" stroke="'+s+'" stroke-width="'+w+'"/>'
const dot=(x,y,r=1.7,f=amber,s=rust,w=1.05)=>oval(x,y,r,r,f,s,w)
const rect=(x,y,w,h,f=white,s=ink,r=0,sw=1.15)=>'<rect x="'+x+'" y="'+y+'" width="'+w+'" height="'+h+'" rx="'+r+'" fill="'+f+'" stroke="'+s+'" stroke-width="'+sw+'"/>'
const place=(body,x,y,k=1,angle=0)=>'<g transform="translate('+x+' '+y+') rotate('+angle+') scale('+k+')">'+body+'</g>'
const repeat=(n,fn)=>Array.from({length:n},(_,i)=>fn(i)).join('')
const arrow=(x,y,len,deg=0,c=blue,w=1.75)=>place(
  line('M0 0H'+(len-2),white,w+1.5)+line('M0 0H'+(len-2),c,w)+
  path('M'+len+' 0l-4.1-3v6Z',c,c,.6),x,y,1,deg)
const plus=(x=18.3,y=18.3,c=mint)=>place(line('M-3.8 0H3.8M0-3.8V3.8',white,4.6)+line('M-3.8 0H3.8M0-3.8V3.8',c,2.4),x,y)
const cube=(lid=ice,front=steel,right=shade)=>path('M2.5 6.7 12 1.8l9.5 4.9-9.5 5Z',lid)+
  path('M2.5 6.7l9.5 5v10.5l-9.5-5Z',front)+path('M12 11.7l9.5-5v10.5l-9.5 5Z',right)
const solid=cube(top,face,side), stock=cube()
const flat=path('M2 12 12 6.5 22 12 12 17.5Z',steel)
const spark=(x,y,r=4)=>place(path('M0-5Q.7-.7 5 0Q.7.7 0 5Q-.7.7-5 0Q-.7-.7 0-5Z',amber,rust,1.1),x,y,r/5)
const cursor=path('M10 9l12 6-5 1 3.2 5-2.9 1.6-3.1-5.1-3.2 3Z',white,ink,1.45)
const cylinder=path('M3.5 5.8v12.4a8.5 3.9 0 0 0 17 0V5.8',face)+
  fill('M15 7v14.3q5-1 5-3V7Z',side)+line('M7 10v8.4',top,1.9)+oval(12,5.8,8.5,4,top)
const axis=(d)=>dash(d,rust,1.4)
const sheet=path('M4 2h10l6 6v14H4Z',white)+path('M14 2v6h6Z',steel)
const bolt=path('M9 8v12l3 2 3-2V8',steel)+path('M5 4 9 2h6l4 2v4l-4 2H9L5 8Z',top)+
  line('M5 4l4 2h6l4-2M9 6v4m6-4v4')+line('M8 14l8-2m-8 5 8-2m-8 5 8-2',blue,1.5)
const tool={
 // Создание
 addsketch:rect(2,3,16,16,ice,edge,1.5)+line('M5 13l4-5 4 2',edge)+
    dot(5,13,1.3,white,edge)+dot(9,8,1.3,white,edge)+
    path('M8 17l1-4L19 3l3 3-10 10Z',amber)+line('M17 5l3 3')+plus(18.5,18.5),
 extrude:path('M2 17l8-4 8 4v2l-8 4-8-4Z',shade,slate)+
    path('M2 17l8-4 8 4-8 4Z',white,slate)+
    path('M3.5 7.5 10 4l6.5 3.5v9L10 20l-6.5-3.5Z',side)+
    path('M3.5 7.5 10 11v9l-6.5-3.5Z',face)+path('M3.5 7.5 10 4l6.5 3.5L10 11Z',top)+arrow(20.3,15.8,13.4,-90),
 revolve:path('M2 9Q10 1 19 8v9q-8-7-17 1Z',face)+
    path('M2 9Q10 1 19 8l-5 3Q10 8 6 12Z',top)+path('M14 11l5-3v9l-5 3Z',side)+
    axis('M10 1v21')+line('M5 18C-2 23 19 25 21 15',blue,1.8)+fill('M17 16l4-5 2 6Z',blue),
 form:path('M2 6Q10 8 15 2l6 4q-3 6 1 12l-9 4q-4-4-11-3Q5 12 2 6Z',top)+
    path('M2 6q9 6 13 4-4 7-2 12-4-4-11-3Q5 12 2 6Z',face)+
    path('M15 10l6-4q-3 6 1 12l-9 4q-2-5 2-12Z',side)+
    line('M4 13q7-1 9 3l7-4M7 20q4-7 1-11l7-7',edge,1),
 derive3:place(stock,6,6,.79)+place(solid,.2,.3,.5)+line('M13 3h7v4',blue,1.6)+fill('M17 6h6l-3 4Z',blue),
 auto3:path('M4 17 8 6q1-3 4-2l8 9q2 3-2 5l-11 3q-4 1-3-4ZM9 15l6-1-4-5Z',face)+
    dot(5,18,3,ice,ink)+dot(10,5,3,ice,ink)+dot(18.6,15,3,ice,ink)+spark(19.2,4.7,4.3),
 sweep:path('M2 18V12C2 4 10 1 19 3v9c-6-2-8-1-8 6Z',face)+
    path('M2 18C4 7 11 5 19 7v5c-6-2-8-1-8 6Z',side)+oval(6.5,18,4.5,3,top)+oval(19,7.5,3,4.5,top)+dash('M6.5 18Q6 6 18 7',deep,1.45),
 loft:path('M6 4.5Q8 10 2 17l10 5 10-5Q16 10 18 4.5Z',face)+
    path('M12 7q-2 6 0 15l10-5Q16 10 18 4.5Z',side)+oval(12,4.5,6,2.7,top)+
    line('M2 17l10 5 10-5',rust,1.4)+dash('M3 16l9-4 9 4'),
 rib:path('M2 5l5-3 14 7v10l-6 3-13-7Z',steel)+path('M2 5l14 7 5-3V19l-6 3L2 15Z',ice)+
    path('M2 15l6-3 13 7-6 3Z',shade)+path('M7 7l3-1 7 11-3 1Z',top)+path('M7 7v7l7 4Z',side),
 web3:path('M2 9 12 4l10 5v6l-10 6-10-6Z',steel)+path('M2 9l10-5 10 5-10 6Z',white)+
   path('M6 12V6l12 6v6ZM6 12l12-6v6l-12 6Z',face,edge)+line('M2 9l10 6 10-6',ink,1.4),
 emboss:path('M2 5 20 2v17L2 22Z',steel)+path('M6 18 10 7l4-1 4 10-3 1-1-3-4 .7-1 3Z',face)+line('M11 12l1-3 1 2.8Z',ink,1),
 drill:cube(top,steel,shade)+oval(12,6.7,5.15,2.65,ink)+path('M7.35 7.3Q12 4.6 16.65 7.3Q12 10.2 7.35 7.3Z',blue,edge,.8)+dash('M7 9v8m10-8v8',edge,1.15),
 thread:path('M5 4v15c0 4 14 4 14 0V4',steel)+oval(12,4,7,2.4,top)+
   repeat(4,i=>place(path('M4 8Q10 10 20 5v2.5Q10 12.5 4 10Z',face,edge,.95),0,i*3.1)),
 box:solid,cylinder,
 sphere:dot(12,12,10,face,ink)+fill('M4 17Q18 20 19 5A9.5 9.5 0 0 1 4 17Z',side)+oval(8.7,7.5,2.8,1.9,ice,'none'),
 torus:path('M1.7 12a10.3 7.8 0 1 0 20.6 0 10.3 7.8 0 1 0-20.6 0M7 12a5 2.8 0 1 1 10 0 5 2.8 0 1 1-10 0',face)+
    fill('M2.4 12Q12 21.5 21.6 12A9.6 7.1 0 0 1 2.4 12',side)+line('M4.6 9.8Q6.6 6.6 12 6.6',top,1.6),
 coil:repeat(3,i=>place(line('M4 7C3 3 19 0 20 5',ink,3.8)+line('M4 7C3 3 19 0 20 5',shade,1.6),0,i*5.7))+
    repeat(3,i=>place(line('M20 5C21 9 3 8 4 12',ink,3.9)+line('M20 5C21 9 3 8 4 12',face,1.9),0,i*5.55-.5)),
 pipe:place(path('M7 6H18a3.5 6 0 0 1 0 12H7Z',face)+line('M8 8H18',top,1.5)+oval(6.5,12,4.3,6,top)+oval(6.5,12,2.3,3.5,deep),-3.9,9.3,.96,-33),
 bounds:place(cylinder,4,3.8,.66)+dash('M2 7l10-5 10 5v10l-10 5-10-5ZM2 7l10 5 10-5M12 12v10',ink),
 array:repeat(4,i=>place(i===0?stock:solid,1+i%2*11,1+Math.floor(i/2)*11,.46)),
 radial:dot(12,12,7.8,'none',slate)+repeat(6,i=>dot(12+8.2*Math.sin(i*Math.PI/3),12+8.2*Math.cos(i*Math.PI/3),2.75,i?face:steel,ink))+dot(12,12,1.55),
 arrayPath:line('M2 20Q6 1 22 4',slate)+place(stock,-.2,12,.49)+place(solid,4.6,2.2,.46)+place(solid,13.25,-.2,.45),
 mirror3:axis('M12 1v22')+path('M1.5 17 9 5v15Z',steel)+path('M22.5 17 15 5v15Z',face),
 thicken3:path('M2 7q6-7 13-2l7 4v6q-7 7-13 3l-7-5Z',side)+path('M2 7q6-7 13-2l7 4q-7 8-13 3Z',top)+line('M9 12v6'),
 fill3:path('M2 4l10 5 10-5v12l-10 5-10-5Z',ice)+line('M12 9v12')+place(solid,4.7,7.1,.61),
 base3:place(stock,1.3,1,.85)+line('M2 21H22',blue,2.5)+plus(18,15),
 pcb3:rect(2,4,20,16,'#cdf6ed','#14695b',2)+line('M6 8h5v5h6M6 16h3M15 8h3','#097a6c',1.45)+
    [[6,8],[6,16],[17,13],[18,8]].map(([x,y])=>dot(x,y,1.6,white,'#097a6c')).join(''),
 datum3:dot(12,12,7.5,ice,ink)+line('M12 2v10h10',blue,2)+line('M12 12 4 20',mint,2)+dot(12,12,2.3),

 // Изменение
 press:path('M2 5l4-3 5 3v14l-5 3-4-3Z',steel)+path('M2 5l4 3 5-3-5-3Z',ice)+path('M6 8v14l5-3V5Z',face)+
   line('M8 12.5h14',white,4.2)+line('M9 12.5h13',blue,1.8)+fill('M8 12.5l4-3v6ZM23 12.5l-4-3v6Z',blue),
 round:path('M2 8l6-5h7q7 0 7 7v5l-6 6H2Z',shade)+path('M2 8l6-5h7L9 8Z',ice)+
   path('M9 8l6-5q7 0 7 7l-6 6q0-8-7-8Z',face)+path('M2 8h7q7 0 7 8v5H2Z',steel)+line('M12.4 8.6l5.4-4.4',top,1.3),
 chamfer3:path('M2 8l6-5h8l6 6v6l-6 6H2Z',shade)+path('M2 8l6-5h8l-6 5Z',ice)+path('M10 8l6-5 6 6-6 5Z',face)+path('M2 8h8l6 6v7H2Z',steel),
 shell:path('M2 6.5 8 2h14v14l-6 6H2Z',shade)+path('M2 6.5 8 2h14l-6 4.5Z',ice)+
    path('M2 6.5h14V22H2Z',face)+path('M5 9.5h8v9.5H5Z',deep)+path('M5 9.5h4v6l-4 3.5Z',side,ink,.9)+path('M5 19l4-3.5h4V19Z',top,ink,.9),
 hollow:path('M2 4h20v17H2ZM6 8v9h12V8Z',face)+path('M6 17 10 13h8v4Z',top)+path('M6 8h4v5l-4 4Z',side),
 softer:path('M6 3h12q4 0 4 4v10q0 4-4 4H6q-4 0-4-4V7q0-4 4-4ZM9 7q-3 0-3 3v4q0 3 3 3h6q3 0 3-3v-4q0-3-3-3Z',face),
 draft3:path('M6 6l10-4 4 4 2 12-10 4-10-4Z',steel)+path('M6 6l7 3 7-3-4-4Z',ice)+
   path('M6 6 2 18l10 4 1-13Z',face)+dash('M2 18V4',rust)+line('M2 9l3 1',rust,1.6),
 scale:rect(2,2,20,20,ice,edge,1)+rect(2,13,9,9,face,ink,1)+arrow(11,13,10,-45),
 union3:path('M2 11l6-4 4 2V5l6-3 4 2v11l-10 7-10-5Z',face)+
    path('M2 11l6-4 4 2V5l6-3 4 2-6 4v4l-4 3Z',top)+
    path('M12 15l4-3V8l6-4v11l-10 7Z',side)+line('M12 5l4 3M12 9l4 3M2 11l10 4'),
 face:place(stock,-1.3,1,.88)+path('M12.5 11 19 7.5v10l-6.5 3.3Z',face,edge)+
   dash('M10 10v10',slate)+arrow(15,13.3,8,0),
 replace3:place(stock,1.5,6.1,.84)+path('M3 5.2 12 1.4 21 5.2 12 9Z',face)+arrow(12,6,9,90),
 splitFace:stock+path('M2.5 6.7l9.5 5v5L2.5 12Z',face)+line('M2.5 12l9.5 4.7 9.5-5',rust,2.1),
 split:path('M2 5.5 12 1l10 4.5v3L12 13 2 8.5Z',side)+path('M2 5.5 12 1l10 4.5L12 10Z',top)+
   line('M12 10v3')+path('M2 15.5 12 11l10 4.5v3L12 23 2 18.5Z',shade)+path('M2 15.5 12 11l10 4.5L12 20Z',steel)+
   line('M12 20v3')+line('M2 11.5 12 16l10-4.5',amber,1.9),
 slice3:dot(12,12,10,face,ink)+path('M2 12a10 10 0 0 1 20 0q-10 6-20 0Z',ice)+line('M1.5 12q10.5 6 21 0',rust,1.8),
 move3:line('M12 3v18M3 12h18',deep,1.8)+repeat(4,i=>place(fill('M0-11l4 4h-8Z',deep),12,12,1,90*i))+place(solid,6,6,.5),
 align3:rect(2,3,6,16,steel)+rect(13,10,7,9,top)+line('M1.5 21h21',blue,1.9)+arrow(16.5,2,6,90),
 delete3:rect(5,6.5,14,15,'#ffe7e8',ink,2)+line('M3 6h18M9 6V3h6v3',ink,1.65)+line('M9 10v8M15 10v8',red,2),
 exclude3:place(stock,-.1,1,.9)+dot(17,17,5.6,red,white,1.3)+line('M14.2 17h5.6',white,1.7),
 arrange3:rect(2,2,20,20,ice,ink,1.4)+rect(5,5,6,9,face,edge)+rect(14,5,5,5,steel)+path('M5 19v-2h9v-4h5v6Z',face,edge),
 simplify3:place(stock,6.3,5.9,.78)+place(cylinder,0,1,.53)+line('M2 3l9 9M11 3l-9 9',red,1.85),
 volume3:solid+line('M2 12l10 5 10-5M7 4.5l10 5v10M17 4.5 7 9.5v10',ice,1.25),
 material3:repeat(3,i=>place(path('M2 8l10-5 10 5-10 5Z',[shade,face,top][i]),0,9-i*5)),
 paint3:dot(12,12,10,white,ink)+fill('M12 12 3 15A9.5 9.5 0 0 1 12 2.5Z',face)+fill('M12 12V2.5A9.5 9.5 0 0 1 21 15Z',amber)+fill('M12 12 21 15A9.5 9.5 0 0 1 3 15Z',mint)+dot(12,12,3,white,ink,1),
 library3:rect(2,3,6,18,steel)+rect(8,3,6,18,top)+path('M14 5l4-1 4 16-4 1Z',face)+line('M4 7h2M10 7h2M4 17h2M10 17h2',ink,1.5),
 formula:line('M14 3C5-1 12 24 3 21M4.5 10h8',deep,2.4)+line('M14 12l7 8m-7 0 7-8',ink,2),
 rebuild3:place(stock,5,5,.58)+line('M3 9A9.8 9.8 0 0 1 20 6M21 15a9.8 9.8 0 0 1-17 3',blue,1.9)+fill('M16 8l6 1-1-6ZM8 16l-6-1 1 6Z',blue),
 bom3:rect(7,3,15,18,white,ink,1)+rect(7,3,15,5,face)+line('M13 8v13M7 12h15M7 16h15')+place(stock,-.5,9,.55),

 // Сборка и конфигурации
 part3:place(stock,4.5,4.9,.8)+place(solid,-.3,0,.49)+arrow(7.5,8,9,38),
 newcube:place(stock,-.5,.4,.91)+plus(18,18),
 copy3:place(solid,8,.6,.67)+place(stock,.6,8,.67)+line('M4 8V4h4m8 16h4v-4',blue,1.8),
 links:rect(1.7,2,7.2,7.2,top)+rect(15,14.7,7.2,7.2,face)+line('M9 5h9v6M15 19H6v-6',edge,1.6)+dot(18,11,1.6)+dot(6,13,1.6),
 mateAlign:rect(3,3,7,17,steel)+rect(14,8,7,12,top)+line('M2 21H22',blue,2)+arrow(12.1,3,9,90,rust,1.5),
 angle3:path('M2 4l4-2 8 15 7-4 1 4-10 5Z',steel)+line('M9 8q6-3 10 5',blue,2)+fill('M14 12l6 2 1-6Z',blue),
 center3:path('M2 6l5-3v15l-5 3Z',steel)+path('M17 6l5-3v15l-5 3Z',steel)+path('M10 6l4-3v15l-4 3Z',face,edge)+line('M3 12h6m6 0h6',rust,1.6),
 tangent:dot(9.5,13,7.7,top,ink)+path('M7 3h4l12 12v4Z',steel)+dot(15,7.5,2.1),
 joint3:path('M2 5l5-3 4 2v13l-5 3-4-2Z',steel)+path('M2 5l4 2 5-3v13l-5 3V7',shade)+
    path('M13 7l5-3 4 2v13l-5 3-4-2Z',face)+path('M13 7l4 2 5-3v13l-5 3V9',side)+
    line('M6 12h12',white,3)+line('M6 12h12',rust,1.5)+dot(6,12,2)+dot(18,12,2),
 inplace3:path('M2 7 11 2v15l-9 5Z',steel)+path('M13 2l9 5v15l-9-5Z',face)+rect(9.6,2,4.8,16,amber,ink,1.6)+line('M9.6 7h4.8M9.6 13h4.8'),
 rigid3:place(stock,4,0,.62)+place(solid,0,8,.6)+place(stock,9,7.7,.6)+rect(13,15,9,7,amber,ink,1)+line('M15 15v-2a2.5 2.5 0 0 1 5 0v2',ink,1.8),
 drive3:place(cylinder,1.7,2.4,.74)+line('M3 10C-2 19 17 22 21 13',blue,2)+fill('M16 12l6-3-.2 6Z',blue),
 motion3:dot(8,15,6,top,ink)+dot(16,8,6,face,ink)+line('M8 15l8-7',ink,3.8)+dot(8,15,1.55)+dot(16,8,1.55),
 study3:line('M3 2v19h19',ink,1.6)+line('M4 16q5-22 10-10t8 2',blue,2)+dot(9.5,4.4,1.8)+dash('M10 7v12'),
 contacts3:place(stock,0,2,.75)+place(solid,6,6,.75)+path('M8 11l6-3v8l-6 3Z',amber,rust),
 contactAll3:place(stock,4,0,.65)+place(stock,-1,8,.65)+place(stock,9,8,.65)+line('M5 10l7 4 7-4M12 14v7',rust,2.5),
 revolute3:place(cylinder,6.5,1.6,.47)+axis('M12 1v21')+path('M2 11l7-1v6l-7 1Z',steel)+path('M15 9l7-1v6l-7 1Z',face)+line('M5 18q3 6 13 1',blue,1.9)+fill('M14 17h7l-4 5Z',blue),
 prismatic3:path('M2 12l5-3 15 5v5l-5 3-15-5Z',shade)+path('M2 12l15 5 5-3-15-5Z',ice)+place(solid,3,3,.6)+arrow(13,3,9,16),
 configNew:rect(2,3,17,17,white,ink,1.5)+rect(2,3,17,4,top)+line('M8 7v13M2 12h17M2 16h9',slate)+plus(18,17.5),
 table:rect(2,3,20,18,white,ink,1.5)+rect(2,3,20,5,face)+path('M2 8h6v13H2Z',steel)+line('M14 8v13M2 14h20')+line('M16 10l1 2 3-3',blue,1.3),
 variant:line('M3 5h18M3 12h18M3 19h18',ink,1.8)+dot(8,5,3,top,edge)+dot(16,12,3,face,edge)+dot(10,19,3,top,edge),
 // Опорная геометрия
 axes:arrow(8,14,12,-90,blue)+arrow(8,14,14,10,red)+arrow(8,14,9,135,mint)+dot(8,14,1.8,white,ink),
 plane3:path('M2 7l8-5v14l-8 5Z',steel)+path('M14 8l8-5v14l-8 5Z',top,edge)+arrow(6,13,12,-8,blue),
 angled:path('M2 16l10-6 10 5-11 7Z',steel)+path('M2 16l10-6 5-8L7 6Z',top,edge)+line('M2 16l10-6',rust,2)+
   line('M13 19q1-6-4-8',blue,1.5)+fill('M11 8l-5 3 6 2Z',blue),
 tangentPlane:place(cylinder,0,4,.78)+path('M6 3l15 4 1 11-15-4Z',top,edge,1.15,'fill-opacity=".86"')+line('M14 5l1 11',rust,1.7),
 middle3:path('M2 6l6-4v16l-6 4Z',steel)+path('M16 6l6-4v16l-6 4Z',steel)+path('M9 6l6-4v16l-6 4Z',face,edge),
 perpPlane:flat+path('M6 14V4l11-3v11L6 17Z',top,edge)+line('M6 14l11-5M9 13l4 1v4',rust,1.35),
 edgePlane:path('M2 9 14 3l8 12-12 6Z',top,edge)+line('M2 9 14 3M10 21l12-6',rust,2.1),
 threept:path('M2 14l7-10 13 5-7 11Z',top,edge)+dot(3,14,2)+dot(9,4,2)+dot(21,9,2),
 pathPlane:path('M7 5l10-3v17l-10 3Z',top,edge)+line('M1.5 20C8 5 14 21 22.5 5',ink,1.8)+dot(12,13,2),
 axis3:place(cylinder,1.8,3.7,.77)+line('M11 1v22',white,3.2)+axis('M11 1v22')+dot(11,8,1.55),
 normal3:place(flat,0,4)+line('M12 17v-6h5v3',edge,1)+arrow(12,16,14,-90)+dot(12,16,1.8),
 planes3:path('M2 4l20 7v10l-20-7Z',steel)+path('M2 11l20-7v10L2 21Z',top,edge,1.1,'fill-opacity=".78"')+line('M12 2v20',rust,2),
 axisTwo:dash('M2 21 22 3',ink,1.7)+line('M6 17l12-10',blue,1.8)+dot(6,17,2)+dot(18,7,2),
 axisEdge:place(stock,1.2,3.5,.78)+dash('M10.6 1v22',blue,1.6)+line('M10.6 13v7.5',rust,2.5),
 vertex3:stock+dot(12,11.7,3.1),
 point:line('M12 2v20M2 12h20',slate,1.4)+dot(12,12,4),
 crossEdge:line('M3 4l18 16M2 18 22 6',edge,1.8)+dot(12,12,3.1),
 crossPlane:flat+path('M3 4l18 6v10l-18-6Z',steel)+path('M3 10l18-6v10L3 20Z',top,edge,1,'fill-opacity=".8"')+dot(12,12,3),
 centerPoint:dot(12,12,9.3,ice,edge)+dash('M12 1v22M1 12h22')+dot(12,12,2.8),
 edgePoint:flat+axis('M12 12 3 22')+line('M12 12 21 2',blue,1.9)+dot(12,12,3),
 curvePoint:line('M2 19C6-6 16 28 22 4',edge,2)+dot(12,12,3.1),

 // Анализ
 measure:path('M2 12h20v8H2Z',top)+line('M6 12v4m4-4v2m4-2v4m4-4v2')+
    line('M2 3v6M22 3v6M3 6h18',deep,1.3)+fill('M2 6l5-2.8v5.6ZM22 6l-5-2.8v5.6Z',deep),
 section:path('M6 7l8-5 8 4v11l-8 5-8-4Z',shade)+path('M6 7l8-5 8 4-8 5Z',ice)+path('M6 7l8 4v11l-8-4Z',face)+
    path('M2 4l8 4v14l-8-4Z','#fff2d6',rust)+line('M2 9l3-3M2 14l6-6M2 18l8-8M5 20l5-5M8 21l2-2',rust,1.1),
 interference3:place(stock,-.5,0,.79)+place(solid,6,6,.78)+path('M8 11l7-3 2 1v6l-7 3-2-1Z',red,'#ac243e'),
 mass3:dot(12,12,8.5,white,ink)+path('M12 12V3.5a8.5 8.5 0 0 1 8.5 8.5ZM12 12v8.5a8.5 8.5 0 0 1-8.5-8.5Z',ink)+line('M12 1v22M1 12h22',blue,1.2),
 comb:line('M2 20C10 17 10 5 22 5',ink,2)+line('M5 18l-3-4m6 1-5-5m7 2L5 6m8 3L9 3m7 4-2-5m5 3V2',blue,1.25)+line('M2 14Q6 1 19 2',edge,1),
 map:rect(2,2,20,20,side,ink,2)+fill('M3 3h18v16Q7 19 3 10Z',mint)+fill('M3 3h18v12Q7 15 3 6Z','#ffcf4f')+fill('M5 3h16v7Q13 10 5 3Z',red),
 draft:fill('M2 20 7 4h10l5 16Z',face)+fill('M7 4h10l1 4H6Z',red)+fill('M6 8h12l1.5 5h-15Z',amber)+fill('M4.5 13h15l1 3h-17Z',mint)+
    line('M2 20 7 4h10l5 16Z')+axis('M12 1v22'),
 env:dot(12,12,10,top,ink)+fill('M2.6 12l5-2 4 3L18 8l3.4 4A9.4 9.4 0 0 1 2.6 12Z',deep)+fill('M4 16q9-4 16 1a9.3 9.3 0 0 1-16-1Z',face)+dot(8,7.5,2.1,white,'none'),
 iso:path('M2 3q8 6 19 1-4 7 1 17-11-6-19 0Q7 10 2 3Z',ice)+line('M8 6q3 6 1 13M15 6q-3 7 1 13M5 10q8 3 15-1M5 16q7-3 15 0',edge,1.1),
 zebra:rect(2,2,20,20,white,ink,2)+repeat(3,i=>place(fill('M3 2q9 10 0 20h3q9-10 0-20Z',ink),5*i,0)),
 access:place(bolt,7.5,-.3,.59)+path('M3 9h5v7h9V9h5v12H3Z',steel)+line('M8 16h9',mint,2.25)+arrow(12.5,10,5.5,90,blue,1.3),
 radius:path('M2 21V10Q2 3 9 3h13v6H10q-2 0-2 2v10Z',steel)+line('M2 11Q2 3 10 3',blue,1.8)+arrow(18,18,16,-135,rust,1.4)+dot(18,18,1.7),
 stack3:rect(2,8,20,5,top)+rect(2,13,20,5,shade)+rect(9.4,6,5.2,15,white)+rect(6,3,12,4,amber,ink,1)+rect(7,18,10,4,amber,ink,1),
 navigator3:line('M5 5v13h9M5 11h9',slate,1.65)+rect(2,2,8,5.5,top,ink,1)+rect(12,9,10,5,face,ink,1)+rect(12,16,10,5,steel,ink,1),
 colors:place(cube('#ffecc4',amber,'#ea8147'),4.6,-.3,.61)+place(solid,-.5,8,.62)+place(cube('#baf6ea','#2fd6aa','#13a788'),9.5,8,.62),
 groups3:path('M2 7 13 2l9 7-5 13-13-3Z',face)+path('M2 7l11-5-4 10Z',amber)+path('M9 12l13-3-5 13Z',mint)+line('M9 12l-5 7m5-7 8 10M13 2l-4 10'),
 history3:line('M3 10A9.4 9.4 0 1 1 5 18',edge,1.9)+fill('M1 4l7 6H1Z',edge)+line('M12 6v6l5 3',ink,1.8)+dot(12,12,1.5,blue,blue),
 eco:path('M4 19Q-1 6 21 2q1 23-17 17Z','#aff0d8',ink)+line('M2 22 16 8m-6 6 5 1M9 15V9','#087a59',1.8),
 // Вставка, выбор и подменю
 decal3:stock+path('M4 10l6 3v6l-6-3Z',top,edge,1)+path('M4 16l2-2 2 2 2-1v4Z',side,edge,.75)+path('M7 12l3 1v3Z',white,edge,.9),
 canvas3:rect(2,4,20,16,ice,ink,1.7)+dot(16.6,8.4,2,amber,'none')+
   path('M2 17l6-7 6 7 3-4 5 4v3H2Z',face,edge)+fill('M8 11l6 7 3-4 4 4v1H13Z',side),
 svg3:sheet+line('M6 18Q10 7 18 14',blue,1.8)+line('M5 13l8-4',slate,1.1)+dot(6,18,1.55,white,edge)+dot(18,14,1.55,white,edge)+dot(10,10.5,1.5),
 dxf3:sheet+path('M7 10h4v5h6v4H7Z',top,edge,1.35)+line('M14 11h3M16 10v3',rust),
 mesh:path('M2 8l10-6 10 7-5 12-11-1Z',top)+path('M2 8l9 4-5 8Z',face)+path('M11 12l11-3-5 12Z',side)+line('M12 2l-1 10 6 9M6 20l16-11',edge,1)+
    fill('M13 4l6 4-6 2Z',white),
 fastener3:place(bolt,8,-4,1,30),
 mcmaster3:path('M2 7l10-5 10 5v10l-10 5-10-5Z','#fff2b0')+line('M2 7l10 5 10-5M12 12v10M7 5l10 5v5',rust,1.4)+place(bolt,0,6,.69),
 maker3:path('M2 21V9l6 3V8l7 4 1-10h4l2 19Z',steel)+line('M5 16h2m3 0h2m3 0h2',blue,2.5)+line('M16 6h4'),
 trace3:place(stock,.7,.5,.75)+line('M5 13v6h12',blue,1.6)+place(solid,10.3,9,.6),
 components3:dash('M2 2h17v16H2Z',blue,1.3)+place(stock,3.2,3.1,.56)+cursor,
 faces3:cube(ice,steel,side)+line('M12 12l9-5v10l-9 5Z',deep,1.4),
 edges3:stock+line('M12 12v10M3 7l9 5 9-5',blue,2.4),
 clear3:place(cursor,-7,-6,1.29)+line('M15 2l7 7m0-7-7 7',red,2.15),
 board3:sheet+rect(7,11,15,10,'#b1e6d9',ink,1)+line('M10 15h4v3h5',mint,1.6)+dot(10,15,1.2)+dot(19,18,1.2),
 cell3:repeat(3,i=>place(path('M2 5l4-2 4 2v5l-4 2-4-2Z',ice,edge),i===2?6:1+i*10,i===2?8:0))+
   line('M2 16l5 3m10 0 5-3',slate),
 meshBody3:place(stock,6.1,6.1,.78)+path('M1 6l7-5 6 6-7 6Z',top,ink)+line('M1 6l13 1M8 1l-1 12',edge),
 topView:rect(3,3,18,18,top,edge)+arrow(12,14,10,-90),
 frontView:cube(ice,face,shade),
 rightView:cube(ice,steel,side),
}
// Keep this artwork independent from the surrounding toolbar's inherited CSS.
module.exports = Object.fromEntries(Object.entries(tool).map(([id,svg])=>[id,
  '<g stroke-linejoin="round" stroke-linecap="round">'+svg+'</g>']))
