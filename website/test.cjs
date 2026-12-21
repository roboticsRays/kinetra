// Local integration test. Only serves the static build over loopback.
const { chromium } = require('playwright');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const http = require('node:http');
const path = require('node:path');
const crypto = require('node:crypto');
const { pathToFileURL } = require('node:url');
const root = path.join(__dirname, '../output/Kinetra-site');
const preview = path.join(__dirname, '../tmp/website-review');
fs.mkdirSync(preview, {recursive:true});
const types = {'.png':'image/png','.webp':'image/webp','.svg':'image/svg+xml','.html':'text/html; charset=utf-8','.css':'text/css','.js':'text/javascript','.zip':'application/zip','.pdf':'application/pdf'};
const server = http.createServer((req,res)=>{
  const name = req.url === '/cad/' ? 'index.html' : req.url.slice(5);
  if (!req.url.startsWith('/cad/') || !fs.readdirSync(root).includes(name)) {
    res.writeHead(404);res.end();return;
  }
  const file=path.join(root,name);
  res.writeHead(200,{'Content-Type':types[path.extname(name)]||'application/octet-stream','Content-Length':fs.statSync(file).size});
  fs.createReadStream(file).pipe(res);
});
async function run(){
  await new Promise(resolve=>server.listen(0,'127.0.0.1',resolve));
  const base='http://127.0.0.1:'+server.address().port+'/cad/';
  const browser=await chromium.launch({channel:'msedge',headless:true});
  try {
    const page=await browser.newPage({reducedMotion:'reduce'});
    const errors=[];
    page.on('pageerror',e=>errors.push(String(e)));
    page.on('requestfailed',r=>errors.push(r.url()));
    page.on('response',r=>{if(r.status()>=400)errors.push([r.status(),r.url()])});
    async function shot(name,fullPage=false){
      await page.screenshot({path:path.join(preview,name+'.png'),fullPage,animations:'disabled'});
    }
    await page.goto(pathToFileURL(path.join(root,'index.html')).href);
    await page.setViewportSize({width:1440,height:960});
    await page.evaluate(()=>Promise.all(Array.from(document.images).filter(x=>x.getAttribute('src')).map(x=>{x.loading='eager';return x.decode()})));
    await shot('desktop');
    await shot('full',true);
    await page.getByText('В сборе',{exact:true}).click();
    assert.equal(await page.locator('.assembly.joined').count(),1);
    await shot('joined');
    await page.getByText('Разнесённый',{exact:true}).click();
    await page.goto(base);
    for(const width of [320,360,375,390,425,600,760,768,820,960,1024,1180,1366,1920]){
      await page.setViewportSize({width,height:width<600?850:900});
      const wide=await page.evaluate(()=>Array.from(document.querySelectorAll('body,header,section,.actions,.meta,.header-inner,.download-row,.tabs,.viewer figcaption')).filter(el=>el.scrollWidth>el.clientWidth+1).map(el=>[el.className,el.scrollWidth,el.clientWidth]));
      assert.deepEqual(wide,[],'Horizontal overflow at '+width+' '+JSON.stringify(wide));
      const titleLines = await page.locator('h1').evaluate(el=>Math.round(el.clientHeight / parseFloat(getComputedStyle(el).lineHeight)));
      assert.equal(titleLines,2,'Unexpected heading wrap at '+width);
      if([320,390,768,1024,1366].includes(width))await shot('width-'+width);
    }
    await page.setViewportSize({width:390,height:850});
    await page.locator('.menu').click();
    await page.locator('nav [href="#example"]').click();
    assert.equal(await page.locator('nav').isVisible(),false);
    await page.locator('.foot a[href="#top"]').first().click();
    await shot('phone-full',true);
    for(const width of [390,1280]){
      await page.setViewportSize({width,height:900});
      for(const id of ['model','sketch','drawing','arduino']){
        await page.locator('#'+id).click();
        await page.locator('#shot').evaluate(el=>el.decode());
        assert.equal(await page.locator('#shot').getAttribute('src'),id+'.png');
        await page.locator('.screen').click();
        await page.locator('dialog[open] img').evaluate(el=>el.decode());
        await page.locator('dialog img').click();
        await page.keyboard.press('Escape');
        assert.equal(await page.locator('dialog[open]').count(),0);
      }
      await page.locator('#arduino').press('ArrowRight');
      assert.equal(await page.locator('[aria-selected=true]').getAttribute('id'),'model');
      await page.locator('summary').click();
    }
    const links=await page.locator('a').evaluateAll(nodes=>[...new Set(nodes.map(n=>n.getAttribute('href')))]);
    for(const link of links){
      if(link.startsWith('#'))assert.equal(await page.locator(link).count(),1,link);
      else assert.ok(fs.statSync(path.join(root,link)).size>0);
    }
    const [sha,file]=fs.readFileSync(path.join(root,'SHA256SUMS.txt'),'utf8').trim().split('  ');
    const [download]=await Promise.all([page.waitForEvent('download'),page.locator('header a[download]').click()]);
    assert.equal(download.suggestedFilename(),file);
    const hash=crypto.createHash('sha256');
    for await(const buf of await download.createReadStream())hash.update(buf);
    assert.equal(hash.digest('hex'),sha);
    await download.delete();
    assert.deepEqual(errors.filter(x=>!String(x).endsWith('.zip')),[]);
    console.log("Passed file, HTTP, layout, controls, links and download checks",sha);
  } finally {await browser.close()}
}
run().catch(e=>{console.error(e);process.exitCode=1}).finally(()=>server.close());
