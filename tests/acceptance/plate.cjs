const {chromium}=require('playwright');
const assert=require('node:assert/strict');
(async()=>{
 const browser=await chromium.launch({channel:'msedge'});
 try{
 const page=await browser.newPage({viewport:{width:1080,height:700}});
 page.setDefaultTimeout(7500);
 await page.goto('http://127.0.0.1:38631/');
 const wait=text=>page.getByText(text,{exact:true}).waitFor();
 await wait('60 мм');
 await page.screenshot({path:'output/preview.png'});
 await page.fill('input[name=width]','100');
 await page.click('#apply');await wait('80 мм');
 await page.click('#undo');await wait('60 мм');
 await page.click('#redo');await wait('80 мм');
 await page.fill('input[name=width]','24');
 await page.click('#apply');await page.locator('.error').waitFor();
 assert.equal(await page.textContent('#distance'),'80 мм');
 assert.equal(await page.locator('a[download]').count(),3);
 console.log('OK');
 }finally{await browser.close()}
})()
