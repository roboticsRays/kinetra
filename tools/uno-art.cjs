// Native sprites adapted from this project's Arduino UI mockup. Regenerate with Node and sharp.
// Contact centres in the 438 × 314 viewBox correspond to crates/firmware/src/uno.rs.
const sharp=require('sharp')
const dir=require('node:path').join(__dirname,'..','assets','ui','uno-r3')
require('node:fs').mkdirSync(dir,{recursive:true})
const defs=`<linearGradient id="pcb" x1="0" x2="1" y1="0" y2="1"><stop stop-color="#0399ac"/><stop offset=".5" stop-color="#047d99"/><stop offset="1" stop-color="#00648c"/></linearGradient>
<linearGradient id="silver" x1="0" x2="0" y1="0" y2="1"><stop stop-color="#7b94a7"/><stop offset=".17" stop-color="#f8fcff"/><stop offset=".33" stop-color="#bbccde"/><stop offset=".69" stop-color="#eff6ff"/><stop offset=".95" stop-color="#8f9db0"/><stop offset="1" stop-color="#55667d"/></linearGradient>
<linearGradient id="black" x2=".15" y2="1"><stop stop-color="#435060"/><stop offset=".4" stop-color="#202e3f"/><stop offset="1" stop-color="#131e2c"/></linearGradient>
<linearGradient id="bread" x2=".25" y2="1"><stop stop-color="#ffffff"/><stop offset=".64" stop-color="#f0f3f6"/><stop offset="1" stop-color="#e1e6ec"/></linearGradient>
<linearGradient id="metal"><stop stop-color="#556775"/><stop offset=".45" stop-color="#e7f2fe"/><stop offset="1" stop-color="#455065"/></linearGradient>
<linearGradient id="ceramic"><stop stop-color="#9c6834"/><stop offset=".18" stop-color="#e8b774"/><stop offset=".37" stop-color="#fff0bd"/><stop offset=".65" stop-color="#e4b075"/><stop offset="1" stop-color="#946236"/></linearGradient>
<radialGradient id="shine" cx=".49" cy=".49" r=".5"><stop stop-color="#fffdeb"/><stop offset=".2" stop-color="#fff1a7" stop-opacity=".85"/><stop offset=".53" stop-color="#ffcf83" stop-opacity=".36"/><stop offset="1" stop-color="#fff9ef" stop-opacity="0"/></radialGradient>`
const seq=(n,fn)=>Array.from({length:n},(_,i)=>fn(i)).join('')
const g=(x,y,body,att='')=>'<g transform="translate('+x+' '+y+')" '+att+'>'+body+'</g>'
const rect=(x,y,w,h,f,r=0,st='none',sw=1)=>'<rect x="'+x+'" y="'+y+'" width="'+w+'" height="'+h+'" rx="'+r+'" fill="'+f+'" stroke="'+st+'" stroke-width="'+sw+'"/>'
const dot=(x,y,r,f,s='none',w=1)=>'<circle cx="'+x+'" cy="'+y+'" r="'+r+'" fill="'+f+'" stroke="'+s+'" stroke-width="'+w+'"/>'
const path=(d,c,w=1,f='none',other='')=>'<path d="'+d+'" stroke="'+c+'" stroke-width="'+w+'" fill="'+f+'" stroke-linecap="round" stroke-linejoin="round" '+other+'/>'
const text=(x,y,t,c='#344e71',sz=12,weight=500,a='middle',attrs='')=>'<text x="'+x+'" y="'+y+'" text-anchor="'+a+'" font-size="'+sz+'" fill="'+c+'" font-weight="'+weight+'" '+attrs+'>'+t+'</text>'
const ledColors={red:['Красный','#ff3128','#ab1428','#ff564a'],green:['Зелёный','#14da7d','#04724d','#61ff9a'],blue:['Синий','#147aff','#073fa6','#54ceff'],yellow:['Жёлтый','#ffb900','#a85a00','#ffe181']}
const digital=['SCL','SDA','AREF','GND3','D13','D12','D11','D10','D9','D8','D7','D6','D5','D4','D3','D2','D1','D0']
const power=['NC','IOREF','RESET','3V3','5V','GND','GND2','VIN','A0','A1','A2','A3','A4','A5']
const UnoPins={}
digital.forEach((v,i)=>UnoPins[v]=[134+i*15+(i>=10?10:0),16])
power.forEach((v,i)=>UnoPins[v]=[202+i*15+(i>=8?10:0),298])
function arduino(){
 let body=path('M35 2H417V20L436 39V255L418 273V312H35Z','#00516b',3,'url(#pcb)')
 body+=path('M38 5H413M38 308V6','#5acddb',1.25)
 for(let [x,y] of [[113,19],[419,52],[409,218],[111,295]])body+=dot(x,y,10.6,'#c4dbe3','#e9fcff',1.2)+dot(x,y,6.8,'#f8fbff','#86a7ba',1.4)
 let traces=''
 for(let i=0;i<14;i++){
  const u=194+i*15+(i>=6?10:0),v=201+i*14
  traces+='M'+u+' 29v'+(38+i*3)+' L'+v+' '+(90+i*4)+'V180 M'+v+' 221v22l'+(5+i*.8)+' 16V282 '
 }
 for(let i=0;i<6;i++)traces+='M48 '+(40+i*18)+'h'+(80-i*5)+'l36 36h27 M105 '+(187+i*9)+'h'+(30-i*4)+'l39 39v26 '
 body+=path(traces,'#60c2ca',1.3,'none','opacity=".49"')
 body+=rect(125,7,153,18,'url(#black)',2)+rect(285,7,123,18,'url(#black)',2)+rect(193,289,123,18,'url(#black)',2)+rect(323,289,93,18,'url(#black)',2)
 for(let [k,[x,y]] of Object.entries(UnoPins)){
  body+=rect(x-5.8,y-5.8,11.6,11.6,'#33465a',1.3,'#0e2031',1)+rect(x-3.5,y-3.5,7,7,'#061322',.9)
  let t=k.replace(/^D/,'').replace(/GND\d/,'GND').replace('3V3','3.3V')
  if(['11','10','9','6','5','3'].includes(t))t='~'+t
  if(k==='D0')t='0 RX'
  if(k==='D1')t='1 TX'
  const side=y===16
  body+=g(x+3.4,side?30:284,'<g transform="rotate(-90)">'+text(0,0,t,'white',10.5,700,side?'end':'start')+'</g>')
 }
 body+=text(301,68,'DIGITAL   (PWM ~)','#e1fcff',10.6,600)+text(352,259,'ANALOG IN','#dcf9ff',10.4,600)+text(251,251,'POWER','#e8fbff',10.4,600)
 body+=rect(44,13,39,34,'url(#silver)',3,'#9bafc0')+dot(63,30,11,'#ea5358','#671829',1.8)+dot(61,27,6,'#fa797b')+text(94,35,'RST','white',9,600)
 body+=rect(0,64,100,79,'#536177',4)+rect(1,63,97,76,'url(#silver)',3,'#b7c8d5',1.4)+rect(6,63,8,76,'#ffffff50',2)+rect(44,76,15,7,'#6b8193',1)+rect(44,119,15,7,'#6b8193',1)+path('M91 67v66','#d3e2ef',3)
 body+=text(109,156,'USB','#efffff',10,500)
 body+='<g transform="translate(152 110) rotate(45)">'+seq(4,i=>'<g transform="rotate('+i*90+')">'+seq(7,j=>rect(-16+j*5,-24,2.5,8,'#def2f6',.4))+'</g>')+rect(-19,-19,38,38,'url(#black)',3,'#182233',2)+dot(-12,-12,3,'#131e32')+'</g>'
 body+=rect(15,228,92,55,'#132234',4)+rect(16,229,88,49,'url(#black)',4)+rect(17,230,10,49,'#0d1626',2)+rect(29,230,5,49,'#4e596f',1)+rect(48,237,43,33,'#192533',4)
 for(let [x,y] of [[124,222],[151,253]])body+=dot(x,y,17,'#16263a')+dot(x-1,y-2,13,'#c1d3e4','#798fa3',2)+path('M'+(x-12)+' '+(y-5)+'h22','#57667c',3)
 body+=rect(53,173,51,27,'url(#black)',3)+rect(50,173,10,27,'url(#silver)',2)+seq(3,i=>rect(103,173+i*11,13,5,'#c4d6e0'))
 body+=rect(183,172,212,59,'#111f31',4)+seq(14,j=>rect(192+j*14.9,168,6,67,'url(#silver)',1))+rect(185,178,208,46,'url(#black)',3,'#050b13',1.3)+dot(196,202,4,'#0e1c2b')+text(290,205,'ATMEGA328P','#c9d4df',12,500,'middle','letter-spacing="1.5"')
 body+=rect(191,85,40,17,'url(#silver)',9,'#94b9d1',2)+rect(196,90,30,7,'#e1f4ff',4)
 for(let [x,y] of [[179,132],[180,145],[187,62],[147,188],[104,165],[127,165],[206,110],[206,123],[355,117],[355,133]])body+=rect(x,y,16,6,'#d7e5ef',1)+rect(x+3,y,10,6,'#414857',1)
 body+=rect(391,109,28,42,'#192734',2)+rect(103,57,42,28,'#192734',2)
 for(let i=0;i<6;i++) {
   body+=rect(394+i%2*14,112+14*Math.floor(i/2),8,8,'#ffd57b',.6)
   body+=rect(134-14*Math.floor(i/2),60+i%2*14,8,8,'#ffd57b',.6)
 }
 body+=dot(387,116,2,'white')+dot(149,64,2,'white')
 body+=text(405,162,'ICSP','white',9,600)+text(78,57,'ICSP1','white',9,600)
 body+=rect(175,73,11,6,'#b4d2d7',1)+text(169,79,'L','#fff',10,600)
 body+=text(291,120,'UNO','#fff',44,700,'middle','letter-spacing="1.5"')+text(291,141,'R E V   3','#e9ffff',12,600)
 body+=text(370,95,'ON','#efffff',10,600)+dot(391,91,5,'#405f50','#b3daca',1.5)
 return body
}
function resistor(v){
 const cols=['#161e28','#8d431e','#c92537','#fb7212','#ffd42a','#159653','#337be3','#864599','#86969d','#ffffff']
 const exp=Math.max(0,Math.floor(Math.log10(v))-1),a=Math.round(v/Math.pow(10,exp))
 return rect(-2,-60,4,120,'url(#metal)')+path('M-9 -32Q-12 -29 -11 -21L-9 -14V14L-11 21Q-12 29 -9 32H9Q12 29 11 21L9 14V-14L11 -21Q12 -29 9 -32Z','#ab7748',.8,'url(#ceramic)')+
 [cols[Math.floor(a/10)%10],cols[a%10],cols[exp],'#aa8131'].map((c,i)=>rect(i===0||i===3?-11:-9.2,[-25,-14,-3,19][i],i===0||i===3?22:18.4,5.5,c,.6)).join('')+rect(-6.5,-30,3.8,60,'#ffffff33',1.6)+rect(5.5,-31,3,62,'#00000012',2)
}
function diode(color,id){
 let [,c,edge,hot]=ledColors[color]
 const lens='M-26 -45V-73A26 26 0 0 1 26 -73V-45Z'
 return '<defs><radialGradient id="halo'+id+'"><stop stop-color="'+c+'" stop-opacity=".85"/><stop offset=".45" stop-color="'+c+'" stop-opacity=".37"/><stop offset="1" stop-color="'+c+'" stop-opacity="0"/></radialGradient><linearGradient id="lens'+id+'"><stop stop-color="'+edge+'"/><stop offset=".22" stop-color="'+hot+'"/><stop offset=".63" stop-color="'+c+'"/><stop offset="1" stop-color="'+edge+'"/></linearGradient></defs>'+
 rect(-12,-59,4,59,'url(#metal)')+rect(8,-59,4,59,'url(#metal)')+
 '<g opacity=".95">'+path(lens,edge,1.3,'url(#lens'+id+')')+rect(-30,-47,60,8,'url(#lens'+id+')',3,edge)+path('M-11 -48V-69L-5 -63M12 -48V-59L4 -65H17L12 -58','#62282470',4)+'</g>'+
 '<g data-light="'+id+'" style="opacity:0">'+dot(0,-71,86,'url(#halo'+id+')')+path(lens,hot,2,c)+dot(0,-71,35,'url(#shine)')+dot(0,-72,8,'#fffac6')+'</g>'+
 path('M-18 -69Q-19 -85 -6 -90','#fff',5,'none','opacity=".68"')+path('M-18 -62V-55','#fff',3,'none','opacity=".5"')+path('M-23 -45H15','#fff9ed',1.3,'none','opacity=".6"')
}

async function sprite(file,body,view,w,h) {
 const source='<svg xmlns="http://www.w3.org/2000/svg" viewBox="'+view+'" width="'+w+'" height="'+h+'" font-family="Segoe UI, sans-serif"><defs>'+defs+'</defs>'+body+'</svg>'
 await sharp(Buffer.from(source),{density:144}).resize(w,h).png().toFile(dir+'/'+file+'.png')
}
async function render() {
 for(const n of [1,2,4]) await sprite('uno'+n,arduino(),'0 0 438 314',438*n,314*n)
 await sprite('thumb',arduino(),'0 0 438 314',154,110)
 await sprite('resistor',resistor(330),'-14 -65 28 130',112,520)
 await sprite('axial','<g transform="rotate(-90) scale(1 0.633333)">'+resistor(330)+'</g>','-46 -14 92 28',368,112)
 await sprite('res-thumb','<g transform="rotate(58)">'+resistor(330)+'</g>','-65 -43 130 86',156,104)
 await sprite('led',diode('red','led'),'-32 -104 64 110',192,330)
}
render().catch(e=>{console.error(e);process.exitCode=1})
