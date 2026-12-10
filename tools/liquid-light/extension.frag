#version 330 core
// Resolution-normalized corner-curl strain; advect film properties with volume.
in vec2 uv;
layout(location=0) out vec4 phaseOut;
layout(location=1) out vec4 oilOut;
layout(location=2) out vec4 waterOut;
layout(location=3) out vec4 filmOut;
uniform sampler2D phaseIn,oilIn,waterIn,filmIn;
uniform float extension,stretchAngle,stretchRadius,stepScale;
uniform vec2 stretchCenter;
float stream(vec2 corner,vec2 size){
 vec2 p=corner/size;
 float wall=smoothstep(0.,.10,p.x)*smoothstep(0.,.10,p.y)*smoothstep(0.,.10,1.-p.x)*smoothstep(0.,.10,1.-p.y);
 float R=clamp(stretchRadius,.06,.45);
 vec2 r=(p-stretchCenter)/R;
 float cs=cos(stretchAngle),sn=sin(stretchAngle);
 vec2 a=mat2(cs,-sn,sn,cs)*r;
 return .095*clamp(extension,-1.,1.)*R*size.x*stepScale*a.x*a.y*exp(-.5*dot(a,a))*wall;
}
void main(){
 ivec2 c=ivec2(gl_FragCoord.xy),sz=textureSize(phaseIn,0);
 vec4 p=texelFetch(phaseIn,c,0),o=texelFetch(oilIn,c,0),w=texelFetch(waterIn,c,0),film=texelFetch(filmIn,c,0);
 if(extension==0.||stepScale<=0.){phaseOut=p;oilOut=o;waterOut=w;filmOut=film;return;}
 vec4 dp=vec4(0),dO=vec4(0),dW=vec4(0),df=vec4(0);
 float vc=max(dot(p,vec4(1)),1e-8),dv=0.;
 for(int j=0;j<4;j++){
  ivec2 d=j==0?ivec2(1,0):j==1?ivec2(-1,0):j==2?ivec2(0,1):ivec2(0,-1),q=c+d;
  if(any(lessThan(q,ivec2(0)))||any(greaterThanEqual(q,sz)))continue;
  vec2 face=vec2(c)+.5+.5*vec2(d),t=.5*vec2(-d.y,d.x);
  float requested=stream(face+t,vec2(sz))-stream(face-t,vec2(sz));
  vec4 pn=texelFetch(phaseIn,q,0);float vn=max(dot(pn,vec4(1)),1e-8);
  float forward=.25*min(max(vc-.65,0.),max(1.35-vn,0.));
  float backward=.25*min(max(vn-.65,0.),max(1.35-vc,0.));
  float flux=clamp(requested,-backward,forward),courant=flux/(flux>=0.?vc:vn);
  dp-=courant*(flux>=0.?p:pn);
  dO-=courant*(flux>=0.?o:texelFetch(oilIn,q,0));
  dW-=courant*(flux>=0.?w:texelFetch(waterIn,q,0));
  dv-=flux;
  // Incoming-volume weighted properties; difference form preserves constants.
  if(flux<0.)df-=flux*(texelFetch(filmIn,q,0)-film);
 }
 phaseOut=p+dp;oilOut=o+dO;waterOut=w+dW;filmOut=film+df/max(vc+dv,1e-8);
}
