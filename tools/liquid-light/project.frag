#version 330 core
in vec2 uv;out vec4 color;
uniform sampler2D liquid;uniform float aspect;uniform float zoom;uniform float density;uniform float time;uniform float grain;uniform float aperture;uniform int palette;
uniform int viewMode;uniform float feather;uniform float roundness;uniform float vignette;uniform float hotspot;uniform float bloom;uniform float wetEdge;uniform float sediment;uniform float bubbles;uniform vec2 layerOffset;uniform float layerScale;uniform float layerRotation;uniform float layerDensity;
uniform sampler2D materialPhase,materialOil,materialWater,materialFilm;
uniform sampler2D materialPhaseB,materialOilB,materialWaterB,materialFilmB;
uniform float materialDepth,materialEdge,glassGap,micrograin,opticsAmount,interferenceAmount;uniform int overlapMode,surfaceMode;
uniform sampler2D pigment;uniform int macroMode;uniform sampler2D bubbleLayer;uniform int dynamicBubbles;
uniform sampler2D liquidB;uniform float layer;uniform float ripple;uniform float wheel;uniform int mirror;uniform float opticalTime;
mat2 rot(float a){float c=cos(a),s=sin(a);return mat2(c,-s,s,c);}
float hash(vec2 p){return fract(sin(dot(p,vec2(127.1,311.7)))*43758.5453);}
float noise(vec2 p){vec2 i=floor(p),f=fract(p);f=f*f*(3.-2.*f);return mix(mix(hash(i),hash(i+vec2(1,0)),f.x),mix(hash(i+vec2(0,1)),hash(i+1.),f.x),f.y);}
vec3 projectDyes(sampler2D source,vec2 q,int dyePalette,float dyeDensity){
 q=clamp(q,vec2(.002),vec2(.998));vec4 state=texture(source,q);vec3 f=state.rgb;vec3 coverage=smoothstep(vec3(.32),vec3(.68),f);vec3 rim=exp(-abs(f-.5)*15.);vec3 ink0=vec3(.018,.28,.96),ink1=vec3(.98,.018,.045),ink2=vec3(.98,.72,.012);
 if(dyePalette==1){ink0=vec3(.015,.72,.95);ink1=vec3(.85,.024,.52);ink2=vec3(.97,.72,.006);}else if(dyePalette==2){ink0=vec3(.018,.075,.95);ink1=vec3(.98,.11,.015);ink2=vec3(.04,.91,.30);}else if(dyePalette==3){ink0=vec3(.04,.60,.90);ink1=vec3(.92,.10,.018);ink2=vec3(.93,.51,.015);}
 // Transmitted light through three independently moving optical layers.
 vec3 absorb=-log(ink0)*coverage.r-log(ink1)*coverage.g-log(ink2)*coverage.b;
 float thickness=.80+.25*noise(q*12.+7.)+.18*noise(q*40.);
 thickness+=sediment*(.48*noise(q*23.+19.)+.24*noise(q*95.)-.22);
 vec3 rgb=exp(-absorb*dyeDensity*thickness);
 vec3 dx=texture(source,q+vec2(.002,0.)).rgb-texture(source,q-vec2(.002,0.)).rgb;
 vec3 dy=texture(source,q+vec2(0.,.002)).rgb-texture(source,q-vec2(0.,.002)).rgb;
 float edge=dot(abs(dx)+abs(dy),vec3(.18));float spec=dot(max(dx+dy*.6,0.),vec3(.08));
 rgb*=exp(-dot(rim,vec3(.32,.33,.31))-.32*edge);rgb+=vec3(.20,.15,.07)*spec;
 rgb+=wetEdge*(vec3(.22,.16,.09)*dot(rim,vec3(1.))+vec3(.60,.48,.28)*spec);
 float bubble=smoothstep(.35,.65,state.a);float bubbleRim=exp(-abs(state.a-.5)*18.);
 rgb=mix(rgb,mix(rgb,vec3(1.,.88,.60),.32),bubble*.55);rgb*=1.-bubbleRim*.28;
 rgb+=vec3(.018,.014,.006)*dot(rim,vec3(1.));
 // Fine bubbles attached to the advected clear-liquid field, with a bright lip.
 vec2 cell=floor(q*145.);vec2 d=fract(q*145.)-.5;
 float h=hash(cell+37.);d-=.25*vec2(hash(cell+11.)-.5,hash(cell+23.)-.5);
 float rr=length(d);float br=.055+.16*hash(cell+71.);
 float micro=step(h,bubbles*.65)*smoothstep(.15,.55,state.a);
 float ring=exp(-abs(rr-br)*45.);float shine=ring*smoothstep(-.04,.07,-d.x-d.y);
 rgb*=1.-micro*ring*.30;rgb+=micro*shine*vec3(.22,.18,.11);
 return rgb;
}
// Transmitted illumination from a thin, lateral multi-material plate.
// Compatible pigments diffuse in the state; optical overlaps add absorption.
// Six overlapping spectral bands reconstructed from RGB optical depth.
// A positive, normalized response: illustrative broad-band optics, not measured dyes.
vec3 transmitted(vec3 od){
 vec3 primary=exp(-max(od,0.));
 vec3 inter=exp(-max(vec3(mix(od.r,od.g,.30),mix(od.g,od.b,.32),mix(od.b,od.r,.12)),0.));
 return .82*primary+.18*inter;
}
// Broadband, low-finesse Airy transmission approximation. Wavelength
// samples in nm; film thickness is an uncalibrated visual proxy.
vec3 filmTransmission(float thickness,float incidence){
 const vec3 lambda=vec3(620.,535.,460.);
 const vec3 bandwidth=vec3(35.,32.,28.);
 float path=3.14159265*2.*1.42*thickness*incidence;
 const float R=.035;
 const float finesse=4.*R/((1.-R)*(1.-R));
 vec3 a=sin(path/(lambda-bandwidth)),b=sin(path/lambda),c=sin(path/(lambda+bandwidth));
 return (1./(1.+finesse*a*a)+2./(1.+finesse*b*b)+1./(1.+finesse*c*c))*.25;
}
vec4 phaseFractions(sampler2D tex,vec2 q){vec4 p=max(texture(tex,q),0.);return p/max(dot(p,vec4(1)),1e-5);}
vec3 materialLight(sampler2D phaseTex,sampler2D oilTex,sampler2D waterTex,sampler2D filmTex,vec2 q,float depth){
 q=clamp(q,vec2(.001),vec2(.999));
 vec4 raw=max(texture(phaseTex,q),0.);vec4 ph=raw/max(dot(raw,vec4(1)),1e-5);
 vec2 d=1./vec2(textureSize(phaseTex,0));
 vec4 dx=phaseFractions(phaseTex,q+vec2(d.x,0))-phaseFractions(phaseTex,q-vec2(d.x,0));
 vec4 dy=phaseFractions(phaseTex,q+vec2(0,d.y))-phaseFractions(phaseTex,q-vec2(0,d.y));
 float interfaceStrength=clamp(.47*(length(dx)+length(dy)),0.,1.);
 // Refraction is a local coordinate shift; it is not diffuse sphere lighting.
 vec2 grad=vec2(dx.x-dx.y,dy.x-dy.y);
 vec4 film=texture(filmTex,q);
 vec2 slope=vec2(texture(filmTex,q+vec2(d.x,0)).x-texture(filmTex,q-vec2(d.x,0)).x,texture(filmTex,q+vec2(0,d.y)).x-texture(filmTex,q-vec2(0,d.y)).x);
 // Air has a stronger refractive-index discontinuity than adjacent dyes.
 vec2 airSlope=vec2(dx.w,dy.w);
 vec2 q2=clamp(q+(grad*.0014+slope*.0025+opticsAmount*airSlope*.0032)*materialEdge,vec2(.001),vec2(.999));
 vec4 o=texture(oilTex,q2),w=texture(waterTex,q2);
 ph=max(texture(phaseTex,q2),0.);float localVolume=max(dot(ph,vec4(1)),1e-5);ph/=localVolume;o/=localVolume;w/=localVolume;film=texture(filmTex,q2);
 float fine=noise(q*215.+noise(q*41.)*5.);float coarse=noise(q*18.+noise(q*8.)*3.);
 float mottling=.48+.34*coarse+.18*noise(q*63.+11.)+.12*fine;
 float oilThickness=film.x*glassGap*clamp(localVolume,.65,1.35)*(.57+.57*mottling);
 float waterThickness=film.y*glassGap*clamp(localVolume,.65,1.35)*(.60+.49*mottling);
 vec3 absorb=(o.rgb*oilThickness+w.rgb*waterThickness)*depth;
 // Clear oil/void show the underlying illumination, while the intervening
 // meniscus can absorb or refract it. No arbitrary white stroke.
 vec3 lamp=vec3(.92,.96,1.)*(.87+.13*noise(q*8.+15.));
 // A weak dyed backing filter is visible through clear and air regions.
 vec3 backing=mix(vec3(2.8,1.3,.16),vec3(.65,.15,1.2),noise(q*22.+7.));
 absorb+=backing*(ph.z*.85+ph.w*.45);
 // Subpixel areas of immiscible films transmit independently. Absorption
 // is summed only for local halo overlap; don't invent a dark mixed pigment.
 float particles=clamp(o.a/max(ph.x,.0001),0.,1.);
 vec3 od=clamp(o.rgb/max(ph.x,.0001),0.,12.)*oilThickness*depth;
 od+=vec3(particles*micrograin*.85)*oilThickness;
 vec3 wd=clamp(w.rgb/max(ph.y,.0001),0.,12.)*waterThickness*depth;
 // A neutral extinction term reduces clipping in dense saturated films.
 wd+=vec3(.09*micrograin*waterThickness*fine);
 float permeability=clamp(w.a/max(ph.y,.0001),0.,1.);
 // Keep concentrations derived from the unmodified coverage. Only the
 // optical subpixel weighting of immiscible interfaces is reconstructed.
 // Halo regions remain soft; same-carrier concentration gradients are untouched.
 float sharp=1.+.85*materialEdge*(1.-permeability);
 vec4 opticalCoverage=pow(ph,vec4(sharp));
 opticalCoverage/=max(dot(opticalCoverage,vec4(1.)),1e-5);
 // Distinguish transparent displacement from actual gas. Gas exposes
 // a residual wetting film; a clear liquid retains a thicker dyed layer.
 vec3 clearLight=exp(-backing*.85),airLight=exp(-backing*.45)*.68;
 if(opticsAmount>.001){
  float wet=clamp(film.w,0.,1.);
  vec3 residual=clamp(o.rgb+w.rgb,vec3(0.),vec3(5.));
  vec3 tint=mix(vec3(.08,.14,.24),backing*.24,.25+.35*wet);
  vec3 clearFilm=transmitted(tint+residual*(.17+.28*wet)*depth);
  vec3 airFilm=transmitted(tint*.55+residual*(.045+.15*wet)*depth);
  // A refracted background is still a transmissive film, not white paint.
  clearLight=mix(clearLight,clearFilm,opticsAmount);
  airLight=mix(airLight,airFilm*(.84+.12*wet),opticsAmount);
 }
 vec3 lateral=opticalCoverage.x*transmitted(od)+opticalCoverage.y*transmitted(wd)+opticalCoverage.z*clearLight+opticalCoverage.w*airLight;
 vec3 rgb=lamp*mix(lateral,transmitted(absorb),permeability*.65);
 // Variable wetting and thickness determine whether an interface is
 // dark, nearly invisible or a thin translucent fringe.
 float incompatible=interfaceStrength*(1.-.85*permeability);
 float ridge=clamp(length(slope)*3.0,0.,1.);
 float edgeDepth=materialEdge*(.19+.83*coarse+.72*ridge)*(1.-.52*film.w);
 rgb*=exp(-incompatible*edgeDepth);
 float thinFilm=incompatible*ridge*.055*materialEdge*(.2+.8*fine);
 rgb+=lamp*exp(-absorb*.65)*thinFilm;
 if(opticsAmount>.001){
  // Directional meniscus transmission, not a painted white circle.
  // Emulsion scattering is confined to mixed subpixel carrier coverage.
  float emulsion=4.*ph.x*ph.y*(1.-permeability);
  float airRim=clamp(length(airSlope)*1.6,0.,1.);
  vec2 meniscusNormal=airSlope/max(length(airSlope),1e-5);
  float airSide=clamp(dot(meniscusNormal,normalize(vec2(-.65,.76))),-1.,1.);
  float wetting=clamp(film.w,0.,1.);
  float shadow=airRim*(.10+.26*max(-airSide,0.))*(1.-.55*wetting);
  float glint=airRim*pow(max(airSide,0.),2.5)*(.035+.13*ridge);
  float scattering=emulsion*(.04+.09*fine)*(.3+.7*wetting);
  // Bright/dark asymmetry follows the same interface normal; broad
  // neutral outlines and arbitrary specular circles are avoided.
  float wetRim=interfaceStrength*ridge*wetting*(1.-permeability);
  rgb*=exp(-opticsAmount*(shadow+scattering+.10*wetRim));
  rgb+=opticsAmount*lamp*exp(-absorb*.42)*(glint+scattering*.32);
 }
 if(interferenceAmount>.001){
  // Only transparent/air menisci receive this effect; do not paint
  // rainbow contours onto ordinary pigment-to-pigment boundaries.
  float transparent=clamp(ph.z+ph.w,0.,1.);
  float rim=clamp(length(vec2(dx.z+dx.w,dy.z+dy.w)),0.,1.);
  float mask=rim*smoothstep(.04,.3,transparent)*smoothstep(.08,.4,1.-transparent);
  float thickness=85.+650.*clamp(.65*film.w+.21*film.x+.14*film.y,0.,1.);
  float incidence=inversesqrt(1.+16.*dot(slope,slope));
  rgb*=mix(vec3(1.),filmTransmission(thickness,incidence),clamp(interferenceAmount,0.,1.)*mask);
 }
 return rgb;
}
// Artistic film-print emulations, not measured historical stock curves.
// Applied after liquid optics, before the aperture: no simulation reset.
uniform int filmLook;
uniform float filmAmount;
vec3 filmGrade(vec3 c){
 if(filmLook==0||filmAmount<=0.)return c;
 c=clamp(c,0.,1.4);
 float y=dot(c,vec3(.2126,.7152,.0722));
 vec3 base=c;vec3 shadow=vec3(0),highlight=vec3(1);
 float sat=1.,gamma=1.,lift=0.;
 if(filmLook==1){ // Burnt amber / petroleum blue
  base=vec3(.94*c.r+.09*c.g,.70*c.g+.16*c.r,.72*c.b+.06*c.g);
  shadow=vec3(.035,.065,.060);highlight=vec3(1.08,.88,.62);sat=.91;gamma=1.10;lift=.012;
 }else if(filmLook==2){ // Faded reversal
  base=vec3(.91*c.r+.06*c.b,.91*c.g+.05*c.r,.83*c.b+.09*c.r);
  shadow=vec3(.11,.072,.062);highlight=vec3(1.,.94,.83);sat=.75;gamma=.94;lift=.035;
 }else if(filmLook==3){ // Crimson / oxidised cyan
  base=vec3(1.03*c.r+.035*c.g,.85*c.g+.07*c.b,.79*c.b+.12*c.g);
  shadow=vec3(.048,.020,.030);highlight=vec3(1.10,.92,.78);sat=1.08;gamma=1.18;lift=.008;
 }else if(filmLook==4){ // Tobacco / moss
  base=vec3(.83*c.r+.22*c.g,.77*c.g+.16*c.r,.56*c.b+.09*c.g);
  shadow=vec3(.065,.049,.027);highlight=vec3(1.02,.92,.65);sat=.76;gamma=1.12;lift=.018;
 }else if(filmLook==5){ // Aged violet / dusty rose
  base=vec3(.94*c.r+.10*c.b,.76*c.g+.09*c.r,.89*c.b+.07*c.r);
  shadow=vec3(.065,.035,.075);highlight=vec3(1.02,.85,.91);sat=.83;gamma=1.02;lift=.025;
 }else{ // Warm silver / muted blue
  base=mix(vec3(y),c,.28);shadow=vec3(.026,.039,.056);highlight=vec3(1.05,.97,.85);sat=.8;gamma=1.16;lift=.012;
 }
 base=mix(vec3(dot(base,vec3(.2126,.7152,.0722))),base,sat);
 base=pow(max(base,0.),vec3(gamma));
 base=base*highlight+shadow*pow(max(1.-clamp(y,0.,1.),0.),2.)+lift;
 base=base/(1.+.12*max(base-vec3(.7),0.));
 return mix(c,base,clamp(filmAmount,0.,1.));
}
uniform sampler2D videoTex;uniform float videoAmount;uniform int videoMode;
void main(){
 // Surface 0: combined, 1: plate A, 2: plate B, 3: A/B, 4: A/B/combined.
 // The packed layouts are intended for an external multi-output compositor.
 vec2 localUV=uv;float localAspect=aspect;int solo=surfaceMode;
 if(surfaceMode>=3){
  float tiles=surfaceMode==3?2.:3.;
  float tile=min(floor(uv.x*tiles),tiles-1.);
  localUV.x=uv.x*tiles-tile;localAspect=aspect/tiles;
  solo=tile<.5?1:tile<1.5?2:0;
 }
 if(macroMode!=2)solo=0;
 vec2 screen=(localUV-.5)*2.;vec2 metric=screen*vec2(localAspect,1.);float radius=length(metric);
 // Aperture is independent of lens zoom. Full-frame samples the entire plate
 // with aspect-preserving cover, without clamped streaks at the edges.
 float fit=max(localAspect,1.);vec2 p=viewMode==0?metric/zoom:metric/(fit*max(zoom,1.));
 vec2 glass=p;float t=opticalTime;
 if(mirror>0){float a=atan(p.y,p.x)+t*.045;float sector=6.2831853/float(mirror==1?4:6);a=abs(mod(a+sector*.5,sector)-sector*.5);glass=length(p)*vec2(cos(a),sin(a));}
 // Emulate moving, irregular glass refraction; no change to the liquid state.
 glass+=ripple*.045*vec2(sin(glass.y*18.+glass.x*4.+t*.73),cos(glass.x*16.-glass.y*3.-t*.56));
 vec2 q=glass*(viewMode==0?.39:.46)+.5;vec3 rgb;
 if(macroMode==2){
  if(solo==2)rgb=materialLight(materialPhaseB,materialOilB,materialWaterB,materialFilmB,q,layerDensity);
  else rgb=materialLight(materialPhase,materialOil,materialWater,materialFilm,q,materialDepth);
 }else{
  rgb=projectDyes(liquid,q,palette,density);
  vec4 ink=texture(pigment,clamp(q,vec2(.002),vec2(.998)));vec3 inkLight=exp(-ink.rgb);
  rgb=macroMode==1?inkLight:rgb*mix(vec3(1.),inkLight,clamp(ink.a,0.,1.));
  if(macroMode==1&&dynamicBubbles!=0){vec4 b=texture(bubbleLayer,clamp(q,vec2(.002),vec2(.998)));float visibility=1.-.72*clamp(ink.a,0.,1.);rgb=rgb*(1.-b.a*visibility)+b.rgb*visibility;}
 }
 // A second, independently evolving plate projected at an offset.
 if(layer>.001&&macroMode!=2){vec2 b=rot(layerRotation+t*.028)*glass*.34/max(layerScale,.2)+.5+layerOffset;vec3 other=projectDyes(liquidB,b,(palette+1)%4,layerDensity);
  float maskB=1.-smoothstep(.72,1.15,length(glass+vec2(.16,-.10)));
  rgb=mix(rgb,1.-(1.-rgb)*(1.-other*.75),layer*maskB*.80);
 }
 if(layer>.001&&macroMode==2&&solo==0){
  vec2 b=rot(layerRotation+t*.028)*glass*.39/max(layerScale,.2)+.5+layerOffset;
  float maskB=1.-smoothstep(.72,1.15,length(glass+vec2(.16,-.10)));
  float a=clamp(layer*maskB,0.,1.);
  vec3 other=materialLight(materialPhaseB,materialOilB,materialWaterB,materialFilmB,b,layerDensity);
  // Serial filters multiply transmission; separate projectors add irradiance.
  if(overlapMode==0)rgb*=mix(vec3(1.),other,a);
  else rgb=(rgb+a*other)/(1.+.45*a);
 }
 // Segmented translucent filters, on a separate motorised wheel.
 if(wheel>.001){float a=atan(p.y+.12,p.x-.16)-t*.14;float k=(a/6.2831853+.5)*6.;vec3 filterColor=.48+.52*cos(6.2831853*(floor(k+.5)/6.+vec3(0.,.333,.667)));rgb*=mix(vec3(1.),max(filterColor,vec3(.16)),wheel);}
 rgb*=mix(vec3(1.,.94,.76),vec3(1.,.99,1.),float(macroMode!=0))*(.96+.04*sin(time*2.3));
 rgb*=1.+hotspot*.45*exp(-dot(metric,metric)*2.1);
 // Optical halation approximation: soft bright-pool spill, not a screen-wide neon glow.
 if(bloom>.001&&macroMode==0){vec3 spill=vec3(0.);vec2 d=vec2(.008);spill+=projectDyes(liquid,q+vec2(d.x,0),palette,density);spill+=projectDyes(liquid,q-vec2(d.x,0),palette,density);spill+=projectDyes(liquid,q+vec2(0,d.y),palette,density);spill+=projectDyes(liquid,q-vec2(0,d.y),palette,density);rgb+=max(spill*.25-vec3(.52),0.)*bloom*.38;}
 float g=(hash(gl_FragCoord.xy+floor(time*24.)*19.)-.5)*grain;
 if(macroMode!=0){
  // Projector/film response in linear light: deep blacks and a gentle shoulder.
  rgb=max(rgb,vec3(0.));rgb=rgb*(1.17/(1.+.17*rgb));
  if(macroMode==2){
   // Bright transmissive pools and deep blacks: reference-inspired film
   // response, with a soft shoulder above the bright end of the range.
   rgb=pow(max(rgb,0.),vec3(.78));
   vec3 legacy=rgb*1.48/(1.+.20*rgb);
   float peak=max(rgb.r,max(rgb.g,rgb.b));
   // Common shoulder preserves pigment hue rather than clipping channels independently.
   vec3 photographic=rgb*(1.42/(1.+.48*peak));
   rgb=mix(legacy,photographic,opticsAmount);
  }else rgb=pow(rgb,vec3(.80));
  rgb+=g*.38*sqrt(max(rgb,vec3(.003)));
 }else rgb=pow(max(rgb,0.),vec3(.72))+g;
 // Video is an independent light source, not a dye.
 if(videoAmount>.001){
  vec3 video=texture(videoTex,vec2(localUV.x,1.-localUV.y)).rgb;
  float transmission=clamp(dot(rgb,vec3(.2126,.7152,.0722)),0.,1.);
  vec3 light=pow(video,vec3(2.2)),liquidLight=pow(max(rgb,0.),vec3(2.2));
  if(videoMode==0)rgb=mix(rgb,pow(light*liquidLight,vec3(1./2.2)),videoAmount);
  else if(videoMode==1)rgb=mix(rgb,video,transmission*videoAmount);
  else rgb=pow(max(liquidLight+light*videoAmount*.65,0.),vec3(1./2.2));
 }
 rgb=filmGrade(rgb);
 // Very fine projected film grain, never a texture baked into the pigment.
 if(filmLook>0){float frame=floor(time*24.);float g2=hash(gl_FragCoord.xy+vec2(frame*31.7,frame*13.9))-.5;
  rgb+=g2*.026*filmAmount*sqrt(clamp(dot(rgb,vec3(.2126,.7152,.0722)),.02,1.));}
 float falloff=1.-vignette*.55*smoothstep(.15,1.35,length(screen));
 float soft=max(feather,.002);float mask=1.;
 if(viewMode==0)mask=1.-smoothstep(1.-soft,1.,radius);
 else if(viewMode==2){float rr=clamp(roundness,.02,.48);vec2 d=abs(screen)-vec2(1.-rr);float sd=length(max(d,0.))+min(max(d.x,d.y),0.)-rr;mask=1.-smoothstep(-soft,0.,sd);}
 color=vec4(clamp(rgb*falloff*mask,0.,1.),1.);
}
