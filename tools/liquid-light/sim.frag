#version 330 core
in vec2 uv;out vec4 color;
uniform sampler2D previous;uniform int reset;uniform float time;uniform float seed;uniform float speed;uniform float viscosity;uniform float squeeze;uniform float agitation;uniform vec2 texel;uniform vec2 pressure;
uniform int plate;uniform int injectChannel;uniform float injectSize;
uniform float branching;uniform float bubbles;
float hash(vec2 p){return fract(sin(dot(p,vec2(127.1,311.7)))*43758.5453);}
mat2 rot(float a){float c=cos(a),s=sin(a);return mat2(c,-s,s,c);}
float noise(vec2 p){vec2 i=floor(p),f=fract(p);f=f*f*(3.-2.*f);return mix(mix(hash(i),hash(i+vec2(1,0)),f.x),mix(hash(i+vec2(0,1)),hash(i+1.),f.x),f.y);}
float drops(vec2 p,float scale,float salt,float fill){vec2 q=p*scale;vec2 cell=floor(q);float d=9.;for(int j=-1;j<=1;j++)for(int i=-1;i<=1;i++){vec2 id=cell+vec2(i,j);float h=hash(id+salt);vec2 off=vec2(hash(id+salt+17.),hash(id+salt+41.));vec2 v=q-id-.16-.68*off;v=rot(h*6.28)*v;v.x*=.63+.8*hash(id+salt+8.);float r=fill*(.48+.85*hash(id+salt+91.));d=min(d,length(v)-r);}return d/scale;}
float initField(vec2 p,float s,float k){vec2 q=p+vec2(noise(p*3.+s),noise(p*3.+s+19.))*.19;float a=drops(q,4.0+k*.7,s,.39);float b=drops(q+vec2(.17,.21),10.+k*3.,s+29.,.25);float c=drops(p,30.+k*7.,s+81.,.23);float d=min(a,min(b,c));return 1.-smoothstep(-.003,.003,d);}
float field(vec2 p,int k){return texture(previous,clamp(p,texel,1.-texel))[k];}
void main(){if(reset!=0){color=vec4(initField(uv,seed+7.,0.),initField(uv,seed+53.,1.),initField(uv,seed+119.,2.),1.-smoothstep(-.001,.001,drops(uv,52.+bubbles*38.,seed+193.,.22+.12*bubbles)));return;}
 vec4 v=vec4(0.);vec2 p=uv-.5;float r=length(p);
 float curvature=plate==1?1.9:plate==2?.38:1.;
 float drag=plate==1?1.4:plate==2?.65:1.;
 for(int k=0;k<4;k++){float j=float(k);float t=time*(.24+.085*j)+j*2.15;
  vec2 flow=vec2(-p.y,p.x)*(.0045+.0018*j)*(k==1?-1.:1.);
  flow+=.0023*vec2(sin(p.y*8.+t)+.5*sin(p.y*16.-p.x*5.-t),cos(p.x*7.-t)+.45*cos(p.x*14.+p.y*4.+t));
  flow+=.0017*vec2(sin(t),cos(t))*(.5+.5*cos(r*4.));
  vec2 delta=p-(pressure-.5);float influence=exp(-dot(delta,delta)*9.);
  flow+=squeeze*delta*influence*.012*curvature;
  flow+=agitation*vec2(-delta.y,delta.x)*influence*.005;
  if(plate==1){float shear=sin(p.x*11.+t)*cos(p.y*9.-t);flow+=vec2(p.y,p.x)*shear*.003;}
  if(plate==2){flow*=.6;flow+=vec2(sin(t*.4),cos(t*.35))*.0009;}
  // Multi-scale curl and local extensional flow stretch boundaries into fingers.
  // All dye channels retain their own history; no animated noise replaces them.
  float a=9.+j*2.;float b=23.+j*3.;
  vec2 curl=vec2(sin(p.y*a+t)*cos(p.x*a-t),-cos(p.y*a+t)*sin(p.x*a-t));
  curl+=.36*vec2(sin(p.y*b-t*.6)*cos(p.x*b+t),-cos(p.y*b-t*.6)*sin(p.x*b+t));
  flow+=branching*.004*curl;
  vec2 q=uv-flow*speed*drag;float x=field(q,k);float n=field(q+vec2(texel.x,0),k)+field(q-vec2(texel.x,0),k)+field(q+vec2(0,texel.y),k)+field(q-vec2(0,texel.y),k);
  // Phase relaxation plus advection; approximate surface tension, not full fluid physics.
  float diffusion=(.025+.075*viscosity)*(plate==2?1.25:plate==1?.7:1.);
  float relax=diffusion*(1.-.45*branching)*(n-4.*x)+(.22+.12*branching)*x*(1.-x)*(x-.5);
  v[k]=clamp(x+relax,0.,1.);
  if(injectChannel==k){vec2 d=uv-pressure;float radius=max(injectSize,.008);float edge=length(d)-radius*(.87+.13*noise(d*100.+seed));v[k]=max(v[k],1.-smoothstep(-.003,.003,edge));}
 }
 color=v;
}
