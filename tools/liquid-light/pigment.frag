#version 330 core
// In-plane pigment drift in oil, without transporting the liquid itself.
// A reduced suspension model: RGB optical mass moves; carrier, wetting,
// and particle-mobility tracer stay fixed. Closed, equal-and-opposite faces.
in vec2 uv;
layout(location=0) out vec4 phaseOut;
layout(location=1) out vec4 oilOut;
layout(location=2) out vec4 waterOut;
layout(location=3) out vec4 filmOut;
uniform sampler2D phaseIn,oilIn,waterIn,filmIn;
uniform float settling;
uniform vec2 gravity;
void main(){
 ivec2 c=ivec2(gl_FragCoord.xy),sz=textureSize(phaseIn,0);
 vec4 p=texelFetch(phaseIn,c,0),o=texelFetch(oilIn,c,0);
 vec3 delta=vec3(0);
 float g=clamp(settling,0.,1.);
 vec2 axis=gravity/max(1.,length(gravity));
 float here=o.a/max(p.x,1e-8);
 for(int j=0;j<4;j++){
  ivec2 d=j==0?ivec2(1,0):j==1?ivec2(-1,0):j==2?ivec2(0,1):ivec2(0,-1),q=c+d;
  if(any(lessThan(q,ivec2(0)))||any(greaterThanEqual(q,sz)))continue;
  vec4 pn=texelFetch(phaseIn,q,0),on=texelFetch(oilIn,q,0);
  float connection=min(p.x,pn.x);
  if(connection<=1e-8)continue;
  // More concentrated suspension tracer gives greater drift mobility.
  float suspended=clamp(.5*(here+on.a/max(pn.x,1e-8)),0.,1.);
  float rate=.055*g*suspended*dot(axis,vec2(d));
  vec3 oc=o.rgb/max(p.x,1e-8),nc=on.rgb/max(pn.x,1e-8);
  // Weak counter-diffusion reduces pile-up. Receiver room is shared
  // equally across four faces; an already dense cell cannot gain more.
  vec3 flux=connection*(rate*(rate>=0.?oc:nc)+.012*g*suspended*(oc-nc));
  vec3 forward=.25*min(o.rgb,max(vec3(12.*pn.x)-on.rgb,0.));
  vec3 backward=.25*min(on.rgb,max(vec3(12.*p.x)-o.rgb,0.));
  delta-=clamp(flux,-backward,forward);
 }
 // Per-face donor and receiver bounds preserve nonnegative mass.
 phaseOut=p;oilOut=vec4(o.rgb+delta,o.a);
 waterOut=texelFetch(waterIn,c,0);filmOut=texelFetch(filmIn,c,0);
}
