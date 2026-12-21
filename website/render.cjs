// Orthographic projection of the circular profiles in the included project.
// Only needed to refresh the three transparent layers if the model changes.
const fs = require('node:fs');
const path = require('node:path');
const sharp = require('sharp');
const model = JSON.parse(fs.readFileSync(path.join(__dirname, '../examples/flange.sldrcad')));
const s = 0.46, c = Math.sqrt(1 - s * s);
const scale = 3.64;
const clamp = x => Math.min(1, Math.max(0, x));
const glow = (x, mean, width) => Math.exp(-(((x - mean) / width) ** 2));
const line = (x, mean, width, fade) =>
  clamp((width - Math.abs(x - mean)) / fade + 0.5);
const tau = Math.PI * 2;
const rotation = .246;
function texture(x, y, z) {
  const a = Math.sin(x * 932.27 + y * 1538.76 + z * 173.516) * 15731.74;
  return a - Math.floor(a) - .5;
}
function color(k, blue, warm = 0) {
  if (blue) return [8 + 19*k + 130*Math.max(0, k-0.8), 32+88*k+56*Math.max(0,k-.75), 91+167*k];
  return [12+231*k+warm, 22+227*k, 39+217*k-warm];
}
function metal(t) {
  return .37 + .15*Math.sin(t*5-.4) + .43*glow(t,-.85,.27)
    + .56*glow(t,.39,.35) + .16*line(t,.31,.14,.08)
    + .24*glow(t,1.39,.14) + .26*glow(t,-1.47,.12)
    - .275*glow(t,-.36,.2) - .22*glow(t,1.08,.24);
}
async function render(profile, idx) {
  const blue = idx === 1;
  const h = profile.depth;
  const rings = profile.book.ops.map(([, {center:[x,y],diameter}]) => ({
    x:x*Math.cos(rotation)-y*Math.sin(rotation), y:x*Math.sin(rotation)+y*Math.cos(rotation), r:diameter/2
  }));
  const r = rings[0].r;
  const holes = rings.slice(1);
  function ray(x,v) {
    if (Math.abs(x)>r) return;
    let y = (v+c*h)/s;
    const d = Math.hypot(x,y);
    let at = r-d, hole = null, edge = false;
    if (at>=0) {
      for (const ring of holes) {
        const f = Math.hypot(x-ring.x, y-ring.y) - ring.r;
        if (f < 0) {hole=ring;break}
        if (f < at) {at=f;edge=true}
      }
      if (!hole) {
        const t = Math.atan2(y,x);
        const grain = .015*Math.sin(d*28.74)+.011*Math.sin(d*11.01)+.047*texture(x,y,h);
        let k = .74 - .075*y/r - .145*x/r + .085*Math.cos(2*t+.45) + .067*Math.sin(t*4+.9)
            + .105*glow((x-y*.7)/r,.3,.28) + grain;
        if (blue) k += .04;
        if (at < .48) k += (edge?.19:.36) * (1-.7*Math.sin(t)) * glow(at,.215,.176);
        if (at < .12) k *= .76;
        if (at < .9) k -= .083*glow(at,.53,.15);
        return color(k,blue,3*Math.sin(t*2));
      }
    }
    const ring = hole || rings[0];
    const u = (x-ring.x)/ring.r;
    const t = Math.asin(Math.max(-1,Math.min(1,u)));
    y = ring.y + (hole?-1:1)*ring.r*Math.cos(t);
    const z = (s*y - v)/c;
    if (z<0 || z>h) return;
    const grain = .016*Math.sin(z*30)+.008*Math.sin(z*11.74)+.035*texture(x,y,z);
    let k = metal(t)+grain;
    if (hole) {
      k = (.135+.5*metal(-t-.27)+.14*Math.sin(5*t))* (.46+.57*z/h) + grain;
      k -= .073*glow(t,.4,.42);
      if (ring.r<10) k *= .6;
    } else {
      k *= .94+.08*z/h;
      k += .06*glow(t,-1,.12);
    }
    k += .29*glow(h-z,.15,.13)-.085*glow(h-z,.49,.21);
    k += .29*glow(z,.42,.14)-.22*glow(z,.03,.19);
    return color(k,blue,-4);
  }
  const hw = Math.ceil(r*scale)+1, top = Math.ceil((r*s+h*c)*scale)+1;
  const bottom = Math.ceil(r*s*scale)+1;
  const factor=3, width=2*hw*factor, height=(top+bottom)*factor;
  const pixels=Buffer.alloc(width*height*4);
  for(let i=0, p=0;i<height;i++) for(let j=0;j<width;j++,p+=4) {
    let a=0, red=0, green=0, blue=0;
    for(const dy of [.25,.75]) for(const dx of [.25,.75]) {
      const col=ray(((j+dx)/factor-hw)/scale, ((i+dy)/factor-top)/scale);
      if(col) {a++;red+=col[0];green+=col[1];blue+=col[2]}
    }
    if(!a)continue;
    pixels[p]=Math.round(255*clamp(red/(255*a)));
    pixels[p+1]=Math.round(255*clamp(green/(255*a)));
    pixels[p+2]=Math.round(255*clamp(blue/(255*a)));
    pixels[p+3]=Math.round(255*a/4);
  }
  const name=['base','collar','hub'][idx];
  console.log(name,{hw,top,bottom,width:2*hw,height:top+bottom,depth:h*scale*c});
  await sharp(pixels,{raw:{width,height,channels:4}}).webp({quality:94,alphaQuality:100})
    .toFile(path.join(__dirname,name+'.webp'));
}
Promise.all(model.profiles.map(render)).catch(e=>{console.error(e);process.exitCode=1});
