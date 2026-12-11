#version 330 core
// Persistent, dimensionless thin-water-film resistance between oil lenses.
// This is an interface-kinetics proxy, not a resolved lubrication film.
in vec2 uv;out vec2 resistanceOut;
uniform sampler2D phaseIn,historyIn;
uniform float drainage,load;
float oil(ivec2 c,ivec2 sz){vec4 p=texelFetch(phaseIn,clamp(c,ivec2(0),sz-1),0);return p.x/max(dot(p,vec4(1)),1e-8);}
void main(){
 ivec2 c=ivec2(gl_FragCoord.xy),sz=textureSize(phaseIn,0);
 vec4 p=texelFetch(phaseIn,c,0);p/=max(dot(p,vec4(1)),1e-8);
 float opposing=0.;
 for(int j=0;j<4;j++){
  ivec2 d=j==0?ivec2(1,0):j==1?ivec2(0,1):j==2?ivec2(1,1):ivec2(1,-1);
  // Detect two opposing oil-rich regions with a water-rich gap.
  float a=max(oil(c+d*2,sz),oil(c+d*3,sz));
  float b=max(oil(c-d*2,sz),oil(c-d*3,sz));
  opposing=max(opposing,min(a,b));
 }
 float gap=smoothstep(.35,.8,opposing)*smoothstep(.35,.7,p.y);
 float old=clamp(texelFetch(historyIn,c,0).r,0.,1.);
 float drain=.009*(1.+3.*clamp(abs(load),0.,1.))*clamp(drainage,0.,1.);
 // Replenishment away from the contact, slow thinning while compressed.
 resistanceOut=vec2(clamp(old+(1.-gap)*.06*(1.-old)-gap*drain,0.,1.),gap);
}
