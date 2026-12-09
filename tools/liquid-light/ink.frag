#version 330 core
in vec2 uv;out vec4 color;
uniform sampler2D previous;
uniform int reset,macroMode,drip,dynamicBubbles;
uniform float time,seed,speed,branching,spread,amount,dt;
uniform vec2 center,texel;
uniform vec3 dye;
float hash(vec2 p){return fract(sin(dot(p,vec2(127.1,311.7)))*43758.5453);}
float noise(vec2 p){vec2 i=floor(p),f=fract(p);f=f*f*(3.-2.*f);return mix(mix(hash(i),hash(i+vec2(1,0)),f.x),mix(hash(i+vec2(0,1)),hash(i+1.),f.x),f.y);}
// A curved liquid interface, with transmitted light, internal caustics,
// refractive displacement and a thin dark meniscus. Not flat colour discs.
vec3 cells(vec2 p,float scale,float salt,vec3 under,float strength){
 vec2 q=p*scale,id=floor(q);float best=10.,radius=1.,h=0.;vec2 rel=vec2(0.);
 for(int y=-1;y<=1;y++)for(int x=-1;x<=1;x++){
  vec2 c=id+vec2(x,y);float rnd=hash(c+salt);
  vec2 v=q-c-.5-.40*vec2(hash(c+salt+21.)-.5,hash(c+salt+51.)-.5);
  float ang=hash(c+salt+91.)*6.28318;mat2 rot=mat2(cos(ang),-sin(ang),sin(ang),cos(ang));
  v=rot*v;v.x*=.78+.48*hash(c+salt+71.);
  float a=atan(v.y,v.x);float r=(.18+.29*pow(rnd,1.8))*(1.+.055*sin(a*3.+rnd*17.)+.035*cos(a*5.-rnd*13.));
  float d=length(v)-r;
  if(d<best){best=d;rel=v;radius=r;h=rnd;}
 }
 vec2 nxy=rel/max(radius,.001);float edge=length(nxy);
 float inside=1.-smoothstep(.985,1.025,edge);
 float outerLip=exp(-pow((edge-1.025)*32.,2.));
 float innerLip=exp(-pow((edge-.90)*16.,2.));
 float z=sqrt(max(0.,1.-min(edge*edge,1.)));
 vec3 normal=normalize(vec3(nxy,z+.001));
 vec3 light=normalize(vec3(-.55,.65,.8));
 float spec=pow(max(dot(normal,normalize(light+vec3(0,0,1))),0.),44.);
 float back=pow(max(dot(normal,normalize(vec3(.55,-.7,.35))),0.),6.);
 float crescent=innerLip*(.18+.82*smoothstep(-.25,.7,dot(normal.xy,normalize(vec2(.6,-.8)))));
 float fresnel=pow(1.-z,2.);
 // Refracted background texture is pulled toward the curved interior.
 vec2 lens=p-rel/scale*(.18+.40*z);
 float marbling=.40+.60*noise(lens*scale*6.+salt);
 float fine=.7+.3*noise(lens*scale*33.+salt+51.);
 vec3 ink=mix(vec3(.008,.028,.42),vec3(.015,.94,.64),pow(h,1.65));
 // Different thicknesses produce dark centres and bright caustic lips.
 vec3 transmission=ink*(.19+.48*marbling+.20*back)*fine;
 transmission+=under*(.12+.20*z)*vec3(.32,.68,.88);
 transmission*=.65+.35*z;
 transmission+=innerLip*vec3(.015,.14,.26)*(1.-h*.35);
 transmission+=crescent*mix(vec3(.035,.38,.97),vec3(.20,1.,.72),h)*.82;
 transmission+=spec*vec3(.78,.97,1.)*.82;
 transmission+=fresnel*vec3(.01,.025,.10);
 transmission*=1.-.88*smoothstep(.935,1.01,edge);
 vec3 result=mix(under,transmission,inside*strength);
 result*=1.-outerLip*.73*strength;
 return clamp(result,vec3(.002),vec3(.995));
}
vec3 macroSeed(vec2 q){
 vec2 p=q-vec2(.48,.50);float r=length(p);float a=atan(p.y,p.x);
 float n=noise(q*36.+seed);
 vec3 c=vec3(.013,.003,.12);
 c+=vec3(.11,.005,.32)*exp(-pow((r-.32)/.12,2.));
 if(dynamicBubbles==0){
 c=cells(q,116.,seed+41.,c,.52+.40*exp(-pow((r-.23)/.14,2.)));
 c=cells(q,51.,seed+17.,c,.95);
 c=cells(q,23.,seed+9.,c,.96);
 // Large blue pools around the outer rim, smaller beads inside.
 vec3 large=cells(q,7.2,seed+83.,c,1.);
 c=mix(c,large,smoothstep(.28,.39,r));
 }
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
 if(reset!=0){color=macroMode!=0?vec4(-log(macroSeed(uv)),dynamicBubbles!=0?0.:1.):vec4(0.);return;}
 vec2 p=uv-.5;float t=time*.36;
 vec2 flow=vec2(-p.y,p.x)*.0015+vec2(sin(p.y*8.+t),cos(p.x*7.-t))*.0006;
 flow+=branching*.0012*vec2(sin(p.y*19.+t)*cos(p.x*19.-t),-cos(p.y*19.+t)*sin(p.x*19.-t));
 vec2 delta=uv-center;float r=length(delta);float a=atan(delta.y,delta.x);
 // A pipette creates a local spreading front with radial fingering.
 float fingers=.55+.45*sin(a*15.+sin(a*5.)*1.7+r*45.);
 flow+=delta*exp(-r*r*85.)*spread*.012*(.5+.5*fingers);
 vec2 q=clamp(uv-flow*max(speed,.12)*dt,texel,1.-texel);
 vec4 old=texture(previous,q);
 vec4 l=texture(previous,q-vec2(texel.x,0)),rgt=texture(previous,q+vec2(texel.x,0));
 vec4 lo=texture(previous,q-vec2(0,texel.y)),hi=texture(previous,q+vec2(0,texel.y));
 // Limited anti-diffusion counteracts interpolation blur on thin menisci.
 vec2 frac=fract(q/texel-.5);vec2 w=frac*(1.-frac);
 vec4 correction=.5*w.x*(2.*old-l-rgt)+.5*w.y*(2.*old-lo-hi);
 vec4 lower=min(old,min(min(l,rgt),min(lo,hi))),upper=max(old,max(max(l,rgt),max(lo,hi)));
 old=clamp(old+correction*.85,lower,upper);
 old=clamp(old,vec4(0.),vec4(9.,9.,9.,1.));
 if(drip!=0){
  float radius=amount*(.76+.24*fingers+.10*sin(a*27.));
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
