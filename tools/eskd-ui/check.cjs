// Run after "node tools/eskd-ui/build.cjs --integrate". Requires Playwright and Edge.
// Add --render to refresh the two high-resolution previews alongside the HTML.
const {chromium}=require('playwright')
const {pathToFileURL}=require('node:url')
const path=require('node:path')
const fs=require('node:fs')
const assert=require('node:assert/strict')
const dir=path.resolve(__dirname,'../../output/Kinetra-UI')
const url=name=>pathToFileURL(path.join(dir,name+'.html')).href
;(async()=>{
    const browser=await chromium.launch({channel:'msedge',headless:true})
    try{
        const page=await browser.newPage({viewport:{width:1800,height:1160},deviceScaleFactor:2})
        const errors=[]
        page.on('pageerror',err=>{errors.push(err.message);console.error(err)})
        page.setDefaultTimeout(10000)
        await page.goto(url('Чертёж'))
        await page.evaluate(()=>document.fonts.ready)
        const click=key=>page.locator(key).first().click()
        const cmd=key=>click('[data-cmd="'+key+'"]')
        const capture=async name=>{
            if(process.argv.includes('--render'))await page.screenshot({path:path.join(dir,name+'.png')})
        }
        assert.deepEqual(await page.evaluate(()=>[...document.querySelectorAll('use')].filter(u=>!document.querySelector(u.getAttribute('href'))).map(u=>u.getAttribute('href'))),[])
        await capture('05-eskd')
        await click('[data-eye=iso]')
        assert(!await page.locator('[data-part=iso]').isVisible())
        await click('[data-eye=iso]')
        await click('[data-flag=dims]')
        assert(!await page.locator('#sheet .dims').first().isVisible())
        await click('[data-flag=dims]')
        await page.locator('[data-select=section]').dblclick()
        await page.mouse.move(0,0)
        assert.notEqual(await page.locator('footer [data-cmd=zoom]').textContent(),'100%')
        await capture('05-eskd-section')
        await cmd('fit')
        await cmd('line')
        await page.mouse.click(1000,712)
        await page.mouse.move(1150,720)
        await page.mouse.click(1150,720)
        assert.equal(await page.locator('#additions>*').count(),1)
        await page.keyboard.press('Escape')
        await cmd('undo')
        assert.equal(await page.locator('#additions>*').count(),0)
        await cmd('redo')
        assert.equal(await page.locator('#additions>*').count(),1)
        await cmd('undo')
        await click('.form-link')
        await page.fill('input[name=name]','Корпус привода')
        await click('#dialog button[type=submit]')
        assert.equal(await page.locator('#caption').textContent(),'Корпус привода')
        for(const kind of ['svg','png','save']){
            const promise=page.waitForEvent('download')
            if(kind!=='save'){await cmd('export');await click('#menu [data-cmd='+kind+']')}
            else await cmd('save')
            const dl=await promise
            const file=await dl.path()
            assert(fs.statSync(file).size>50000)
            if(kind==='save'){
                await page.goto('about:blank')
                await page.setContent(fs.readFileSync(file,'utf8'))
            }
        }
        assert.equal(await page.locator('#caption').textContent(),'Корпус привода')
        await cmd('grid')
        assert(await page.locator('#work.grid').count())
        for(let width of [1920,1680,1600,1536,1440,1366,1280,1024]){
            await page.setViewportSize({width,height:Math.round(width*.5625)})
            await page.evaluate(()=>new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(resolve))))
            const overflow=await page.evaluate(()=>['#ribbon','header','.controls','#tree','#prop-body','footer'].filter(s=>{
                const b=document.querySelector(s)
                return b.scrollWidth>b.clientWidth+1
            }))
            assert.deepEqual(overflow,[],String(width)+'px — horizontal overflow in '+overflow)
        }
        await page.setViewportSize({width:1680,height:1000})
        await page.goto(url('Кинетра')+'#eskd')
        const frame=page.frameLocator('#eskd iframe')
        await frame.locator('#sheet').waitFor({state:'visible'})
        await frame.locator('#sheet').evaluate(()=>document.fonts.ready)
        await frame.locator('footer [data-cmd=modelView]').click()
        await page.locator('main.model.current').waitFor({state:'visible'})
        await page.goto(url('Кинетра')+'#eskd')
        await frame.locator('footer [data-cmd=plus]').click()
        assert.equal(await frame.locator('footer [data-cmd=zoom]').textContent(),'120%')
        assert.deepEqual(errors,[])
        console.log('Checks passed')
    }finally{await browser.close()}
})().catch(err=>{console.error(err);process.exit(1)})
