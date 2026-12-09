#version 330 core
in vec2 uv;out vec4 color;
uniform sampler2D liquid;uniform float aspect;uniform float zoom;uniform float density;uniform float time;uniform float grain;uniform float aperture;uniform int palette;
uniform sampler2D liquidB;uniform float layer;uniform float ripple;uniform float wheel;uniform int mirror;uniform float opticalTime;
mat2 rot(float a){float c=cos(a),s=sin(a);return mat2(c,-s,s,c);}
float hash(vec2 p){return fract(sin(dot(p,vec2(127.1,311.7)))*43758.5453);}
float noise(vec2 p){vec2 i=floor(p),f=fract(p);f=f*f*(3.-2.*f);return mix(mix(hash(i),hash(i+vec2(1,0)),f.x),mix(hash(i+vec2(0,1)),hash(i+1.),f.x),f.y);}
vec3 projectDyes(sampler2D source,vec2 q,int dyePalette){
 q=clamp(q,vec2(.002),vec2(.998));vec4 state=texture(source,q);vec3 f=state.rgb;vec3 coverage=smoothstep(vec3(.32),vec3(.68),f);vec3 rim=exp(-abs(f-.5)*15.);vec3 ink0=vec3(.018,.28,.96),ink1=vec3(.98,.018,.045),ink2=vec3(.98,.72,.012);
 if(dyePalette==1){ink0=vec3(.015,.72,.95);ink1=vec3(.85,.024,.52);ink2=vec3(.97,.72,.006);}else if(dyePalette==2){ink0=vec3(.018,.075,.95);ink1=vec3(.98,.11,.015);ink2=vec3(.04,.91,.30);}else if(dyePalette==3){ink0=vec3(.04,.60,.90);ink1=vec3(.92,.10,.018);ink2=vec3(.93,.51,.015);}
 // Transmitted light through three independently moving optical layers.
 vec3 absorb=-log(ink0)*coverage.r-log(ink1)*coverage.g-log(ink2)*coverage.b;
 float thickness=.80+.25*noise(q*12.+7.)+.18*noise(q*40.);
 vec3 rgb=exp(-absorb*density*thickness);
 vec3 dx=texture(source,q+vec2(.002,0.)).rgb-texture(source,q-vec2(.002,0.)).rgb;
 vec3 dy=texture(source,q+vec2(0.,.002)).rgb-texture(source,q-vec2(0.,.002)).rgb;
 float edge=dot(abs(dx)+abs(dy),vec3(.18));float spec=dot(max(dx+dy*.6,0.),vec3(.08));
 rgb*=exp(-dot(rim,vec3(.32,.33,.31))-.32*edge);rgb+=vec3(.20,.15,.07)*spec;
 float bubble=smoothstep(.35,.65,state.a);float bubbleRim=exp(-abs(state.a-.5)*18.);
 rgb=mix(rgb,mix(rgb,vec3(1.,.88,.60),.32),bubble*.55);rgb*=1.-bubbleRim*.28;
 rgb+=vec3(.018,.014,.006)*dot(rim,vec3(1.));
 return rgb;
}
void main(){
 vec2 p=(uv-.5)*vec2(aspect,1.)*2./zoom;float radius=length(p);
 vec2 glass=p;float t=opticalTime;
 if(mirror>0){float a=atan(p.y,p.x)+t*.045;float sector=6.2831853/float(mirror==1?4:6);a=abs(mod(a+sector*.5,sector)-sector*.5);glass=radius*vec2(cos(a),sin(a));}
 // Emulate moving, irregular glass refraction; no change to the liquid state.
 glass+=ripple*.045*vec2(sin(glass.y*18.+glass.x*4.+t*.73),cos(glass.x*16.-glass.y*3.-t*.56));
 vec2 q=glass*.39+.5;vec3 rgb=projectDyes(liquid,q,palette);
 // A second, independently evolving plate projected at an offset.
 if(layer>.001){vec2 b=rot(.36+t*.028)*glass*.34+.5+vec2(.07,-.04);vec3 other=projectDyes(liquidB,b,(palette+1)%4);
  float maskB=1.-smoothstep(.72,1.15,length(glass+vec2(.16,-.10)));
  rgb=mix(rgb,1.-(1.-rgb)*(1.-other*.75),layer*maskB*.80);
 }
 // Segmented translucent filters, on a separate motorised wheel.
 if(wheel>.001){float a=atan(p.y+.12,p.x-.16)-t*.14;float k=(a/6.2831853+.5)*6.;vec3 filterColor=.48+.52*cos(6.2831853*(floor(k+.5)/6.+vec3(0.,.333,.667)));rgb*=mix(vec3(1.),max(filterColor,vec3(.16)),wheel);}
 rgb*=vec3(1.,.94,.76)*(.96+.04*sin(time*2.3));
 float g=(hash(gl_FragCoord.xy+floor(time*24.)*19.)-.5)*grain;
 rgb=pow(max(rgb,0.),vec3(.72))+g;
 float falloff=1.-.24*smoothstep(.15,1.22,radius);
 float mask=mix(1.,1.-smoothstep(.985,1.005,radius),aperture);
 color=vec4(clamp(rgb*falloff*mask,0.,1.),1.);
}
