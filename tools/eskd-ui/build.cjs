// Run from the repository root with Node and lucide. The HTML has no runtime dependencies.
const fs=require('node:fs'),path=require('node:path')
const sheet=require('./sheet.cjs'),layout=require('./layout.cjs')
const root=path.resolve(__dirname,'../..')
const read=(file,enc='utf8')=>fs.readFileSync(path.join(root,file),enc)
const png=name=>'data:image/png;base64,'+read('assets/ui/kinetra-'+name+'.png','base64')
const doc=JSON.parse(read('examples/eskd-housing.sldrcad'))
const art=sheet(doc,read('assets/eskd/OpenGostTypeB-Regular-ostroke.ttf','base64'))
const css=fs.readFileSync(path.join(__dirname,'style.css'),'utf8')
const app=fs.readFileSync(path.join(__dirname,'app.js'),'utf8')
const notice=['assets/ui/Lucide-LICENSE.txt','assets/eskd/OpenGost-LICENSE.txt'].map(f=>read(f)).join('\n')
const page=`<!doctype html><html lang="ru"><head><meta charset="utf-8"><title>Корпус · Чертёж ЕСКД — Кинетра</title>
<meta name="viewport" content="width=device-width, initial-scale=1"><link rel="icon" href="${png('icon')}">
<style>${css}</style></head>
<body>${layout(png('logo'),art)}<script type="text/plain" id="licenses">${notice}</script>
<script>${app}</script></body></html>`
const dir=path.join(root,'output/Kinetra-UI')
fs.mkdirSync(dir,{recursive:true})
fs.writeFileSync(path.join(dir,'Чертёж.html'),page)
if(process.argv.includes('--integrate')){
    const file=path.join(dir,'Кинетра.html')
    const old=fs.readFileSync(file,'utf8')
    const match=/<main class="screen eskd" id="eskd">[\s\S]*?<\/main>(?=<div id="pop")/
    if(!match.test(old))throw Error('Missing drawing screen')
    const srcdoc=page.replaceAll('&','&amp;').replaceAll('"','&quot;').replaceAll('<','&lt;')
    const embed='<main class="screen eskd" id="eskd"><iframe title="Чертёж ЕСКД" style="border:0;width:100%;height:100%" srcdoc="'+srcdoc+'"></iframe></main>'
    const handler=`function openWorkspace(e){
 const frame=document.querySelector('#eskd iframe')
 if(e.source!==frame.contentWindow||!Number.isInteger(e.data?.workspace)||e.data.workspace<0||e.data.workspace>4)return
 visit(e.data.workspace)
}
addEventListener('message',openWorkspace)\n`
    let next=old.replace(match,()=>embed)
    if(!next.includes('function openWorkspace(e)'))next=next.replace('function route(){',handler+'function route(){')
    fs.writeFileSync(file,next)
}
