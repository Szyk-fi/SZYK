#version 330 core
in vec2 uv;out vec4 color;
uniform sampler2D previous;
uniform int reset,macroMode,drip;
uniform float time,seed,speed,branching,spread,amount,dt;
uniform vec2 center,texel;
uniform vec3 dye;
float hash(vec2 p){return fract(sin(dot(p,vec2(127.1,311.7)))*43758.5453);}
float noise(vec2 p){vec2 i=floor(p),f=fract(p);f=f*f*(3.-2.*f);return mix(mix(hash(i),hash(i+vec2(1,0)),f.x),mix(hash(i+vec2(0,1)),hash(i+1.),f.x),f.y);}
vec3 cells(vec2 p,float scale,float salt,vec3 under,float strength){
 vec2 q=p*scale,id=floor(q);float best=10.,radius=1.,h=0.;vec2 rel=vec2(0.);
 for(int y=-1;y<=1;y++)for(int x=-1;x<=1;x++){
  vec2 c=id+vec2(x,y);float rnd=hash(c+salt);
  vec2 v=q-c-.5-.32*vec2(hash(c+salt+21.)-.5,hash(c+salt+51.)-.5);
  float r=.24+.19*rnd;float d=length(v)-r;
  if(d<best){best=d;rel=v;radius=r;h=rnd;}
 }
 float edge=length(rel)/radius;float inside=1.-smoothstep(.97,1.025,edge);
 float rim=exp(-pow((edge-.87)*9.,2.));
 vec3 base=mix(vec3(.015,.055,.72),vec3(.02,.94,.71),pow(h,1.7));
 vec3 c=base*(.38+.52*noise(p*scale*4.+salt)) + rim*vec3(.015,.38,.55);
 c+=vec3(.02,.22,.35)*exp(-dot(rel+vec2(.09,.10),rel+vec2(.09,.10))*35.);
 c*=.77+.23*noise(p*scale*17.);
 return mix(under,c,inside*strength);
}
vec3 macroSeed(vec2 q){
 vec2 p=q-vec2(.48,.50);float r=length(p);float a=atan(p.y,p.x);
 float n=noise(q*36.+seed);
 vec3 c=vec3(.013,.003,.12);
 c+=vec3(.11,.005,.32)*exp(-pow((r-.32)/.12,2.));
 c=cells(q,95.,seed+41.,c,1.);
 c=cells(q,43.,seed+17.,c,.96);
 c=cells(q,19.,seed+9.,c,.92);
 // Large blue pools around the outer rim, smaller beads inside.
 vec3 large=cells(q,8.5,seed+83.,c,1.);
 c=mix(c,large,smoothstep(.22,.40,r));
 float border=.175+.018*sin(a*7.+.7)+.012*sin(a*13.-.4)+.007*sin(a*29.);
 float redHalo=exp(-pow((r-border)/.045,2.));
 c=mix(c,vec3(.91,.018,.12)*( .64+.36*n),redHalo*.92);
 float outer=1.-smoothstep(border-.01,border+.015,r);
 float petals=pow(.5+.5*cos(a*17.+3.2*r+1.6*sin(a*5.)+.6*sin(a*11.)),.75);
 float veins=pow(.5+.5*cos(a*17.+3.2*r+1.6*sin(a*5.)+.6*sin(a*11.)),8.);
 float ring=exp(-pow((r-.102-.013*petals)/.055,2.));
 vec3 flower=mix(vec3(.93,.014,.20),vec3(1.,.51,.91),ring*(.48+.52*petals));
 flower=mix(flower,vec3(.78,.005,.13),veins*.38*ring);
 flower*=.88+.12*n;
 c=mix(c,flower,outer);
 float hole=.041+.005*sin(a*9.)+.003*sin(a*19.);
 c=mix(c,vec3(.002,.0008,.009),1.-smoothstep(hole-.008,hole+.009,r));
 c*=.82+.18*noise(q*220.);
 return clamp(c,vec3(.002),vec3(.995));
}
void main(){
 if(reset!=0){color=macroMode!=0?vec4(-log(macroSeed(uv)),1.):vec4(0.);return;}
 vec2 p=uv-.5;float t=time*.36;
 vec2 flow=vec2(-p.y,p.x)*.0015+vec2(sin(p.y*8.+t),cos(p.x*7.-t))*.0006;
 flow+=branching*.0012*vec2(sin(p.y*19.+t)*cos(p.x*19.-t),-cos(p.y*19.+t)*sin(p.x*19.-t));
 vec2 delta=uv-center;float r=length(delta);float a=atan(delta.y,delta.x);
 // A pipette creates a local spreading front with radial fingering.
 float fingers=.55+.45*sin(a*15.+sin(a*5.)*1.7+r*45.);
 flow+=delta*exp(-r*r*85.)*spread*.012*(.5+.5*fingers);
 vec2 q=clamp(uv-flow*max(speed,.12)*dt,texel,1.-texel);
 vec4 old=texture(previous,q);
 vec4 ns=texture(previous,q+vec2(texel.x,0))+texture(previous,q-vec2(texel.x,0))+texture(previous,q+vec2(0,texel.y))+texture(previous,q-vec2(0,texel.y));
 old=mix(old,ns*.25,.025*dt);
 if(drip!=0){
  float radius=amount*(.80+.20*fingers+.08*sin(a*27.));
  float core=1.-smoothstep(radius*.7,radius,r);
  float lip=exp(-pow((r-radius)/max(radius*.14,.002),2.));
  vec3 pigment=-log(clamp(dye,vec3(.003),vec3(.995)));
  // A strong central drop displaces the prior liquid; its translucent
  // leading edge adds optical absorption and preserves overlapping colours.
  vec3 mixed=mix(old.rgb,pigment,core*.90);
  mixed+=pigment*lip*.32*(1.-core);
  old=vec4(clamp(mixed,0.,9.),max(old.a,max(core,lip*.55)));
 }
 color=old;
}
