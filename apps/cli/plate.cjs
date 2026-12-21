const {build}=require('../../crates/cad-solidcraft/plate.cjs');
const fs=require('node:fs/promises');
const path=require('node:path');
async function run(){
 const width=Number(process.argv[2]||80);
 const p={width,height:50,thickness:4,diameter:6,inset:10};
 const {model,body,files}=await build(p);
 const dir=path.resolve('output','plate-'+width);
 await fs.mkdir(dir,{recursive:true});
 for(const [ext,data] of Object.entries(files)) await fs.writeFile(path.join(dir,'panel.'+ext),data);
 const report={params:p,centers:model.centers,axisDistance:model.axisDistance,body};
 await fs.writeFile(path.join(dir,'report.json'),JSON.stringify(report,null,2));
 console.log({dir,volume:body.volume_mm3,axisDistance:model.axisDistance});
}
run().catch(e=>{console.error(e.message);process.exitCode=1});
