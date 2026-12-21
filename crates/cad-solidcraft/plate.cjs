const {execFile}=require('node:child_process');
const execute=require('node:util').promisify(execFile);
const fs=require('node:fs/promises');
const path=require('node:path');
const os=require('node:os');

function geometry({width:w,height:h,thickness:t,diameter:d,inset:a}){
  if(![w,h,t,d,a].every(x=>Number.isFinite(x)&&x>=0.1&&x<=2000))
    throw Error('Размеры должны быть от 0,1 до 2000 мм');
  if(w<=2*a+d || h<=d || a<=d/2)
    throw Error('Отверстия должны быть разделены и находиться внутри пластины');
  const centers=[[a,h/2],[w-a,h/2]];
  const commands=[];
  const add=(command,params={})=>commands.push({command,params});
  add('sketch.create',{plane:'XY',name:'Plate'});
  add('sketch.line',{points:[[0,0],[w,0],[w,h],[0,h]],closed:true});
  for(const center of centers) add('sketch.circle.center',{center,diameter:d});
  add('sketch.finish');
  add('solid.extrude',{distance:t,body_name:'Panel'});
  return {commands,centers,axisDistance:w-2*a,volume:(w*h-Math.PI*d*d/2)*t};
}

async function build(params){
  const model=geometry(params);
  const dir=await fs.mkdtemp(path.join(os.tmpdir(),'solidar-'));
  try{
    await fs.writeFile(path.join(dir,'input.json'),JSON.stringify({commands:model.commands}));
    const {stdout}=await execute(process.env.SOLIDCRAFT_CLI||'solidcraft-cli',
      ['run','input.json','--param-check','strict','--out','panel.step','--out','panel.stl','--save','panel.sc'],
      {cwd:dir,windowsHide:true,timeout:30000});
    const bodies=JSON.parse(stdout).bodies;
    const body=bodies[0];
    if(bodies.length!==1 || !body.closed || body.face_types.cylinder!==2 ||
       !Number.isFinite(body.volume_mm3) || Math.abs(body.volume_mm3-model.volume)>0.001)
      throw Error('Геометрия не прошла проверку объёма или топологии');
    const files={};
    for(const ext of ['step','stl','sc']) files[ext]=await fs.readFile(path.join(dir,'panel.'+ext));
    return {model,body,files};
  }finally{await fs.rm(dir,{recursive:true,force:true})}
}
module.exports={build,geometry};


