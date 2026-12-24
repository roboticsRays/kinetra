// Local integration test. Only serves the static build over loopback.
const { chromium } = require('playwright');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const http = require('node:http');
const path = require('node:path');
const crypto = require('node:crypto');
const { pathToFileURL } = require('node:url');
const version = fs.readFileSync(path.join(__dirname, '../apps/desktop/Cargo.toml'), 'utf8').match(/^version\s*=\s*"([^"]+)"/m)[1];
const root = path.join(__dirname, '../output/Kinetra-site-' + version);
const preview = path.join(__dirname, '../tmp/website-review-' + version);
fs.mkdirSync(preview, {recursive:true});
const types = {'.png':'image/png','.webp':'image/webp','.svg':'image/svg+xml','.html':'text/html; charset=utf-8','.css':'text/css','.js':'text/javascript','.txt':'text/plain; charset=utf-8','.pdf':'application/pdf'};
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
    for(const width of [320,360,375,390,425,600,760,761,768,820,940,960,1024,1050,1051,1151,1180,1201,1366,1401,1440,1920]){
      await page.setViewportSize({width,height:width<600?850:900});
      const wide=await page.evaluate(()=>Array.from(document.querySelectorAll('body,header,section,.actions,.meta,.header-inner,.download-row,.tabs,.viewer figcaption,.quick-list,.quick,.distros,.distro,.command,.command code,.distro .btn')).filter(el=>el.scrollWidth>el.clientWidth+1).map(el=>[el.className,el.scrollWidth,el.clientWidth]));
      assert.deepEqual(wide,[],'Horizontal overflow at '+width+' '+JSON.stringify(wide));
      const heights=await page.locator('.quick').evaluateAll(nodes=>nodes.map(el=>el.offsetHeight));
      assert.equal(new Set(heights).size,1,'Uneven download buttons at '+width);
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
    const gallery = {
      model: ['hinge.png','model.png'],
      sketch: ['plate.png','sketch.png'],
      drawing: ['drawing.png','drawing-dark.png'],
      arduino: ['blink.png','arduino.png']
    };
    for (const width of [320,390,761,941,1280]) {
      await page.setViewportSize({width,height:900});
      for(const [id,files] of Object.entries(gallery)){
        await page.locator('#'+id).click();
        const choices = page.locator('#feature-file button');
        assert.equal(await choices.count(), files.length);
        for (const [i,file] of files.entries()) {
          if (i) await choices.nth(i).click();
          assert.equal(await choices.nth(i).getAttribute('aria-pressed'),'true');
          const img=page.locator('#shot');
          assert.equal(await img.getAttribute('src'),file);
          await img.evaluate(el=>el.decode());
          assert.ok(await img.evaluate(el=>el.naturalWidth>=1200 && Math.abs(el.clientHeight-el.clientWidth*el.naturalHeight/el.naturalWidth)<1));
          assert.ok(await page.locator('#showcase').evaluate(el=>el.scrollWidth<=el.clientWidth+1));
          if (id==='drawing' && [390,1280].includes(width)) {
            await page.locator('#features').screenshot({path:path.join(preview,width+'-'+file)});
          }
          if (![390,1280].includes(width)) continue;
          await page.locator('.screen').click();
          const full=page.locator('dialog[open] img');
          await full.evaluate(el=>el.decode());
          assert.equal(await full.evaluate(el=>el.src),await img.evaluate(el=>el.src));
          assert.equal(await full.getAttribute('alt'),await img.getAttribute('alt'));
          await full.click();
          assert.equal(await page.locator('dialog.zoom').count(),1);
          await page.keyboard.press('Escape');
          assert.equal(await page.locator('dialog[open]').count(),0);
        }
      }
      await page.locator('#arduino').press('ArrowRight');
      assert.equal(await page.locator('[aria-selected=true]').getAttribute('id'),'model');
      assert.equal(await page.locator('#shot').getAttribute('src'),'model.png');
      if (![390,1280].includes(width)) { await page.reload(); continue; }
      await page.locator('.quick-list a[href="#arch"]').click();
      assert.equal(new URL(page.url()).hash, '#arch');
      await page.locator('#arch details').first().locator('summary').click();
      await page.locator('#arch details').first().locator('summary').click();
      await page.locator('#start').scrollIntoViewIfNeeded();
      await page.locator('#start').screenshot({path:path.join(preview,'install-'+width+'.png')});
      await page.goto(base);
      await page.reload();
    }
    await page.goto(base+'#drawing');
    await page.reload();
    assert.equal(await page.locator('[aria-selected=true]').getAttribute('id'),'drawing');
    assert.equal(await page.locator('#shot').getAttribute('src'),'drawing.png');
    await page.goto(base);
    const links=await page.locator('a').evaluateAll(nodes=>[...new Set(nodes.map(n=>n.getAttribute('href')))]);
    for(const link of links){
      if(link.startsWith('#'))assert.equal(await page.locator(link).count(),1,link);
      else if(link.startsWith('https://'))assert.ok(link.startsWith('https://github.com/roboticsRays/kinetra'));
      else assert.ok(fs.statSync(path.join(root,link)).size>0);
    }
    assert.equal(await page.locator('.release span').innerText(),version);
    assert.equal(await page.locator('.distro').count(),3);
    const lines=fs.readFileSync(path.join(root,'SHA256SUMS.txt'),'utf8').trim().split(/\r?\n/);
    assert.equal(lines.length,3);
    const downloads=new Set();
    for(const [i,id] of ['win64','redos','arch'].entries()){
      const [sha,file]=lines[i].split('  ');
      assert.match(sha,/^[a-f0-9]{64}$/);
      const section=page.locator('#'+id);
      assert.equal(await section.locator('.btn').getAttribute('href'),file);
      assert.equal(await page.locator('.quick.'+id).getAttribute('href'),file);
      assert.equal(await section.locator('.hash').textContent(),sha);
      assert.equal(fs.readFileSync(path.join(root,file+'.sha256'),'ascii').trim(),lines[i]);
      assert.equal(await section.locator('a[href$=".sha256"]').first().getAttribute('href'),file+'.sha256');
      const commands=await section.locator('ol .command code').allTextContents();
      if(id==='win64'){
        assert.deepEqual(commands,['Get-FileHash .\\'+file]);
      }else{
        assert.deepEqual(commands,['sha256sum -c '+file+'.sha256',
          (id==='arch'?'sudo pacman -U ./':'sudo dnf install ./')+file,'kinetra']);
      }
      const [download]=await Promise.all([page.waitForEvent('download'),page.locator('.quick.'+id).click()]);
      assert.equal(download.suggestedFilename(),file);
      const hash=crypto.createHash('sha256');
      for await(const buf of await download.createReadStream())hash.update(buf);
      assert.equal(hash.digest('hex'),sha);
      downloads.add(base+file);
      await download.delete();
    }
    await page.evaluate(()=>{window.copied=[];Object.defineProperty(navigator,'clipboard',{value:{writeText:async text=>window.copied.push(text)}})});
    const commands=await page.locator('#arch ol .command code').allTextContents();
    for (const button of await page.locator('#arch ol .command button').all())await button.click();
    assert.deepEqual(await page.evaluate(()=>window.copied),commands);
    assert.deepEqual(errors.filter(x=>!downloads.has(x)),[]);
    console.log("Passed local HTTP, responsive layout, controls, copy, links and three verified downloads",version);
  } finally {await browser.close()}
}
run().catch(e=>{console.error(e);process.exitCode=1}).finally(()=>server.close());
