// The same viewport convention as view::Projection, including the perspective
// divisor, positive depth towards the viewer and Y down in pixel coordinates.
struct Camera {
    x: vec4f,
    y: vec4f,
    z: vec4f,
    center: vec4f, // xyz, inverse eye distance
    screen: vec4f, // origin in pixels, 2 / viewport
    units: vec4f,  // scale, depth range in model units, AO radius, edge flag
    shadow: vec4f, // ellipse radii, ground Z relative to center, enabled
}
@group(0) @binding(0) var<uniform> cam: Camera;

struct Input {
    @location(0) point: vec3f,
    @location(1) normal: vec3f,
    @location(2) face: vec2u,
    @location(3) a: vec4f,
    @location(4) b: vec4f,
    @location(5) c: vec4f,
    // component ID with flags, base color, highlighted face, material present
    @location(6) style: vec4u,
}
struct Vertex {
    @builtin(position) position: vec4f,
    @location(0) @interpolate(linear) light: f32,
    @location(1) @interpolate(flat) style: vec4u,
    @location(2) @interpolate(flat) face: vec2u,
}
const NO_EDGES = 0x80000000u;
const SELECTED_COLOR = 0x40000000u;
const LINE = 0x20000000u;

@vertex fn model(v: Input) -> Vertex {
    let pose = mat3x3f(v.a.xyz, v.b.xyz, v.c.xyz);
    let view = mat3x3f(cam.x.xyz,cam.y.xyz,cam.z.xyz);
    let p = view * (pose * v.point + (vec3f(v.a.w,v.b.w,v.c.w) - cam.center.xyz));
    let w = max(1.0 - p.z * cam.center.w, 0.01);
    let xy = (cam.screen.xy * w + p.xy * cam.units.x) * cam.screen.zw - vec2f(w);
    var out: Vertex;
    out.position = vec4f(xy.x,-xy.y,0.5*w + p.z/cam.units.y,w);
    if v.face.x == 0xffffffffu {
        out.position.z += 1.5*w/(cam.units.x*cam.units.y);
    }
    let n = view * (pose * v.normal);
    let diffuse = max(dot(n,vec3f(-0.36,-0.64,0.69)),0.0);
    let sheen = pow(max(dot(n,vec3f(-0.5,0.41,0.76)),0.0),24.0);
    out.light = min(0.50 + 0.53*diffuse + 0.36*sheen,1.14);
    out.style = v.style;
    out.face = v.face;
    return out;
}

struct Pixel {
    @location(0) color: vec4f,
    @location(1) id: vec2u,
}
@fragment fn surface(v:Vertex) -> Pixel {
    let paint = select(v.style.y, v.face.y, v.face.y != 0u);
    var rgb = unpack4x8unorm(paint).xyz * v.light;
    if v.style.z == v.face.x {
        rgb = select(vec3f(55,134,250)/255.0, rgb*0.72+vec3f(16,38,70)/255.0,
                     v.style.w != 0u || v.face.y != 0u);
    }
    return Pixel(vec4f(rgb,1.0), vec2u(v.style.x,v.face.x));
}

@fragment fn edge(v:Vertex) -> Pixel {
    let rgb = select(vec3f(25,65,99), vec3f(0,104,235), (v.style.x & SELECTED_COLOR)!=0u);
    return Pixel(vec4f(rgb/255.0,1.0), vec2u(v.style.x | LINE,0u));
}

// Draw a single full-screen triangle. Never read a framebuffer back to the CPU.
@vertex fn fullscreen(@builtin(vertex_index) n:u32) -> @builtin(position) vec4f {
    return vec4f(f32((n<<1u)&2u)*2.0-1.0,f32(n&2u)*2.0-1.0,0.0,1.0);
}
@group(0) @binding(1) var color_map: texture_2d<f32>;
@group(0) @binding(2) var id_map: texture_2d<u32>;
@group(0) @binding(3) var z_map: texture_depth_2d;

fn ground(pixel:vec2f) -> vec4f {
    if cam.shadow.w == 0.0 {return vec4f(0.0);}
    let inverse = transpose(mat3x3f(cam.x.xyz,cam.y.xyz,cam.z.xyz));
    let offset = inverse * vec3f((pixel-cam.screen.xy)/cam.units.x,0.0);
    let direction = inverse[2] - offset * cam.center.w;
    if abs(direction.z)<0.00001 {return vec4f(0.0);}
    let t = (cam.shadow.z-offset.z)/direction.z;
    let q = (offset.xy + t*direction.xy)/cam.shadow.xy;
    let weight = max(1.0-dot(q,q),0.0);
    return vec4f(vec3f(35,51,68)/255.0,1.0)*(72.0/255.0*weight*weight);
}

@fragment fn finish(@builtin(position) pos: vec4f) -> @location(0) vec4f {
    let xy = vec2i(pos.xy);
    let id = textureLoad(id_map,xy,0).xy;
    if id.x == 0u {return ground(pos.xy);}
    var rgb = textureLoad(color_map,xy,0).xyz;
    if (id.x & LINE) != 0u {return vec4f(rgb,1.0);}
    let depth = textureLoad(z_map,xy,0);
    let unit = 1.0/(cam.units.x*cam.units.y);
    let dims = vec2i(textureDimensions(z_map));
    let border = min(xy,dims-xy-1);
    var dirs = array<vec2i,8>(vec2i(1,0),vec2i(-1,0),vec2i(0,1),vec2i(0,-1),
                               vec2i(1,1),vec2i(-1,1),vec2i(1,-1),vec2i(-1,-1));
    if cam.units.w != 0.0 && (id.x & NO_EDGES)==0u && all(border>=vec2i(1)) {
        for(var i=0;i<4;i++) {
            let at = xy + dirs[i];
            let other = textureLoad(id_map,at,0).xy;
            if other.x==0u || (any(other!=id) && depth-textureLoad(z_map,at,0)>3.0*unit) {
                rgb = select(vec3f(59,85,121),vec3f(0,104,235),(id.x & SELECTED_COLOR)!=0u)/255.0;
                break;
            }
        }
    }
    let radius = i32(cam.units.z);
    if radius>0 && all(border>=vec2i(radius)) {
        var blocked = 0.0;
        for(var i=0;i<8;i++) {
            let at = xy + dirs[i]*radius;
            if textureLoad(z_map,at,0)-depth>cam.units.z*0.9*unit && any(textureLoad(id_map,at,0).xy!=id) {
                blocked += 0.044;
            }
        }
        rgb *= 1.0-blocked;
    }
    return vec4f(rgb,1.0);
}
