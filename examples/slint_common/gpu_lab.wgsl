// Prism 3D: original analytic signed-distance scenes. One GPU invocation per pixel.
// All geometry, lighting, fog and the secondary reflection are evaluated in 3D.
struct Params { values: vec4<f32> };
@group(0) @binding(0) var<uniform> cfg: Params;
@group(0) @binding(1) var out_tex: texture_storage_2d<rgba8unorm,write>;

fn rotate2(v:vec2<f32>, a:f32)->vec2<f32> {
    let c=cos(a);let s=sin(a);return vec2<f32>(c*v.x-s*v.y,s*v.x+c*v.y);
}
fn box_sdf(p:vec3<f32>,b:vec3<f32>)->f32 {
    let q=abs(p)-b;return length(max(q,vec3<f32>(0.0)))+min(max(q.x,max(q.y,q.z)),0.0);
}
fn torus(p:vec3<f32>,r:f32,w:f32)->f32 {
    return length(vec2<f32>(length(p.xz)-r,p.y))-w;
}
fn pick(a:vec2<f32>,b:vec2<f32>)->vec2<f32> {return select(b,a,a.x<b.x);}
fn heightfield(p:vec2<f32>, t:f32)->f32 {
    return 0.38*sin(p.x*0.68+t*0.45)*cos(p.y*0.71-t*0.25)
      +0.26*sin(p.x*1.41+p.y*0.91+t*0.9)+0.15*sin(p.y*2.7-p.x*1.8);
}
fn map(p:vec3<f32>)->vec2<f32> {
    let t=cfg.values.x;let scene=i32(cfg.values.y);
    if scene==0 {
        var q=p-vec3<f32>(0.0,1.05,0.0);
        let xz=rotate2(q.xz,t*0.41);q=vec3<f32>(xz.x,q.y,xz.y);
        let xy=rotate2(q.xy,0.8+t*0.25);
        var hit=vec2<f32>(torus(vec3<f32>(xy.x,xy.y,q.z),0.94,0.135),2.0);
        let yz=rotate2(q.yz,-0.65-t*0.19);
        hit=pick(hit,vec2<f32>(torus(vec3<f32>(q.x,yz.x,yz.y),0.71,0.105),3.0));
        hit=pick(hit,vec2<f32>(length(q)-0.44,4.0));
        for(var i=0;i<5;i=i+1) {
            let a=f32(i)*1.256637+t*0.75;
            let sp=vec3<f32>(cos(a)*1.37,0.9+0.38*sin(a*2.0),sin(a)*1.37);
            hit=pick(hit,vec2<f32>(length(p-sp)-0.10,5.0));
        }
        return pick(hit,vec2<f32>(p.y+0.35,1.0));
    }
    if scene==1 {
        let h=heightfield(p.xz,t);
        let land=vec2<f32>((p.y-h)*0.43,6.0);
        let orb=vec3<f32>(sin(t*0.3)*2.0,1.25,2.0+cos(t*0.3)*2.0);
        return pick(land,vec2<f32>(length(p-orb)-0.23,5.0));
    }
    let grid=p.xz-vec2<f32>(3.0)*floor(p.xz/3.0+vec2<f32>(0.5));
    let cell=floor(p.xz/3.0+vec2<f32>(0.5));
    let h=1.1+0.9*(sin(dot(cell,vec2<f32>(2.37,4.29)))*0.5+0.5);
    let tower=vec3<f32>(grid.x,p.y-h,grid.y);
    var hit=vec2<f32>(box_sdf(tower,vec3<f32>(0.49,h,0.49))-0.07,7.0);
    hit=pick(hit,vec2<f32>(torus(vec3<f32>(tower.x,p.y-2.0-h*0.4,tower.z),0.75,0.035),5.0));
    return pick(hit,vec2<f32>(p.y+0.04,1.0));
}
fn trace(ro:vec3<f32>,rd:vec3<f32>,steps:i32,far:f32)->vec2<f32> {
    var travel=0.0;
    for(var i=0;i<112;i=i+1) {
        if i>=steps || travel>far {break;}
        let m=map(ro+rd*travel);
        if m.x<0.0014*max(1.0,travel*0.45) {return vec2<f32>(travel,m.y);}
        travel=travel+max(m.x*0.82,0.001);
    }
    return vec2<f32>(far,0.0);
}
fn normal(p:vec3<f32>)->vec3<f32> {
    let e=0.003;
    return normalize(vec3<f32>(map(p+vec3<f32>(e,0.0,0.0)).x-map(p-vec3<f32>(e,0.0,0.0)).x,
        map(p+vec3<f32>(0.0,e,0.0)).x-map(p-vec3<f32>(0.0,e,0.0)).x,
        map(p+vec3<f32>(0.0,0.0,e)).x-map(p-vec3<f32>(0.0,0.0,e)).x));
}
fn shadow(p:vec3<f32>, l:vec3<f32>, count:i32)->f32 {
    var shade=1.0;var d=0.04;
    for(var i=0;i<24;i=i+1) {
        if i>=count || d>8.0 {break;}
        let h=map(p+l*d).x;
        if h<0.001 {return 0.08;}
        shade=min(shade,11.0*h/d);d=d+clamp(h,0.04,0.7);
    }
    return clamp(shade,0.08,1.0);
}
fn ambient(p:vec3<f32>,n:vec3<f32>)->f32 {
    var oc=0.0;
    for(var i=1;i<=4;i=i+1) {
        let d=0.08*f32(i);oc=oc+max(0.0,d-map(p+n*d).x)/(f32(i)*1.3);
    }
    return clamp(1.0-oc*1.8,0.25,1.0);
}
fn line(v:f32,w:f32)->f32 {return 1.0-smoothstep(w,w*2.2,abs(fract(v+0.5)-0.5));}
fn material(p:vec3<f32>,id:f32)->vec3<f32> {
    if id==1.0 {
        let g=max(line(p.x,0.018),line(p.z,0.018));
        return vec3<f32>(0.035,0.055,0.08)+g*vec3<f32>(0.02,0.35,0.50);
    }
    if id==2.0 {return vec3<f32>(0.04,0.68,0.84);}
    if id==3.0 {return vec3<f32>(0.95,0.22,0.08);}
    if id==4.0 {return vec3<f32>(0.38,0.54,0.95);}
    if id==5.0 {return vec3<f32>(1.0,0.38,0.10);}
    if id==6.0 {
        let g=max(line(p.x*1.2,0.035),line(p.z*1.2,0.035));
        let c=mix(vec3<f32>(0.04,0.12,0.38),vec3<f32>(0.95,0.08,0.46),clamp((p.y+0.8)*0.8,0.0,1.0));
        return c*(0.5+g*1.8);
    }
    let g=line(p.y*4.5,0.055)*line(p.x*5.0+p.z*5.0,0.14);
    return vec3<f32>(0.05,0.10,0.18)+g*vec3<f32>(0.5,0.95,1.0);
}
fn sky(rd:vec3<f32>)->vec3<f32> {
    let a=pow(max(0.0,1.0-abs(rd.y)),5.0);
    return vec3<f32>(0.008,0.016,0.055)+a*vec3<f32>(0.11,0.035,0.15);
}
@compute @workgroup_size(8,8,1)
fn main(@builtin(global_invocation_id) gid:vec3<u32>) {
    let dims=textureDimensions(out_tex);
    if gid.x>=dims.x || gid.y>=dims.y {return;}
    let uv=(vec2<f32>(gid.xy)+vec2<f32>(0.5)-0.5*vec2<f32>(dims))/f32(dims.y);
    let t=cfg.values.x;let scene=i32(cfg.values.y);let quality=i32(cfg.values.w);
    var eye=vec3<f32>(4.5*cos(t*0.18),2.1+0.35*sin(t*0.35),4.5*sin(t*0.18));
    var look=vec3<f32>(0.0,0.8,0.0);
    if scene==1 {eye=vec3<f32>(3.2*cos(t*0.12),2.6,-4.5+t*0.22);look=vec3<f32>(0.0,0.1,eye.z+4.0);}
    if scene==2 {eye=vec3<f32>(1.5+0.3*sin(t*0.2),2.35,t*0.55);look=eye+vec3<f32>(0.12,-0.18,3.0);}
    let forward=normalize(look-eye);
    let right=normalize(cross(forward,vec3<f32>(0.0,1.0,0.0)));
    let up=cross(right,forward);
    let ray=normalize(forward*1.28+right*uv.x-up*uv.y);
    let hit=trace(eye,ray,i32(cfg.values.z),32.0);
    var color=sky(ray);
    if hit.y>0.0 {
        let p=eye+ray*hit.x;let n=normal(p);
        let light=normalize(vec3<f32>(-0.8,1.3,-0.45));
        let diff=max(0.0,dot(n,light));
        let spec=pow(max(0.0,dot(reflect(-light,n),-ray)),38.0);
        let sh=shadow(p+n*0.015,light,select(12,24,quality==2));
        let ao=ambient(p,n);
        let base=material(p,hit.y);
        color=base*(0.20+0.83*diff*sh)*ao+spec*sh*vec3<f32>(0.9,0.95,1.0);
        if hit.y==5.0 {color=color+base*1.5;}
        let rim=pow(1.0-max(0.0,dot(-ray,n)),3.0);
        color=color+rim*vec3<f32>(0.10,0.32,0.55);
        if quality==2 && (hit.y==1.0 || hit.y==2.0 || hit.y==3.0 || hit.y==4.0) {
            let rr=reflect(ray,n);
            let reflected=trace(p+n*0.025,rr,28,10.0);
            var rc=sky(rr);
            if reflected.y>0.0 {rc=material(p+n*0.025+rr*reflected.x,reflected.y)*0.48;}
            color=mix(color,rc,0.16+rim*0.20);
        }
        let fog=1.0-exp(-hit.x*0.039);
        color=mix(color,sky(ray),fog);
    }
    let vignette=clamp(1.0-dot(uv,uv)*0.32,0.4,1.0);
    color=pow(max(vec3<f32>(0.0),color*vignette)/(vec3<f32>(1.0)+max(vec3<f32>(0.0),color*vignette)),vec3<f32>(0.4545));
    textureStore(out_tex,vec2<i32>(gid.xy),vec4<f32>(color,1.0));
}
