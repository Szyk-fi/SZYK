#version 330 core
in vec2 local;in vec2 plateUV;flat in float tint;flat in float contact;flat in float size;
out vec4 color;
uniform sampler2D pigment;
uniform float time;
float hash(vec2 p){return fract(sin(dot(p,vec2(127.1,311.7)))*43758.5453);}
float noise(vec2 p){vec2 i=floor(p),f=fract(p);f=f*f*(3.-2.*f);return mix(mix(hash(i),hash(i+vec2(1,0)),f.x),mix(hash(i+vec2(0,1)),hash(i+1.),f.x),f.y);}
float fbm(vec2 p){return .57*noise(p)+.28*noise(p*2.13+17.)+.15*noise(p*4.31+43.);}
void main(){
 float a=atan(local.y,local.x);float seed=tint*79.;
 // A free lens has a circular meniscus. Only contact can disturb it.
 float deformation=clamp(contact*2.,0.,1.);
 float wobble=1.+deformation*(.008*sin(a*3.+seed)+.004*sin(a*5.-seed*1.7)+.002*sin(a*9.+seed*.3));
 float r=length(local)/wobble;float aa=max(fwidth(r),.008);
 if(r>1.10+aa)discard;
 float z=sqrt(max(0.,1.-min(r*r,1.)));
 // The lamp illuminates from behind the glass. Thickness absorbs light;
 // no uniform white reflection or bright circular outline is painted on.
 vec2 lp=local+vec2(.17*noise(local*3.+seed),.13*noise(local*4.-seed));
 float cloud=fbm(lp*4.3+seed);float grit=noise(lp*48.+seed*2.);
 float vein=pow(1.-abs(2.*fbm(lp*8.+seed)-1.),7.);
 float thickness=.24+1.65*z+.85*cloud+.16*grit;
 float small=1.-smoothstep(.006,.037,size);
 vec3 cobalt=vec3(5.2,3.2,.36),cyan=vec3(3.9,.40,.27),green=vec3(.38,.09,1.30);
 vec3 absorption=mix(cobalt,cyan,smoothstep(.22,.85,tint));
 absorption=mix(absorption,green,small*smoothstep(.58,.93,tint));
 vec2 shift=local*size*(.16+.30*z);
 vec3 behind=exp(-texture(pigment,clamp(plateUV-shift,vec2(.001),vec2(.999))).rgb);
 float thin=1.-.67*small*smoothstep(.35,.9,tint);
 vec3 rgb=exp(-absorption*thickness*thin)*(.52+.70*cloud);
 rgb+=behind*exp(-absorption*.58)*(.11+.18*z);
 rgb*=.79+.21*grit;rgb+=vein*exp(-absorption*.72)*.035;
 // Uneven refractive caustics only on short arcs, varied by droplet thickness.
 float arc=pow(max(0.,cos(a+seed*.9+1.8*cloud)),2.);
 float caustic=exp(-pow((r-(.79+.08*cloud))/max(.05,aa),2.))*arc;
 rgb+=caustic*exp(-absorption*.46)*(.22+.35*small)*(.35+.65*grit);
 // Smooth absorption at curved meniscus, with irregular dark contact film.
 float edge=smoothstep(.83+.05*cloud,1.005,r);
 rgb*=exp(-edge*(2.6+1.5*cloud+min(contact,1.)));
 float cover=1.-smoothstep(1.-aa,1.+aa,r);
 float film=exp(-pow((r-1.012)/max(.018,aa),2.))*(.48+.38*cloud);
 float alpha=max(cover,film);
 color=vec4(clamp(rgb,0.,1.)*cover,alpha);
}
