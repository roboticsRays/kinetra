// Drafting-specific tools use the sketcher's colour key and 24-unit grid.
const {art}=require('../sketch-icons.cjs')
const lucide=require('lucide')
const blue='#0866ee', ink='#1c3964', pale='#c8e5ff', sky='#70b4ff'
const path=(d,c=ink,w=1.6,fill='none',attr='') => `<path d="${d}" stroke="${c}" stroke-width="${w}" fill="${fill}" ${attr}/>`
const dot=(x,y,r=1.95,c='#ffb643')=>`<circle cx="${x}" cy="${y}" r="${r}" fill="${c}" stroke="${c===sky?ink:'#b15a09'}" stroke-width="1"/>`
const ring=(r=8,c=ink,x=12,y=12)=>`<circle cx="${x}" cy="${y}" r="${r}" fill="none" stroke="${c}" stroke-width="1.55"/>`
const hatch=path('M3 9L9 3M3 15L15 3M3 21L21 3M9 21L21 9M15 21L21 15',blue,1.3)+path('M3 3H21V21H3Z',ink,1.55)
const sheet=path('M2 4H22V20H2Z',ink,1.45,'#f1f8ff')+path('M12 16H22V20H12Z',blue,1.2,pale)
const cube=path('M12 1 21 6 12 11 3 6Z',ink,1.25,pale)+path('M3 6 12 11V22L3 17Z',ink,1.25,sky)+path('M12 11 21 6V17L12 22Z',ink,1.25,blue)
const arrow=path('M1.8 12H7M17 12H22M5 9 2 12 5 15M19 9 22 12 19 15',blue,1.65)
const leader=path('M3 20 12 7H22',blue,1.9)+dot(3,20,1.9)
const custom={
 choose:path('M4 2.2 20.5 13.5 13.6 14.2 17.8 21 14.7 22.5 10.7 15.8 5.7 20.5Z',blue,1.6,'#a5ccff'),
 auto:path('M2 18L9 5H17A5.2 5.2 0 0 1 17 15.4H10V21',blue,1.85)+dot(2,18)+dot(9,5,1.8,sky)+dot(17,5,1.8,sky)+dot(10,21,1.8,sky),
 hatch, sheet, cube,leader,
 center:path('M1 12H23M12 1V23',blue,1.3,'none','stroke-dasharray="6 2 1 2"')+ring(7),
 linear:path('M3 4V20M21 4V20',ink,1.45)+path('M3 10H21M6 7.5 3 10 6 12.5M18 7.5 21 10 18 12.5',blue,1.9),
 diameter:ring(8)+path('M2 22 22 2M6.4 13.7 6.4 17.6 10.4 17.6M13.6 6.4H17.6V10.4',blue,1.85),
 radius:path('M3 19A16 16 0 0 1 19 3',ink,1.55)+path('M18.8 18.8 7.3 7.3M7.7 12 7.3 7.3 12 7.7',blue,1.8)+dot(19,19,1.7),
 angular:path('M14 2 2 20H22',ink,1.6)+path('M9 9.5A13 13 0 0 1 15 20M9 13V9.5H12.4M12.5 17 15 20 17.5 17',blue,1.7),
 datum:path('M2 21H22M12 18V11M6 2H18V11H6Z',ink,1.5)+path('M9 20H15L12 16Z',blue,1.2,blue)+path('M10 8.5 12 4 14 8.5M11 7H13',blue,1.25),
 tolerance:path('M1 6H23V18H1ZM11 6V18',ink,1.5)+ring(2.7,blue,6,12)+path('M14 13H20M17 10V16',blue,1.45),
 finish:path('M2 13 7 20 16 4H22',ink,1.9)+path('M2.5 13.5H10.6M15 9H21',blue,1.9),
 text:path('M4 6V3H20V6M12 4V21M8 21H16',ink,2.1)+path('M21 10V21M19 10H23M19 21H23',blue,1.4),
 pos:leader+path('M14 4V1M12 4H16M17 1Q22 1 18 4H21',ink,1.25),
 viewModel:sheet+'<g transform="translate(1 2) scale(.66)">'+cube+'</g>',
 projection:path('M2 3H13V12H2ZM2 15H13V21H2Z',ink,1.5,'#ecf5ff')+path('M16 3H22V12H16Z',blue,1.4,pale)+path('M15 18H21M18 15V21',blue,1.8),
 cut:path('M2 4H22V9H2ZM2 15H22V20H2Z',ink,1.45,pale)+path('M3 8L6 5M8 8L11 5M13 8L16 5M18 8L21 5M3 19L6 16M8 19L11 16M13 19L16 16M18 19L21 16',blue,1.2)+path('M1 12H23',ink,1.25,'none','stroke-dasharray="6 2 1 2"'),
 section:ring(9.4)+ring(4.2,blue)+path('M3.3 10 10 3.3M3.4 15 8.3 10.1M6.2 18.7L9.3 15.6M10 21L15 16M15.9 9.4L19.2 6.1M15 20.6L21 14.6M10.4 8.1L15.2 3.5M16 14L21 9',blue,1.1),
 detail:path('M2 17V6H13V16Z',ink,1.45,pale)+ring(3.2,ink,8,12)+path('M11 14L15 16M7 9 14 3',ink,1.45)+'<circle cx="16" cy="10" r="6.8" fill="white" stroke="#085de3" stroke-width="1.65"/>'+path('M12 10H20M16 6V14',blue,1.55),
 table:path('M2 3H22V21H2ZM2 9H22M2 15H22M9 9V21',ink,1.5)+path('M2 3H22V9H2Z',blue,1.45,pale),
 spec:path('M4 2H16L21 7V22H4ZM16 2V7H21',ink,1.45,'#eff7ff')+path('M7 10H18M7 14H18M7 18H18M10 10V18',blue,1.35),
 issue:path('M2 10V3H15L20 8V13M15 3V8H20M3 14H10M3 18H8',ink,1.5)+path('M11 17 14.5 20.5 22 12',blue,2.2),
 fit:path('M3 9V3H9M15 3H21V9M21 15V21H15M9 21H3V15',ink,1.7)+path('M7 8H17V16H7Z',blue,1.45,pale),
 snap:path('M3 21H21M3 21V3',ink,1.7)+path('M5 19 19 5',blue,1.5,'none','stroke-dasharray="3 2"')+dot(5,19,2.2)+dot(19,5,2.2,sky),
 ortho:path('M4 3V20H21M5 12H12V19','currentColor',1.8),
 line:art.line.body,rect:art['rectangle.two_point'].body,circle:art['circle.center'].body,arc:art['arc.three_point'].body,
 trim:art.trim.body,fillet:art.fillet.body,chamfer:art['chamfer.equal_distance'].body,move:art.move.body,mirror:art.mirror.body,offset:art.offset.body
}
function body(name){
    if(custom[name])return custom[name]
    if(!lucide[name])throw Error('Missing icon '+name)
    return lucide[name].map(([tag,attr])=>'<'+tag+' '+Object.entries(attr).map(([k,v])=>k+'="'+v+'"').join(' ')+'/>').join('')
}
module.exports=names=>'<svg width="0" height="0" style="position:absolute" aria-hidden="true"><defs>'+[...new Set(names)].map(n=>`<symbol id="i-${n}" viewBox="0 0 24 24">${body(n)}</symbol>`).join('')+'</defs></svg>'
