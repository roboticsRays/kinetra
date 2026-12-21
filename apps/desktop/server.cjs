const http=require('node:http');
const fs=require('node:fs');
const {build}=require('../../crates/cad-solidcraft/plate.cjs');
const page=fs.readFileSync(__dirname+'/plate.html');
let busy=false;
const server=http.createServer(async(req,res)=>{
 const host='127.0.0.1:'+server.address().port;
 const send=(status,data,type='text/plain')=>{
  res.writeHead(status,{'Content-Type':type+'; charset=utf-8','Cache-Control':'no-store','X-Frame-Options':'DENY'});
  res.end(data);
 };
 if(req.headers.host!==host)return send(403,'Host');
 if(req.method==='GET' && req.url==='/')return send(200,page,'text/html');
 if(req.method==='GET' && ['/kinetra-logo.png','/kinetra-icon.png'].includes(req.url))
  return send(200,fs.readFileSync(__dirname+'/../../assets/ui'+req.url),'image/png');
 if(req.method!=='POST'||req.url!=='/plate'||req.headers.origin!=='http://'+host||
   req.headers['content-type']!=='application/json')return send(403,'Forbidden');
 if(busy)return send(409,'Дождитесь окончания расчёта');
 busy=true;
 try{
  let data='';
  for await(const part of req){data+=part;if(data.length>2048)return send(413,'Размер запроса превышен')}
  const {model,body,files}=await build(JSON.parse(data));
  send(200,JSON.stringify({volume:body.volume_mm3,distance:model.axisDistance,
    files:Object.fromEntries(Object.entries(files).map(([k,v])=>[k,v.toString('base64')]))}),'application/json');
 }catch(e){
   console.error(e.message);
   send(400,e.code==='ENOENT'?'Не найден solidcraft-cli':e.cmd?'Ошибка построения. Подробности в консоли':e.message);
 }finally{busy=false}
});
server.listen(38631,'127.0.0.1',()=>console.log('Кинетра http://127.0.0.1:38631/'));
