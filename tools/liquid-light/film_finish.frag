#version 330 core
in vec2 uv;out vec4 color;
uniform sampler2D projection;
uniform float halation,filmGrain,lampDrift,clockTime,feather,roundness;
uniform int viewMode,haloTaps;
float hash(vec2 p){return fract(sin(dot(p,vec2(127.1,311.7)))*43758.5453);}
float lum(vec3 c){return dot(c,vec3(.2126,.7152,.0722));}
vec3 linearSample(vec2 p){return pow(max(texture(projection,clamp(p,vec2(0),vec2(1))).rgb,0.),vec3(2.2));}
void main(){
 vec2 res=vec2(textureSize(projection,0)),pixel=1./res;
 vec3 src=texture(projection,uv).rgb;
 vec3 lin=pow(max(src,0.),vec3(2.2));
 vec2 screen=2.*uv-1.;float mask=1.,soft=max(feather,.002);
 if(viewMode==0)mask=1.-smoothstep(1.-soft,1.,length(screen*vec2(res.x/res.y,1.)));
 if(viewMode==2){float rr=clamp(roundness,.02,.48);vec2 d=abs(screen)-vec2(1.-rr);float sd=length(max(d,0.))+min(max(d.x,d.y),0.)-rr;mask=1.-smoothstep(-soft,0.,sd);}
 // Halation is a highlight-only optical spill with a red-biased tail.
 // Two spatial scales, normalized to the image height rather than pixel count.
 if(halation>.001){
  vec3 scatter=vec3(0);float radius=max(1.,res.y/720.);
  int taps=clamp(haloTaps,4,8);
  for(int j=0;j<8;j++){
   if(j>=taps)break;
   float a=6.2831853*(float(j)+.5)/float(taps);vec2 d=vec2(cos(a),sin(a))*pixel*radius;
   vec3 near=linearSample(uv+d*2.7),far=linearSample(uv+d*7.5);
   scatter+=near*smoothstep(.33,.86,max(near.r,max(near.g,near.b)))*.7+far*smoothstep(.46,.93,max(far.r,max(far.g,far.b)))*.3;
  }
  scatter/=float(taps);
  vec3 spill=vec3(scatter.r*.72+scatter.g*.14+scatter.b*.06,scatter.g*.27+scatter.r*.06,scatter.b*.10);
  lin+=spill*halation*.19*mask*(1.-clamp(lum(lin),0.,1.));
 }
 // Small slow exposure drift, deliberately no periodic strobe or scratches.
 float drift=.014*sin(clockTime*.74)+.009*sin(clockTime*1.83+.8);
 lin*=1.+lampDrift*drift;
 vec3 rgb=pow(max(lin,0.),vec3(1./2.2));
 if(filmGrain>.001){
  // Correlated grains at two scales, driven by film-frame number; strongest in midtones.
  float frame=floor(clockTime*24.);vec2 p=gl_FragCoord.xy/max(1.,res.y/1080.);
  float n=.65*(hash(floor(p)+vec2(frame*17.,frame*43.))-.5)+.35*(hash(floor(p*.52)+vec2(frame*29.,frame*11.))-.5);
  float l=clamp(lum(rgb),0.,1.);float response=sqrt(max(0.,l*(1.-l)));
  rgb+=n*response*filmGrain*.075*mask;
 }
 color=vec4(clamp(rgb,0.,1.),1.);
}
