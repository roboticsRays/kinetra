const {chromium}=require('playwright')
const {pathToFileURL}=require('node:url')
const path=require('node:path')
const dir=path.resolve(__dirname,'../../output/Kinetra-UI')
const root=pathToFileURL(path.join(dir,'Кинетра-Тёмная.html')).href
const flag=v=>process.argv.includes('--'+v)
const names=['home','sketch','model','code','eskd','sim','circuit','extrude']
const wanted=process.argv.slice(2).filter(n=>names.includes(n))
;(async()=>{
 const b=await chromium.launch({channel:'msedge',headless:true})
 try{
    const page=await b.newPage({viewport:{width:1680,height:1000},deviceScaleFactor:flag('publish')?1.5:1})
    const errors=[]
    page.on('pageerror',e=>{errors.push(e.message);console.error(e.message)})
    await page.goto(root)
    const snap=async n=>{
        const id=n==='extrude'?'model':n
        const url=root+'#'+id
        await page.goto(url)
        await page.locator('main.current#'+id).waitFor({state:'visible',timeout:3000})
        if(n==='extrude'){
            await page.getByRole('button',{name:'Выдавить',exact:true}).click({timeout:3000})
            await page.mouse.move(0,0)
        }
        if(n==='eskd')await page.frameLocator('#eskd iframe').locator('#sheet').evaluate(()=>document.fonts.ready)
        await page.evaluate(()=>document.fonts.ready)
        await page.waitForTimeout(120)
        const r=await page.evaluate(()=>[...document.querySelectorAll('.current :is(header,.row,.bank,.bank>div,.codetools,.status,footer,.quick button,.right,.left,.labbar,.deck)')].filter(el=>el.clientWidth&&el.scrollWidth>el.clientWidth+2).map(el=>el.className+' '+(el.scrollWidth-el.clientWidth)))
        console.log(n,r)
        await page.screenshot({path:(flag('publish')?dir+'/':'tmp/')+'dark-'+n+'.png'})
    }
    for(const n of wanted.length?wanted:names)await snap(n)
    if(flag('check'))await require('./check.cjs')(page,root)
    if(flag('publish')&&!wanted.length)await require('./overview.cjs')(b,dir)
    if(errors.length)throw Error(errors.join('\n'))
 }finally{await b.close()}
})().catch(err=>{console.error(err);process.exit(1)})
