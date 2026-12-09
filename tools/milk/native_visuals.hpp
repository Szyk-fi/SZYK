#pragma once
#include <array>
struct MilkGenerator {
 int mode=0; // 0 = projectM, 1..9 = procedural scenes
 std::array<float,4> params{0.45f,0.5f,0.25f,0.65f}; // speed, detail, colour, reaction
 float phase=0.f;
};
static constexpr const char* MilkGeneratorVertex=R"GL(#version 330 core
out vec2 uv;
void main(){vec2 p=vec2(float((gl_VertexID<<1)&2),float(gl_VertexID&2));uv=p;gl_Position=vec4(p*2.-1.,0.,1.);}
)GL";
static constexpr const char* MilkGeneratorFragment=R"GL(#version 330 core
in vec2 uv;out vec4 color;
uniform int scene;uniform float phase;uniform float aspect;uniform float params[4];uniform float bands[4];
const float PI=3.14159265359;
mat2 rot(float a){float c=cos(a),s=sin(a);return mat2(c,-s,s,c);}
float hash(vec2 p){return fract(sin(dot(p,vec2(127.1,311.7)))*43758.5453);}
vec3 palette(float h){return .5+.5*cos(6.28318*(h+vec3(0.,.33,.67)));}
float line(float d,float w){return 1.-smoothstep(w,w*2.5+fwidth(d),abs(d));}
vec3 particles(vec2 p,float t,float detail,float bass,float high,float hue){
 vec3 c=vec3(0.);
 // Layered analytic particle field, not a CPU particle solver.
 for(int i=0;i<5;i++){
  float z=float(i),scale=7.+detail*18.+z*4.;
  vec2 q=rot(.13*z+t*.035)*p*scale+vec2(t*(.4+z*.13),sin(t*.3+z)*1.5);
  vec2 id=floor(q),f=fract(q)-.5;
  float h=hash(id+z*13.);
  vec2 o=.29*vec2(sin(h*50.+t*.6),cos(h*31.+t*.5));
  float d=length(f-o);float r=.018+.035*h+.045*bass;
  float core=1.-smoothstep(r,r+.025,d);
  float halo=exp(-d*d/(.014+.014*bass));
  c+=palette(h*.36+hue+z*.08)*(core+halo*(.11+.18*high))*(.4+.6*h);
 }
 return c;
}
vec3 fluid(vec2 p,float t,float detail,float bass,float mid,float hue){
 vec2 q=p*(2.+detail*3.);
 for(int i=0;i<4;i++){float k=float(i)+1.;q+=vec2(sin(q.y*k+t*.24+k),cos(q.x*k-t*.18))*((.35+.3*bass)/k);}
 float v=sin(q.x*2.4+q.y*1.7)+sin(q.y*3.1-q.x+t*.3);
 float f=.5+.5*sin(v*2.+t*.15);
 return palette(hue+f*.42+length(q)*.025)*(.15+.65*f)+vec3(.15)*pow(f,12.)*(.5+mid);
}
vec3 architecture(vec2 p,float t,float detail,float bass,float mid,float hue){
 float r=length(p);float a=atan(p.y,p.x);
 vec2 q=rot(t*.12)*p;float k=3.+floor(detail*7.);
 float shape=cos(floor(.5+a*k/(2.*PI))*2.*PI/k-a)*r;
 float wave=shape*(12.+detail*16.)-t*.65-bass*.5;
 float g=line(fract(wave)-.5,.025+.018*bass);
 float ribs=line(sin(a*k+t*.13),.06);
 float cells=line(fract(q.x*5.+q.y*2.)-.5,.018);
 return palette(hue+shape*.27+t*.025)*(g*.95+ribs*.23+cells*.12)*(1.+mid*.5);
}
vec3 organic(vec2 p,float t,float detail,float bass,float mid,float hue){
 vec2 q=p*(5.+detail*12.);
 float a=sin(q.x+sin(q.y*1.4+t*.14)*2.);
 float b=sin(q.y+cos(q.x*.9-t*.12)*2.);
 float c=sin((q.x+q.y)*.65+t*.09);
 float v=a+b+c*.7+.25*bass;
 float edge=line(v,.035+.04*mid);
 float skin=smoothstep(-.4,.4,v);
 return palette(hue+skin*.3+c*.09)*(.14+.55*skin)+edge*palette(hue+.45)*.7;
}
vec3 terrain(vec2 p,float t,float detail,float bass,float mid,float high,float hue){
 float y=uv.y;float perspective=1./max(.17,y+.12);float z=perspective*3.+t*.45;
 float x=p.x*perspective*2.;
 float amplitude=.18+.55*bass;
 float h=amplitude*(sin(x*.65+z*.9)+.45*sin(x*1.8-z*.55+mid*3.)+.18*sin(x*4.+z*2.));
 float height=y-.26-h*.17;
 float rows=line(fract(z*(1.+detail*2.))-.5,.025);
 float cols=line(fract(x*(1.+detail*1.5))-.5,.025);
 float visible=smoothstep(-.06,.08,height)*(1.-smoothstep(.25,.88,y));
 // Perspective grid with audio-driven height contours.
 float contour=line(fract(height*19.)-.5,.035);
 return palette(hue+y*.45+high*.1)*(rows*.5+cols*.55+contour*.33)*visible+palette(hue+.2)*pow(max(0.,1.-length(p)),4.)*.1;
}
vec3 fractal(vec2 p,float t,float detail,float bass,float mid,float hue){
 vec2 z=rot(t*.07)*p*(1.4+.6*bass);float trap=10.;float accum=0.;
 int n=5+int(detail*5.);
 for(int i=0;i<10;i++){if(i>=n)break;z=abs(z);z=rot(.6+sin(t*.14)*.2)*z;z=z*(1.65+.08*bass)-vec2(.65,.48);float d=length(z);trap=min(trap,abs(d-.8));accum+=exp(-abs(d-.75)*5.);}
 return palette(hue+accum*.16+mid*.12)*(exp(-trap*24.)*.65+accum*.09);
}
// Cinematic native instruments: bounded SDF raymarching and analytic light transport.
mat2 spin(float a){float c=cos(a),s=sin(a);return mat2(c,-s,s,c);}
float box3(vec3 p,vec3 b){vec3 q=abs(p)-b;return length(max(q,0.))+min(max(q.x,max(q.y,q.z)),0.);}
vec3 studioEnv(vec3 r,float hue){
 vec3 c=vec3(.07,.085,.12)+vec3(.13,.16,.22)*max(r.y,0.);
 c+=vec3(.55,1.8,2.7)*pow(max(0.,dot(r,normalize(vec3(-.9,.8,.5)))),12.);
 c+=vec3(3.2,.72,.15)*pow(max(0.,dot(r,normalize(vec3(.8,.3,-.6)))),16.);
 c+=vec3(2.4,2.6,3.)*pow(max(0.,dot(r,normalize(vec3(.05,1.,.25)))),35.);
 c+=palette(hue+.17)*.8*exp(-abs(r.x+.35)*32.)*smoothstep(-.4,.4,r.y);
 return c;
}
vec2 relicMap(vec3 p,float t,float bass,float detail){
 p.xz=spin(t*.14)*p.xz;p.xy=spin(.24*sin(t*.2))*p.xy;
 float a=atan(p.y,p.x);float r=length(p.xy);
 float k=3.+floor(detail*2.);
 float w=k*a+t*.25;float s=.31+.08*bass;
 float d1=length(vec2(r-1.10-s*cos(w),p.z-s*sin(w)))-(.18+.05*bass);
 float d2=length(vec2(r-1.10+s*cos(w),p.z+s*sin(w)))-(.14+.035*bass);
 d1+=.011*smoothstep(.88,.99,cos(a*48.+w));d2+=.009*smoothstep(.9,.99,cos(a*48.-w));
 return d1<d2?vec2(d1*.57,1.):vec2(d2*.57,2.);
}
vec2 cathedralMap(vec3 p,float t,float bass,float detail){
 float spacing=2.7;float z=mod(p.z+spacing*.5,spacing)-spacing*.5;
 float id=floor((p.z+spacing*.5)/spacing);
 vec2 q=spin(.18*sin(id*.43+t*.13))*p.xy;
 float oct=max(max(abs(q.x),abs(q.y)),(abs(q.x)+abs(q.y))*.707107);
 float radius=1.86+.12*sin(id*.7)+.09*bass;
 float rib=length(vec2(oct-radius,z))-(.12+.05*detail);
 float rim=length(vec2(oct-radius+.09,z+.12))-.025;
 float wall=2.36-max(abs(p.x),abs(p.y));
 vec2 qa=abs(p.xy);float rail=length(vec2(qa.x-1.55,qa.y-1.55))-.045;
 float floorline=length(vec2(abs(p.x)-.68,p.y+1.79))-.018;
 vec2 res=vec2(rib,1.);if(rim<res.x)res=vec2(rim,2.);if(wall<res.x)res=vec2(wall,3.);if(rail<res.x)res=vec2(rail,2.);if(floorline<res.x)res=vec2(floorline,2.);
 return res;
}
vec2 crystalMap(vec3 p,float t,float bass,float detail){
 p.xz=spin(t*.13+.5)*p.xz;p.yz=spin(.25+.16*sin(t*.16))*p.yz;
 float d=box3(p,vec3(1.13));float s=1.;float trap=1.;
 int n=2+int(detail*2.);
 for(int i=0;i<4;i++){if(i>=n)break;vec3 a=mod(p*s,2.26)-1.13;s*=3.;vec3 r=abs(1.13-3.*abs(a));
  float da=max(r.x,r.y),db=max(r.y,r.z),dc=max(r.z,r.x);float c=(min(da,min(db,dc))-1.13)/s;
  d=max(d,c);trap=min(trap,abs(c));
 }
 return vec2(d,trap<.025?2.:1.);
}
vec2 filmMap(vec3 p,int mode,float t,float bass,float detail){if(mode==2)return relicMap(p,t,bass,detail);if(mode==3)return cathedralMap(p,t,bass,detail);return crystalMap(p,t,bass,detail);}
vec3 filmNormal(vec3 p,int mode,float t,float bass,float detail){
 vec2 e=vec2(.002,0.);float d=filmMap(p,mode,t,bass,detail).x;
 return normalize(vec3(filmMap(p+e.xyy,mode,t,bass,detail).x-d,filmMap(p+e.yxy,mode,t,bass,detail).x-d,filmMap(p+e.yyx,mode,t,bass,detail).x-d));
}
vec3 cinematic(vec2 screen,int mode,float t,float detail,float bass,float mid,float high,float hue){
 vec3 ro,ta;
 if(mode==3){ro=vec3(.27*sin(t*.24),.14*cos(t*.21),t*1.1);ta=ro+vec3(.12*sin(t*.32),.04,1.);}
 else{float angle=mode==2?-.12:.43;ro=vec3(3.5*sin(angle),1.65,4.1*cos(angle));ta=vec3(0.);}
 vec3 fw=normalize(ta-ro),right=normalize(cross(fw,vec3(0,1,0))),up=cross(right,fw);
 vec3 rd=normalize(fw*2.35+right*screen.x+up*screen.y);
 float travel=0.,glow=0.;vec2 hit=vec2(0.);bool found=false;
 for(int i=0;i<88;i++){
  vec3 p=ro+rd*travel;hit=filmMap(p,mode,t,bass,detail);
  float eps=.0015+travel*.00025;
  if(hit.x<eps){found=true;break;}
  if(mode==3)glow+=.0015*exp(-abs(hit.x)*18.);else glow+=.0006*exp(-abs(hit.x)*22.);
  travel+=max(hit.x*.88,.002);if(travel>(mode==3?43.:13.))break;
 }
 vec3 bg=vec3(.004,.006,.013)+studioEnv(rd,hue)*.065;
 if(mode==3)bg+=vec3(.012,.036,.065)*exp(-length(screen)*1.6);
 else {bg+=palette(hue+.12)*.12*exp(-length(screen)*1.8);float ring=abs(length(screen*vec2(1.,1.35))-.73);bg+=palette(hue+.46)*.045*exp(-ring*18.);}
 vec3 c=bg;
 if(found){
  vec3 p=ro+rd*travel,n=filmNormal(p,mode,t,bass,detail),r=reflect(rd,n);
  float fres=pow(1.-clamp(dot(n,-rd),0.,1.),4.);
  vec3 key=normalize(vec3(-.6,.8,.45));float dif=max(dot(n,key),0.);
  float ao=clamp(filmMap(p+n*.09,mode,t,bass,detail).x/.09,.2,1.);
  if(mode==2){vec3 metal=hit.y<1.5?vec3(.63,.82,1.):vec3(1.,.58,.22);c=studioEnv(r,hue)*metal*(.72+.35*fres)+metal*.17*dif;c*=.55+.45*ao;}
  else if(mode==3){
   float panel=.5+.5*cos(p.z*11.);vec3 metal=vec3(.07,.10,.15)*( .65+.35*panel);
   c=(metal*(.3+dif)+studioEnv(r,hue)*(.12+.35*fres))*ao;
   if(hit.y==2.)c=mix(vec3(.04,1.7,2.8),vec3(3.4,.8,.12),.5+.5*sin(p.z*.73+hue*6.28))*(1.+bass*.9);
   if(hit.y==3.)c*=.25;
   float fog=1.-exp(-travel*.047);c=mix(c,vec3(.016,.052,.09),fog);
  }else{
   vec3 tint=mix(vec3(.025,.19,.33),vec3(.65,.19,.025),.5+.5*sin(p.y*3.+hue*6.28));
   c=(tint*(.12+.6*dif)+studioEnv(r,hue)*(.42+.6*fres))*ao;
   if(hit.y==2.)c+=palette(hue+.1+p.y*.08)*(.18+.55*mid);
  }
 }
 c+=glow*(mode==3?vec3(.22,.85,1.6):vec3(.8,.35,.15))*(1.+high);
 return pow(max(c*1.45,0.),vec3(.8));
}

void main(){
 vec2 p=(uv-.5)*vec2(aspect,1.)*2.;
 float t=phase,detail=params[1],hue=params[2],react=params[3];
 float bass=bands[0]*react,mid=bands[1]*react,high=bands[2]*react;
 vec3 c=vec3(0.);
 if(scene==1)c=particles(p,t,detail,bass,high,hue);
 else if(scene==2)c=fluid(p,t,detail,bass,mid,hue);
 else if(scene==3)c=architecture(p,t,detail,bass,mid,hue);
 else if(scene==4)c=organic(p,t,detail,bass,mid,hue);
 else if(scene==5)c=terrain(p,t,detail,bass,mid,high,hue);
 else if(scene==6)c=fractal(p,t,detail,bass,mid,hue);
 else if(scene==7)c=cinematic(p,2,t,detail,bass,mid,high,hue);
 else if(scene==8)c=cinematic(p,3,t,detail,bass,mid,high,hue);
 else if(scene==9)c=cinematic(p,6,t,detail,bass,mid,high,hue);
 float vignette=1.-.35*smoothstep(.35,1.9,length(p));
 c=max(c,vec3(0.))*vignette*(.85+.22*bands[3]*react);
 color=vec4(1.-exp(-c*1.25),1.);
}
)GL";
