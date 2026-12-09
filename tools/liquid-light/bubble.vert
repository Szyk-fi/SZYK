#version 330 core
uniform sampler2D bubbleData;
out vec2 local;out vec2 plateUV;flat out float tint;flat out float contact;flat out float size;
void main(){
 vec4 a=texelFetch(bubbleData,ivec2(gl_InstanceID*2,0),0);
 vec4 b=texelFetch(bubbleData,ivec2(gl_InstanceID*2+1,0),0);
 vec2 p=vec2(float(gl_VertexID&1),float((gl_VertexID>>1)&1))*2.-1.;
 local=p*1.14;float squash=1.-clamp(b.x,0.,.34);
 vec2 stretch=vec2(squash,1./squash);
 float c=cos(a.w),s=sin(a.w);mat2 rot=mat2(c,s,-s,c);
 plateUV=a.xy+rot*(local*stretch*a.z);
 tint=b.y;contact=b.z;size=a.z;
 gl_Position=vec4(plateUV*2.-1.,0.,1.);
}
