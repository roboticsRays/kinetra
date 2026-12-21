const test=require('node:test');
const assert=require('node:assert/strict');
const {build,geometry}=require('../crates/cad-solidcraft/plate.cjs');
const fixture=require('./fixtures/plate.json');
for(const c of fixture.cases){
 test('Ширина '+c.width,async()=>{
  const {body,model,files}=await build({...fixture,width:c.width});
  assert.ok(Math.abs(body.volume_mm3-c.volume)<fixture.volumeTolerance);
  assert.equal(model.axisDistance,c.axisDistance);
  assert.deepEqual(model.centers,[[10,25],[c.width-10,25]]);
  assert.equal(files.stl.length,84+50*files.stl.readUInt32LE(80));
  assert.match(files.step.toString(),/ISO-10303-21/);
  assert.ok(files.sc.length>0);
 });
}
test('Недопустимые параметры',()=>{
 for(const patch of [{width:24},{width:26},{height:6},{diameter:20},{inset:0},{thickness:NaN},{width:'100'}])
  assert.throws(()=>geometry({...fixture,width:80,...patch}));
});
