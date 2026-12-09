#pragma once
#include <array>
struct MilkGenerator {
 int mode=0; // 0 = projectM, 1..6 = procedural scenes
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
 float vignette=1.-.35*smoothstep(.35,1.9,length(p));
 c=max(c,vec3(0.))*vignette*(.85+.22*bands[3]*react);
 color=vec4(1.-exp(-c*1.25),1.);
}
)GL";
