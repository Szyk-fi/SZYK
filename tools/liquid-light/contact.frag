#version 330 core
// Bounded equal-volume exchanges; curvature mode is a reduced phase-field
// chemical-potential relaxation, not calibrated hydrodynamic coalescence.
in vec2 uv;
layout(location=0) out vec4 phaseOut;
layout(location=1) out vec4 oilOut;
layout(location=2) out vec4 waterOut;
layout(location=3) out vec4 filmOut;
uniform sampler2D phaseIn,oilIn,waterIn,filmIn;
uniform float strength,rounding,drainage;
uniform sampler2D drainHistory;
vec4 fractionAt(ivec2 c,ivec2 sz){vec4 p=texelFetch(phaseIn,clamp(c,ivec2(0),sz-1),0);return p/max(dot(p,vec4(1)),1e-8);}
vec4 chemical(ivec2 c,ivec2 sz,vec4 a){
 vec4 lap=fractionAt(c+ivec2(1,0),sz)+fractionAt(c-ivec2(1,0),sz)+fractionAt(c+ivec2(0,1),sz)+fractionAt(c-ivec2(0,1),sz)-4.*a;
 return 2.*a*(1.-a)*(1.-2.*a)-.5*lap;
}
void main(){
 ivec2 c=ivec2(gl_FragCoord.xy),sz=textureSize(phaseIn,0);
 vec4 p=texelFetch(phaseIn,c,0),o=texelFetch(oilIn,c,0),w=texelFetch(waterIn,c,0);
 vec4 dp=vec4(0),dO=vec4(0),dW=vec4(0);
 vec4 a=p/max(dot(p,vec4(1)),1e-8);
 float blend=clamp(rounding,0.,1.);
 vec4 mu=vec4(0);if(blend>0.)mu=chemical(c,sz,a);
 vec4 oc=o/max(p.x,1e-8),wc=w/max(p.y,1e-8);
 float h=clamp(wc.a,0.,1.);
 for(int j=0;j<4;j++){
  ivec2 d=j==0?ivec2(1,0):j==1?ivec2(-1,0):j==2?ivec2(0,1):ivec2(0,-1);
  ivec2 q=c+d;
  if(any(lessThan(q,ivec2(0)))||any(greaterThanEqual(q,sz)))continue;
  vec4 pn=texelFetch(phaseIn,q,0),on=texelFetch(oilIn,q,0),wn=texelFetch(waterIn,q,0);
  vec4 b=pn/max(dot(pn,vec4(1)),1e-8);
  vec4 dm=vec4(0);if(blend>0.)dm=chemical(q,sz,b)-mu;
  vec4 ncO=on/max(pn.x,1e-8),ncW=wn/max(pn.y,1e-8);
  float halo=clamp(.5*(h+ncW.a),0.,1.);
  for(int k=0;k<4;k++)for(int l=k+1;l<4;l++){
   float drive=(a[k]-b[k])-(a[l]-b[l]);
   float sharpen=.045*clamp(strength,0.,1.)*sign(drive)*smoothstep(.10,.85,abs(drive));
   float curve=.075*clamp(dm[k]-dm[l],-1.,1.);
   float rate=mix(sharpen,curve,blend);
   if(k==0&&l==1){
    rate*=1.-.92*halo;
    if(drainage>0.){
     // The water donor is the same cell in both face orientations.
     // Suppress exchange only in the detected thin-film region.
     vec2 film=texelFetch(drainHistory,rate>=0.?c:q,0).rg;
     rate*=1.-clamp(drainage,0.,1.)*clamp(film.x*film.y,0.,1.);
    }
   }
   float x=rate>=0.?rate*min(p[l],pn[k]):rate*min(p[k],pn[l]);
   dp[k]+=x;dp[l]-=x;
   if(k==0)dO+=x*(x>=0.?ncO:oc);
   if(k==1)dW+=x*(x>=0.?ncW:wc);
   if(l==1)dW-=x*(x<=0.?ncW:wc);
  }
 }
 // Maximum outgoing fraction per carrier: 4*3*.075=.90.
 phaseOut=p+dp;oilOut=o+dO;waterOut=w+dW;
 filmOut=texelFetch(filmIn,c,0);
}
