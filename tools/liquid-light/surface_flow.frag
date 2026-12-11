#version 330 core
// Reduced-order Marangoni-like tangential transport. Surface activity is
// aqueous tracer concentration; motion is toward lower activity (higher
// assumed tension). Face velocities are shared and donor-limited.
in vec2 uv;
layout(location=0) out vec4 phaseOut;
layout(location=1) out vec4 oilOut;
layout(location=2) out vec4 waterOut;
layout(location=3) out vec4 filmOut;
uniform sampler2D phaseIn,oilIn,waterIn,filmIn;
uniform float surfaceFlow;
vec4 rawAt(ivec2 c,ivec2 sz){return texelFetch(phaseIn,clamp(c,ivec2(0),sz-1),0);}
float phi(ivec2 c,ivec2 sz){vec4 p=rawAt(c,sz);return (p.x-p.y)/max(dot(p,vec4(1)),1e-8);}
float activity(ivec2 c,ivec2 sz){c=clamp(c,ivec2(0),sz-1);vec4 p=rawAt(c,sz);return clamp(texelFetch(waterIn,c,0).a/max(p.y,1e-8),0.,1.);}
vec2 tangentFlow(ivec2 c,ivec2 sz){
 vec4 p=rawAt(c,sz);p/=max(dot(p,vec4(1)),1e-8);
 ivec2 x=ivec2(1,0),y=ivec2(0,1);
 vec2 normal=vec2(phi(c+x,sz)-phi(c-x,sz),phi(c+y,sz)-phi(c-y,sz));
 float len=length(normal);if(len<1e-5)return vec2(0.);
 normal/=len;vec2 tangent=vec2(-normal.y,normal.x);
 vec2 grad=.5*vec2(activity(c+x,sz)-activity(c-x,sz),activity(c+y,sz)-activity(c-y,sz));
 return -tangent*dot(grad,tangent)*clamp(len,0.,1.)*smoothstep(.05,.4,p.x)*smoothstep(.05,.4,p.y);
}
void main(){
 ivec2 c=ivec2(gl_FragCoord.xy),sz=textureSize(phaseIn,0);
 vec4 p=rawAt(c,sz),o=texelFetch(oilIn,c,0),w=texelFetch(waterIn,c,0),film=texelFetch(filmIn,c,0);
 vec4 dp=vec4(0),dO=vec4(0),dW=vec4(0),df=vec4(0);float vc=max(dot(p,vec4(1)),1e-8),dv=0.;
 vec2 v=tangentFlow(c,sz);
 for(int j=0;j<4;j++){
  ivec2 d=j==0?ivec2(1,0):j==1?ivec2(-1,0):j==2?ivec2(0,1):ivec2(0,-1),q=c+d;
  if(any(lessThan(q,ivec2(0)))||any(greaterThanEqual(q,sz)))continue;
  vec4 pn=rawAt(q,sz);float vn=max(dot(pn,vec4(1)),1e-8);
  float request=.30*clamp(surfaceFlow,0.,1.)*dot(.5*(v+tangentFlow(q,sz)),vec2(d));
  float forward=.25*min(max(vc-.65,0.),max(1.35-vn,0.));
  float backward=.25*min(max(vn-.65,0.),max(1.35-vc,0.));
  float flux=clamp(request,-backward,forward),courant=flux/(flux>=0.?vc:vn);
  dp-=courant*(flux>=0.?p:pn);
  dO-=courant*(flux>=0.?o:texelFetch(oilIn,q,0));
  dW-=courant*(flux>=0.?w:texelFetch(waterIn,q,0));
  dv-=flux;
  if(flux<0.)df-=flux*(texelFetch(filmIn,q,0)-film);
 }
 phaseOut=p+dp;oilOut=o+dO;waterOut=w+dW;filmOut=film+df/max(vc+dv,1e-8);
}
