#version 330 core
in vec2 local;in vec2 plateUV;flat in float tint;flat in float contact;
out vec4 color;
uniform sampler2D pigment;
uniform float time;
float hash(vec2 p){return fract(sin(dot(p,vec2(127.1,311.7)))*43758.5453);}
float noise(vec2 p){vec2 i=floor(p),f=fract(p);f=f*f*(3.-2.*f);return mix(mix(hash(i),hash(i+vec2(1,0)),f.x),mix(hash(i+vec2(0,1)),hash(i+1.),f.x),f.y);}
void main(){
 float r=length(local);float aa=max(fwidth(r),.012);
 if(r>1.10+aa)discard;
 float z=sqrt(max(0.,1.-min(r*r,1.)));
 vec3 n=normalize(vec3(local,z+.001));
 vec3 l=normalize(vec3(-.6,.65,.9));
 float spec=pow(max(dot(n,normalize(l+vec3(0,0,1))),0.),44.);
 float fres=pow(1.-z,2.);
 float lip=exp(-pow((r-.91)/max(.045,aa),2.));
 float crescent=lip*(.22+.78*smoothstep(-.35,.8,dot(n.xy,normalize(vec2(.65,-.75)))));
 vec2 shift=local*(.005+.012*z);
 vec4 behind=texture(pigment,clamp(plateUV-shift,vec2(.001),vec2(.999)));
 vec3 transmitted=exp(-behind.rgb);
 float marbling=.38+.62*noise(plateUV*125.+tint*30.);
 vec3 ink=mix(vec3(.006,.026,.55),vec3(.02,.90,.63),pow(tint,1.65));
 vec3 rgb=ink*(.16+.50*marbling+.18*z);
 rgb+=transmitted*(.13+.16*z)*vec3(.25,.68,.85);
 rgb+=crescent*mix(vec3(.035,.38,.97),vec3(.28,1.,.72),tint)*.82;
 rgb+=spec*vec3(.77,.94,1.)*.85;
 rgb+=fres*vec3(.012,.036,.10);
 rgb*=1.-.91*smoothstep(.94,1.015,r);
 // Dark film and the thin bright arc are maintained independently of advection.
 float cover=1.-smoothstep(1.-aa,1.+aa,r);
 float film=exp(-pow((r-1.025)/max(.025,aa),2.))*.65;
 float alpha=max(cover,film);
 color=vec4(clamp(rgb,0.,1.)*cover,alpha);
}
