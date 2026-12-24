const fs=require('node:fs')
module.exports=async(browser,dir)=>{
    const preview=await browser.newPage({viewport:{width:1788,height:2350},deviceScaleFactor:1})
    const frames=[
        ['home','Главное меню'],['sketch','Скетчер'],
        ['model','3D-вид'],['extrude','Выдавливание'],
        ['code','Программирование'],['circuit','Схема Arduino'],
        ['sim','Симуляция'],['eskd','Чертёж ЕСКД']
    ]
    const images=frames.map(([id,label],i)=>'<section><h2><span>0'+(i+1)+'</span>'+label+'</h2><img src="data:image/png;base64,'+fs.readFileSync(dir+'/dark-'+id+'.png','base64')+'"></section>').join('')
    await preview.setContent(`<!doctype html><meta charset="utf-8"><style>
    *{box-sizing:border-box}body{margin:0;background:#0b0f16;display:grid;grid-template-columns:repeat(2,840px);gap:28px 32px;padding:34px 38px 40px}
    h2{color:#e6eeff;display:flex;align-items:center;font:550 23px/32px 'Segoe UI';margin:0 0 16px}
    h2 span{color:#79b4ff;font:500 19px/21px Consolas;padding-right:15px;margin-right:15px;border-right:1px solid #3c4658}
    img{display:block;width:840px;height:500px;outline:1px solid #2f3c50;border-radius:6px;box-shadow:0 7px 17px #03070b44}
    </style>`+images)
    await preview.evaluate(()=>Promise.all([...document.images].map(image=>image.decode())))
    await preview.screenshot({path:dir+'/dark-overview.png',fullPage:true})
    await preview.close()
}
