#version 330 core
// Conservative four-phase contact reconstruction. Each face swaps equal
// carrier volumes; all pigment and tracer mass follows its donor carrier.
in vec2 uv;
layout(location=0) out vec4 phaseOut;
layout(location=1) out vec4 oilOut;
layout(location=2) out vec4 waterOut;
layout(location=3) out vec4 filmOut;
uniform sampler2D phaseIn,oilIn,waterIn,filmIn;
uniform float strength;
void main(){
 ivec2 c=ivec2(gl_FragCoord.xy),sz=textureSize(phaseIn,0);
 vec4 p=texelFetch(phaseIn,c,0),o=texelFetch(oilIn,c,0),w=texelFetch(waterIn,c,0);
 vec4 dp=vec4(0),dO=vec4(0),dW=vec4(0);
 float total=max(dot(p,vec4(1)),1e-8);
 vec4 a=p/total;
 vec4 oc=o/max(p.x,1e-8),wc=w/max(p.y,1e-8);
 float h=clamp(wc.a,0.,1.);
 for(int j=0;j<4;j++){
  ivec2 d=j==0?ivec2(1,0):j==1?ivec2(-1,0):j==2?ivec2(0,1):ivec2(0,-1);
  ivec2 q=c+d;
  if(any(lessThan(q,ivec2(0)))||any(greaterThanEqual(q,sz)))continue;
  vec4 pn=texelFetch(phaseIn,q,0),on=texelFetch(oilIn,q,0),wn=texelFetch(waterIn,q,0);
  vec4 b=pn/max(dot(pn,vec4(1)),1e-8);
  vec4 ncO=on/max(pn.x,1e-8),ncW=wn/max(pn.y,1e-8);
  float halo=clamp(.5*(h+ncW.a),0.,1.);
  for(int k=0;k<4;k++)for(int l=k+1;l<4;l++){
   float drive=(a[k]-b[k])-(a[l]-b[l]);
   // Weak gradients are left alone; only sharpen established contacts.
   float rate=.045*clamp(strength,0.,1.)*smoothstep(.10,.85,abs(drive));
   if(k==0&&l==1)rate*=1.-.92*halo;
   float x=drive>=0.?rate*min(p[l],pn[k]):-rate*min(p[k],pn[l]);
   dp[k]+=x;dp[l]-=x;
   if(k==0)dO+=x*(x>=0.?ncO:oc);
   if(k==1)dW+=x*(x>=0.?ncW:wc);
   if(l==1)dW-=x*(x<=0.?ncW:wc);
  }
 }
 // Max outgoing per carrier: 4 faces x 3 partners x .045 = .54.
 // No clamp/renormalization is needed for valid nonnegative input.
 phaseOut=p+dp;oilOut=o+dO;waterOut=w+dW;
 filmOut=texelFetch(filmIn,c,0);
}
