#version 330 core
// Three persistent targets: carrier coverage, oil optical mass, water optical mass.
// Carrier coverage: oil, water/glycerin, clear immiscible pocket, gas/void.
// Optical mass: RGB absorption * coverage; alpha carries local halo permeability.
in vec2 uv;
layout(location=0) out vec4 phaseOut;
layout(location=1) out vec4 oilOut;
layout(location=2) out vec4 waterOut;
layout(location=3) out vec4 filmOut;
uniform sampler2D filmIn,darcyVelocity;
uniform int physicalFlow;
uniform float filmMobility,fingering,marangoni,filament,micrograin,capillary,naturalInit,detailTransport,dishDensity;
uniform sampler2D phaseIn,oilIn,waterIn;
uniform int reset,drip,carrier,recipe;
uniform float time,seed,speed,viscosity,tension,diffusion,bleed,branching,spread,radius,pressure;
uniform vec2 center,pressCenter,texel;
uniform vec3 dye;
float hash(vec2 p){return fract(sin(dot(p,vec2(127.1,311.7)))*43758.5453);}
float n(vec2 p){vec2 i=floor(p),f=fract(p);f=f*f*(3.-2.*f);return mix(mix(hash(i),hash(i+vec2(1,0)),f.x),mix(hash(i+vec2(0,1)),hash(i+1.),f.x),f.y);}
float fb(vec2 p){return .55*n(p)+.28*n(p*2.03+17.)+.12*n(p*4.11+31.)+.05*n(p*8.21+51.);}
float pockets(vec2 p,float scale,float salt){
 vec2 q=p*scale,id=floor(q);float d=10.;
 for(int y=-1;y<=1;y++)for(int x=-1;x<=1;x++){
  vec2 c=id+vec2(x,y);float h=hash(c+salt);vec2 v=q-c-.5-.65*(vec2(hash(c+salt+21.),hash(c+salt+53.))-.5);
  float a=atan(v.y,v.x);float r=.12+.34*pow(h,1.8);
  d=min(d,(length(v)-r*(1.+.043*sin(a*3.+h*13.)+.022*sin(a*5.)))/scale);
 }return d;
}
// Irregular, sparsely populated lens footprints. Geometry is set only at
// initialization; thereafter the material solver owns all motion.
float naturalPockets(vec2 p,float scale,float salt,float occupancy,float stretch){
 vec2 warped=p+.12/scale*vec2(fb(p*scale*.43+salt)-.5,fb(p*scale*.43+salt+47.)-.5);
 vec2 q=warped*scale,id=floor(q);float d=10.;
 for(int y=-1;y<=1;y++)for(int x=-1;x<=1;x++){
  vec2 c=id+vec2(x,y);float h=hash(c+salt);
  if(hash(c+salt+81.)>occupancy)continue;
  vec2 v=q-c-.5-.82*(vec2(hash(c+salt+21.),hash(c+salt+53.))-.5);
  float angle=6.2831853*hash(c+salt+17.);float cs=cos(angle),sn=sin(angle);
  v=mat2(cs,-sn,sn,cs)*v;
  float elongation=1.+stretch*pow(hash(c+salt+99.),1.8);
  v=vec2(v.x/elongation,v.y*sqrt(elongation));
  float theta=atan(v.y,v.x);
  float radius=.07+.39*pow(h,2.1);
  float contour=radius*(1.+.065*sin(theta*3.+h*13.)+.025*sin(theta*5.+angle));
  d=min(d,(length(v)-contour)/scale);
 }
 return d;
}
float dishPockets(vec2 p,float scale,float salt){
 if(naturalInit<=.001)return pockets(p,scale,salt);
 float occupancy=mix(.92,.56,smoothstep(10.,100.,scale));
 float old=pockets(p,scale,salt);
 float natural=naturalPockets(p,scale*.86,salt,occupancy,.62);
 // Interpolate coverage distance only when both distances are local.
 return mix(clamp(old,-.6/scale,.6/scale),clamp(natural,-.6/scale,.6/scale),naturalInit);
}
vec4 normalized(vec4 p){p=max(p,0.);return p/max(dot(p,vec4(1)),1e-6);}
vec2 safeUV(vec2 p){return clamp(p,texel*.5,1.-texel*.5);}
// Proxy for local surface activity: halo tracer plus dissolved pigment.
float activity(vec2 p){vec4 w=texture(waterIn,safeUV(p));vec4 o=texture(oilIn,safeUV(p));return .65*w.a+.035*dot(w.rgb+o.rgb,vec3(.333333));}
// Finite-volume donor transport. Shared faces use the same signed flux
// in both adjoining cells, so mass leaves one cell and enters the other.
// Raw phase channels are material amounts, not renormalized fractions.
// The projector and pressure coefficients normalize by local total volume.
// Same-carrier slope reconstruction. With diffusion D, the largest
// reconstructed outgoing concentration is at most (1.5-.25*D)
// times the donor. Advective outflow <= (V-.65)/V <= .519;
// diffusion removes <= .30*D, leaving a nonnegative donor budget.
vec3 minmod(vec3 a,vec3 b){return .5*(sign(a)+sign(b))*min(abs(a),abs(b));}
vec4 pigmentFace(sampler2D ink,int k,ivec2 donor,ivec2 direction,ivec2 sz,vec4 pd,float courant){
 vec4 m=texelFetch(ink,donor,0);
 if(pd[k]<1e-6)return m;
 ivec2 back=clamp(donor-direction,ivec2(0),sz-1),ahead=clamp(donor+direction,ivec2(0),sz-1);
 vec4 pb=texelFetch(phaseIn,back,0),pa=texelFetch(phaseIn,ahead,0);
 float pure=min(pd[k]/max(dot(pd,vec4(1)),1e-8),min(pb[k]/max(dot(pb,vec4(1)),1e-8),pa[k]/max(dot(pa,vec4(1)),1e-8)));
 if(pure<.9)return m;
 vec3 c=m.rgb/pd[k],cb=texelFetch(ink,back,0).rgb/max(pb[k],1e-8),ca=texelFetch(ink,ahead,0).rgb/max(pa[k],1e-8);
 float amount=.5*(1.-abs(courant))*(1.-.5*clamp(diffusion,0.,1.))*clamp(detailTransport,0.,1.);
 return vec4(m.rgb+pd[k]*amount*minmod(c-cb,ca-c),m.a);
}
void conservativeStep(){
 ivec2 c=ivec2(gl_FragCoord.xy),sz=textureSize(phaseIn,0);
 vec4 ph=texelFetch(phaseIn,c,0),o=texelFetch(oilIn,c,0),w=texelFetch(waterIn,c,0);
 vec4 film=texelFetch(filmIn,c,0),filmLap=vec4(0);
 vec4 phaseDelta=vec4(0),oilDelta=vec4(0),waterDelta=vec4(0);
 vec3 oc=o.rgb/max(ph.x,.000001),wc=w.rgb/max(ph.y,.000001);
 for(int j=0;j<4;j++){
  ivec2 dir=j==0?ivec2(1,0):j==1?ivec2(-1,0):j==2?ivec2(0,1):ivec2(0,-1);
  ivec2 nb=c+dir;
  // Closed material perimeter agrees with the pressure wall condition.
  if(any(lessThan(nb,ivec2(0)))||any(greaterThanEqual(nb,sz)))continue;
  vec2 face=(vec2(c)+.5+.5*vec2(dir))/vec2(sz);
  vec2 vel=texture(darcyVelocity,face).xy*(speed/.30);
  vec4 pn=texelFetch(phaseIn,nb,0),on=texelFetch(oilIn,nb,0),wn=texelFetch(waterIn,nb,0);
  float vc=max(dot(ph,vec4(1)),1e-6),vn=max(dot(pn,vec4(1)),1e-6);
  // One signed volume flux per shared face. A small leveling flux is
  // conservative, unlike per-cell normalization. Each face receives
  // at most a quarter of the donor's available volume and receiver room.
  float request=clamp(dot(vel,vec2(dir))*float(sz.x),-.15,.15)+.09*(vc-vn);
  float forward=min(max(vc-.65,0.),max(1.35-vn,0.))*.25;
  float backward=min(max(vn-.65,0.),max(1.35-vc,0.))*.25;
  float flux=clamp(request,-backward,forward);
  float courant=flux/(flux>=0.?vc:vn);
  phaseDelta-=courant*(courant>=0.?ph:pn);
  if(detailTransport>0.&&flux!=0.){
   ivec2 donor=flux>=0.?c:nb,direction=flux>=0.?dir:-dir;
   vec4 pd=flux>=0.?ph:pn;
   oilDelta-=courant*pigmentFace(oilIn,0,donor,direction,sz,pd,courant);
   waterDelta-=courant*pigmentFace(waterIn,1,donor,direction,sz,pd,courant);
  }else{
   oilDelta-=courant*(courant>=0.?o:on);
   waterDelta-=courant*(courant>=0.?w:wn);
  }
  // Symmetric diffusion budget is included in the reconstruction limiter.
  oilDelta.rgb+=.075*diffusion*min(ph.x,pn.x)*(on.rgb/max(pn.x,.000001)-oc);
  waterDelta.rgb+=.075*diffusion*min(ph.y,pn.y)*(wn.rgb/max(pn.y,.000001)-wc);
  filmLap+=texelFetch(filmIn,nb,0)-film;
 }
 ph=max(ph+phaseDelta,0.);o=max(o+oilDelta,0.);w=max(w+waterDelta,0.);
 float volume=max(dot(ph,vec4(1)),.000001);
 float halo=clamp(w.a/max(ph.y,.000001),0.,1.);
 vec3 exchange=(o.rgb/max(ph.x,.000001)-w.rgb/max(ph.y,.000001))*min(ph.x,ph.y)*halo*bleed*.10;
 o.rgb-=exchange;w.rgb+=exchange;
 vec2 displacement=texture(darcyVelocity,uv).xy*(speed/.30);
 displacement*=min(1.,.6*texel.x/max(length(displacement),1e-8));
 film=texture(filmIn,safeUV(uv-displacement));
 float pressR=length(uv-pressCenter);
 float load=pressure*(exp(-pressR*pressR*90.)-.42*exp(-pow((pressR-.15)/.075,2.)));
 film.xy+=filmLap.xy*(.025+.12*filmMobility)*(1.-.55*viscosity);
 film.z=clamp(film.z+filmLap.z*.12+load*.045-film.z*.018,-1.,1.);
 film.xy+=(vec2(1.)-film.xy)*.002-load*.014*vec2(1.,.72);
 film.w=clamp(film.w+filmLap.w*.025+.012*(ph.y/volume-film.w),0.,1.);
 if(drip!=0){
  vec2 d=uv-center;float rr=length(d),a=atan(d.y,d.x);
  float perturb=fb(uv*86.+seed)*2.-1.;
  // Oil, clear liquid, dense oil and gas enter as round pipette drops.
  // Water and halo dyes retain the more irregular spreading front.
  float deviation=.08*sin(a*13.+2.*sin(a*4.))+fingering*.13*perturb;
  bool immiscible=carrier==0||carrier==2||carrier==3||carrier==4;
  float R=radius*(immiscible?1.+mix(.03,.25,1.-clamp(tension,0.,1.))*deviation:.92+deviation);
  float core=1.-smoothstep(.15,.95,rr/max(R,.0001));
  float striae=fb(vec2(a*7.+rr*16.,rr*110.)+seed),grain=fb(uv*155.+seed);
  float f=(1.-smoothstep(R*(carrier==5?.70:.88),R,rr))*(carrier==5?.83:1.);
  vec3 ink=-log(clamp(dye,vec3(.0002),vec3(.995)))*(.52+.68*core+.36*striae)+vec3(.055+.48*core+.14*grain);
  int k=carrier==0||carrier==3?0:carrier==1||carrier==5?1:carrier==2?2:3;
  // Explicit local replacement source: volume stays fixed, existing
  // pigment is displaced and new pigment is supplied by the pipette.
  vec4 target=vec4(0.);target[k]=volume;
  ph=mix(ph,target,f);o*=1.-f;w*=1.-f;
  if(k==0){o.rgb+=ink*f*volume*(carrier==3?1.65:1.);o.a+=f*volume*clamp(grain*grain,0.,1.);film.x=mix(film.x,.65+1.15*core+.28*striae,f*.72);}
  if(k==1){w.rgb+=ink*f*volume;w.a+=(carrier==5?1.:0.)*f*volume;film.y=mix(film.y,.58+1.05*core+.24*striae,f*.72);}
  if(k>=2)film.xy*=1.-f*.24;
 }
 film.xy=clamp(film.xy,vec2(.18),vec2(2.4));
 phaseOut=ph;oilOut=max(o,0.);waterOut=max(w,0.);filmOut=film;
}

// Circular rest shapes in an isotropic plate metric. A staggered lattice
// permits dense packing without forcing every lens into an ellipse.
// Seed jitter moves centres, never deforms a free perimeter.
vec3 macroLens(vec2 p,float salt,float packing){
 const float scale=3.6;
 const float rowPitch=.8660254038;
 vec2 q=p*scale;
 ivec2 id=ivec2(floor(vec2(q.x,q.y/rowPitch)));
 vec3 best=vec3(10.,1.,.5);float second=10.;
 for(int y=-1;y<=1;y++)for(int x=-1;x<=1;x++){
  vec2 c=vec2(id+ivec2(x,y));
  float h=hash(c+salt),tone=hash(c+salt+39.);
  vec2 jitter=.12*(vec2(hash(c+salt+21.),hash(c+salt+53.))-.5);
  vec2 centre=vec2(c.x+.5+.5*mod(c.y,2.),(c.y+.5)*rowPitch)+jitter;
  float rad=mix(.22,.445,clamp(packing,0.,1.))*mix(.76,1.10,h);
  float dist=(length(q-centre)-rad)/scale;
  if(dist<best.x){second=best.x;best=vec3(dist,rad/scale,tone);}else second=min(second,dist);
 }
 // Only overlapping or nearly touching lenses acquire a flattened shoulder.
 // An isolated circular boundary is untouched; the channel remains actual water.
 float contact=.5*(best.x-second)+.0035;
 if(second<.007){
  float blend=max(.0035-abs(best.x-contact),0.)/.0035;
  best.x=max(best.x,contact)+.000875*blend*blend;
 }
 return best;
}
void main(){
 if(reset!=0){
  vec2 p=uv+.046*vec2(fb(uv*7.+seed)-.5,fb(uv*7.+seed+17.)-.5);
  vec2 delta=p-vec2(.46,.51);float r=length(delta);
  float clouds=fb(p*11.+seed);float fold=fb(p*25.+seed);
  float front=r-(.17+.075*(clouds-.5)+.035*sin(atan(delta.y,delta.x)*5.+fold*6.));
  float large=dishPockets(p,9.,seed+7.);float medium=dishPockets(p,31.,seed+31.);float small=dishPockets(p,90.,seed+73.);
  float ring=exp(-pow((r-.235)/.12,2.));
  float d=min(large,min(medium+.0018*(1.-ring),small+.0025*(1.-ring)));
  // Experimental dishes differ in initial topology, not just hue.
  if(recipe==8)d=min(dishPockets(p,5.5,seed+7.),dishPockets(p,21.,seed+31.)+.006);
  if(recipe==9)d=min(dishPockets(p+vec2(.045*sin(p.y*18.),0),12.,seed+7.),dishPockets(p,47.,seed+31.));
  if(recipe==10)d=dishPockets(p,92.,seed+31.);
  if(recipe==11)d=min(dishPockets(p,7.,seed+7.),dishPockets(p,56.,seed+31.));
  if(recipe==12)d=.035*(fb(vec2(p.x*7.+3.*fb(p*9.),p.y*25.)+seed)-.53);
  float oil=1.-smoothstep(-.0015,.0015,d);
  oil*=(recipe==3||recipe>=4)?smoothstep(recipe==4?.27:.35,recipe==4?.50:.55,clouds):smoothstep(-.012,.025,front);
  float clear=(1.-smoothstep(-.0008,.0008,dishPockets(p,51.,seed+141.)))*(1.-oil)*(recipe>=3?1.:smoothstep(.19,.28,r))*smoothstep(.52,.75,fold)*.92;
  float gas=(1.-smoothstep(-.0007,.0007,dishPockets(p,113.,seed+201.)))*(1.-oil-clear)*(recipe>=3?1.:smoothstep(.21,.30,r))*smoothstep(.65,.85,clouds)*.88;
  if(naturalInit>.001){
   // A few larger air lenses among the pin bubbles, concentrated in the
   // open carrier instead of a uniform dot field.
   float lens=1.-smoothstep(-.0012,.0012,naturalPockets(p,16.,seed+319.,.18,.24));
   float open=clamp(1.-oil-clear,0.,1.);
   gas=mix(gas,min(open,max(gas,lens*open*.97*smoothstep(.33,.56,fold))),naturalInit);
  }
  vec3 lensData=vec3(0.,1.,.5);float lensDepth=0.;
  if(dishDensity>0.){
   lensData=macroLens(uv,seed+7.,dishDensity);
   oil=1.-smoothstep(-.0014,.0014,lensData.x);
   lensDepth=sqrt(clamp(-lensData.x/lensData.y,0.,1.));
   // No small air or clear specks in this macro composition.
   clear=0.;
   gas=0.;
  }
  phaseOut=normalized(vec4(oil,1.-oil-clear-gas,clear,gas));
  // Distinct dye concentrations in each carrier, not painted surface highlights.
  float thin=fb(p*16.+seed+23.);float fine=fb(p*95.+seed);
  vec3 o=mix(vec3(5.5,3.8,.18),vec3(3.1,.12,.55),smoothstep(.24,.74,thin));
  o=mix(o,vec3(.17,.13,2.1),smoothstep(.67,.87,thin));
  o*=.15+1.58*clouds+.65*fine;
  float bead=(1.-smoothstep(-.001,.001,small))*smoothstep(-.004,.002,large);
  if(recipe==0){vec3 thinDye=mix(vec3(2.2,.19,.035),vec3(.14,.055,1.65),smoothstep(.57,.84,thin));o=mix(o,thinDye,bead*(.35+.55*fine));}
  vec3 w=mix(vec3(6.5,5.9,1.9),vec3(.20,6.2,2.1),1.-smoothstep(-.04,.035,front));
  float veins=pow(1.-abs(2.*fb(p*28.+vec2(0.,atan(delta.y,delta.x)*2.))-1.),9.);
  float striation=fb(vec2(atan(delta.y,delta.x)*9.,r*48.)+seed);
  float pool=exp(-pow((r-.097-.05*(fold-.5))/.051,2.));
  w=mix(w,vec3(.045,.35,.08),pool*(.22+.78*fold)*(.65+.35*striation)*(1.-.78*veins));
  if(recipe==0){
   // Thin pink regions within the bloom are genuinely lower optical density,
   // while the irregular folds retain strongly absorbing red pigment.
   float sector=atan(delta.y,delta.x);float folded=fb(vec2(sector*4.2,r*19.)+seed);
   float inner=exp(-pow((r-.091-.025*(folded-.5))/.043,2.));
   float branch=pow(1.-abs(2.*fb(vec2(sector*9.5,r*25.)+seed*3.)-1.),8.);
   w=mix(w,vec3(.025,.54,.055),inner*(.73+.27*folded)*(1.-.84*branch));
  }
  w*=.84+.26*fine;
  w=mix(w,vec3(8.5,8.5,8.5),1.-smoothstep(.021,.055,r+.018*(fold-.5)));
  if(recipe==1){w=w.bgr;o=o.gbr;}
  if(recipe==2){w=mix(w,vec3(2.4,.22,4.2),.65);o=o.brg;}
  // Open dish: a lightly coloured carrier, small oil pools, no fixed flower.
  if(recipe==3){w=mix(vec3(1.9,3.8,.55),vec3(.75,2.1,1.1),thin)*(.65+.65*clouds);o*=.85;}
  // Vintage dishes use different optical mass in the two carriers,
  // not a colour filter over the same cobalt/magenta flower.
  if(recipe>=4){
   float wash=fb(p*8.+seed+41.),grain=fb(p*66.+seed+17.);
   float streak=fb(vec2(p.x*9.+fold*2.,p.y*38.)+seed);
   if(naturalInit>.001){
    // Curved dye folds: a low-frequency warp bends the laminae instead
    // of laying the same horizontal noise streaks across every dish.
    vec2 z=p-.5;
    float bend=.95*sin(z.x*4.+seed*.3)+.55*sin(z.y*5.-seed*.4);
    vec2 curved=mat2(cos(bend),-sin(bend),sin(bend),cos(bend))*z;
    curved+=.13*vec2(fb(z*5.+seed+28.)-.5,fb(z*5.+seed+83.)-.5);
    float lamina=fb(vec2(curved.x*7.+2.*fold,curved.y*23.)+seed);
    float poolFold=fb(curved*11.+seed+53.);
    streak=mix(streak,.76*lamina+.24*poolFold,naturalInit);
   }
   vec3 oilA,oilB,waterA,waterB;
   if(recipe==4){ // amber / petrol
    oilA=vec3(2.85,.56,.47);oilB=vec3(.11,.70,2.4);
    waterA=vec3(.15,1.10,3.8);waterB=vec3(.075,.36,1.22);
   }else if(recipe==5){ // oxidised iron / blue
    oilA=vec3(3.2,1.25,.42);oilB=vec3(.44,.8,.82);
    waterA=vec3(.26,3.15,3.5);waterB=vec3(.13,.74,1.35);
   }else if(recipe==6){ // dusty rose / plum
    oilA=vec3(1.05,2.45,.56);oilB=vec3(.35,.75,.23);
    waterA=vec3(.35,2.05,1.21);waterB=vec3(.10,.52,.33);
   }else if(recipe==7){ // silver sage
    oilA=vec3(1.75,1.1,.79);oilB=vec3(.62,.44,.49);
    waterA=vec3(.83,.64,1.95);waterB=vec3(.20,.17,.45);
   }else if(recipe==8){oilA=vec3(.09,.95,3.8);oilB=vec3(3.2,5.1,6.8);waterA=vec3(.25,2.4,5.2);waterB=vec3(.08,.38,1.8);}
   else if(recipe==9){oilA=vec3(4.2,1.2,.19);oilB=vec3(.18,.09,.43);waterA=vec3(2.5,.38,.27);waterB=vec3(.07,.12,.33);}
   else if(recipe==10){oilA=vec3(5.5);oilB=vec3(.35);waterA=vec3(2.2);waterB=vec3(.09);}
   else if(recipe==11){oilA=vec3(5.4,.15,1.9);oilB=vec3(.16,.06,4.7);waterA=vec3(.08,5.1,2.5);waterB=vec3(.09,.48,.06);}
   else{oilA=vec3(7.5);oilB=vec3(3.8);waterA=vec3(.27,1.0,2.4);waterB=vec3(.055,.20,.42);}
   o=mix(oilA,oilB,smoothstep(.38,.72,thin))*(.48+1.35*wash+.20*grain);
   w=mix(waterA,waterB,smoothstep(.25,.78,streak))*(.52+1.1*clouds+.24*fine);
   // Denser, narrow fluid folds within the original carrier.
   w+=vec3(.28)*pow(1.-abs(2.*streak-1.),8.);
  }
  float particles=pow(fb(p*217.+seed*2.),3.)+.32*pow(n(p*450.+seed),9.);if(recipe==10)particles=clamp(particles*2.7,0.,1.);
  if(dishDensity>0.){
   // Broad colour fields inside the large lenses; subordinate grain.
   float tone=clamp(.88*lensData.z+.12*fb(p*5.+seed+23.),0.,1.);
   if(recipe==8){o=mix(vec3(.035,.18,2.9),vec3(.55,3.8,5.9),tone);w=mix(vec3(1.05,4.4,6.1),vec3(.40,2.6,4.8),fb(p*4.+seed));}
   else{o*=.80+.20*fb(p*5.+seed);}
   particles*=.15;
  }
  oilOut=vec4(o*phaseOut.x,particles*phaseOut.x);waterOut=vec4(w*phaseOut.y,0.);
  // Relative local film depth (oil, water), residual squeeze and wetting.
  float h=.40+1.05*fb(p*9.+seed+81.);
  float beadDepth=recipe==0?mix(1.,.50,bead):1.;
  filmOut=vec4(h*(.55+.70*thin)*beadDepth,h*(.65+.55*fold),0.,.4+.55*clouds);
  if(dishDensity>0.)filmOut=vec4(.48+.90*lensDepth,.85+.22*fb(p*5.+seed),0.,.28+.28*clouds);
  return;
 }
 if(physicalFlow!=0){conservativeStep();return;}
 vec2 d=uv-center;float rr=length(d),a=atan(d.y,d.x);
 float finger=.55+.45*sin(a*13.+2.*sin(a*4.)+rr*50.+fb(uv*30.+seed)*4.);
 vec2 displacement;
 if(physicalFlow!=0){
  displacement=texture(darcyVelocity,uv).xy*(speed/.30);
  displacement*=min(1.,3.*texel.x/max(length(displacement),1e-8));
 }else{
 vec2 p=uv-.5;float t=time*.43;
 vec2 flow=vec2(-p.y,p.x)*.002+vec2(sin(p.y*8.+t),cos(p.x*7.-t))*.0008;
 flow+=branching*.0018*vec2(sin(p.y*17.+t)*cos(p.x*17.-t),-cos(p.y*17.+t)*sin(p.x*17.-t));
 flow+=d*exp(-rr*rr*65.)*spread*.018*(.45+.55*finger);
 vec2 press=uv-pressCenter;flow+=press*exp(-dot(press,press)*12.)*pressure*.009;
 // A confined film flows down gradients of local loading. This is a
 // lubrication-inspired relaxation, not a calibrated pressure PDE.
 vec4 fl=texture(filmIn,uv);
 vec4 flx=texture(filmIn,safeUV(uv+vec2(texel.x,0)))-texture(filmIn,safeUV(uv-vec2(texel.x,0)));
 vec4 fly=texture(filmIn,safeUV(uv+vec2(0,texel.y)))-texture(filmIn,safeUV(uv-vec2(0,texel.y)));
 vec4 here=normalized(texture(phaseIn,uv));
 vec2 grad=vec2(dot(flx.xy,here.xy)+flx.z,dot(fly.xy,here.xy)+fly.z);
 flow-=grad*filmMobility*.0025*pow(clamp(dot(fl.xy,here.xy)+.25,.25,1.8),2.);
 // Viscosity contrast amplifies perturbations along an advancing interface.
 // This is a bounded reduced-order Darcy-inspired velocity, not a pressure solve.
 vec2 ex=vec2(texel.x,0),ey=vec2(0,texel.y);
 vec4 pl=texture(phaseIn,safeUV(uv-ex)),pr=texture(phaseIn,safeUV(uv+ex));
 vec4 pb=texture(phaseIn,safeUV(uv-ey)),pt=texture(phaseIn,safeUV(uv+ey));
 vec2 normal=vec2((pr.x-pr.y)-(pl.x-pl.y),(pt.x-pt.y)-(pb.x-pb.y));
 float edge=clamp(length(normal),0.,1.);normal/=max(length(normal),.0001);
 vec2 tangent=vec2(-normal.y,normal.x);
 float drive=clamp(abs(pressure)*.65+spread*.55+abs(fl.z)*.4,0.,1.4);
 float contrast=mix(.22,1.,viscosity);
 float wrinkle=2.*fb(uv*74.+seed+fl.z*3.)-1.;
 float advance=dot(flow,normal);
 // Curvature proxy of the carrier interface; bounded normal relaxation.
 float phi=here.x-here.y;
 float curvature=(pr.x-pr.y)+(pl.x-pl.y)+(pt.x-pt.y)+(pb.x-pb.y)-4.*phi;
 flow-=normal*curvature*edge*capillary*.00075;
 flow+=normal*advance*fingering*contrast*edge*drive*(.55+1.6*wrinkle);
 // Surface activity changes local interfacial tension; tangential motion
 // follows its gradient, independently of chemical pigment exchange.
 vec2 da=vec2(activity(uv+ex)-activity(uv-ex),activity(uv+ey)-activity(uv-ey));
 flow-=tangent*clamp(dot(da,tangent),-.5,.5)*marangoni*edge*.004;
 float maxStep=3.0*max(texel.x,texel.y);
 flow*=min(1.,maxStep/max(length(flow),1e-6));
 displacement=flow*speed*(1.-.55*viscosity);
 }
 vec2 q=safeUV(uv-displacement);
 vec4 raw=texture(phaseIn,q);float total=max(dot(raw,vec4(1)),1e-6);
 vec4 ph=normalized(raw);vec4 o=texture(oilIn,q)/total,w=texture(waterIn,q)/total;
 vec3 oc=clamp(o.rgb/max(ph.x,.0001),0.,12.),wc=clamp(w.rgb/max(ph.y,.0001),0.,12.);
 float phaseDiff=(.010+.015*(1.-tension))*(1.-.45*filament);
 float halo=clamp(w.a/max(ph.y,.0001),0.,1.),haloFlux=0.;
 float particles=clamp(o.a/max(ph.x,.0001),0.,1.),particleFlux=0.;
 vec3 od=vec3(0),wd=vec3(0),oilFlux=vec3(0),waterFlux=vec3(0);vec4 lap=vec4(0);
 vec3 omin=oc,omax=oc,wmin=wc,wmax=wc,olap=vec3(0),wlap=vec3(0);
 vec2 frac=fract(q/texel-.5);vec2 weight=frac*(1.-frac);
 vec4 film=texture(filmIn,q),filmLap=vec4(0);
 for(int j=0;j<4;j++){
  vec2 off=j==0?vec2(texel.x,0):j==1?vec2(-texel.x,0):j==2?vec2(0,texel.y):vec2(0,-texel.y);
  vec2 pos=safeUV(q+off);vec4 rawNeighbor=texture(phaseIn,pos);float neighborTotal=max(dot(rawNeighbor,vec4(1)),1e-6);vec4 f=normalized(rawNeighbor);
  lap+=f-ph;
  filmLap+=texture(filmIn,pos)-film;
  // Same-carrier diffusion only; no direct oil-to-water flux.
  vec4 on=texture(oilIn,pos)/neighborTotal,wn=texture(waterIn,pos)/neighborTotal;
  vec3 onc=clamp(on.rgb/max(f.x,.0001),0.,12.),wnc=clamp(wn.rgb/max(f.y,.0001),0.,12.);
  od+=min(ph.x,f.x)*(onc-oc);
  wd+=min(ph.y,f.y)*(wnc-wc);
  // Undo a bounded part of bilinear interpolation blur only inside the
  // same carrier. Never reconstruct pigment from an incompatible phase.
  float axisWeight=j<2?weight.x:weight.y;
  if(min(ph.x,f.x)>.90){omin=min(omin,onc);omax=max(omax,onc);olap+=axisWeight*(oc-onc);}
  if(min(ph.y,f.y)>.90){wmin=min(wmin,wnc);wmax=max(wmax,wnc);wlap+=axisWeight*(wc-wnc);}
  // A change in carrier coverage transports its own pigment and halo tracer.
  // Never create a pigment-free band merely because the carrier moved.
  float of=phaseDiff*(f.x-ph.x),wf=phaseDiff*(f.y-ph.y);
  oilFlux+=of*(of>=0.?onc:oc);waterFlux+=wf*(wf>=0.?wnc:wc);
  haloFlux+=wf*(wf>=0.?clamp(wn.a/max(f.y,.0001),0.,1.):halo);
  particleFlux+=of*(of>=0.?clamp(on.a/max(f.x,.0001),0.,1.):particles);
 }
 o.rgb+=ph.x*(clamp(oc+olap*.55*filament,omin,omax)-oc);
 w.rgb+=ph.y*(clamp(wc+wlap*.55*filament,wmin,wmax)-wc);
 o.rgb=max(o.rgb+od*diffusion*.18+oilFlux,0.);w.rgb=max(w.rgb+wd*diffusion*.18+waterFlux,0.);
 w.a=max(w.a+haloFlux,0.);o.a=max(o.a+particleFlux,0.);
 // Local phase relaxation sharpens incompatible material contacts.
 // This is a reduced-order phase-field approximation, not a pressure solver.
 vec4 pDiffuse=normalized(ph+lap*phaseDiff);vec4 pNew=pDiffuse;
 vec4 sharpen=pNew*pNew;sharpen=normalized(sharpen);
 pNew=normalized(mix(pNew,sharpen,.035+.090*tension+.035*filament));
 o.rgb=clamp(o.rgb/max(pDiffuse.x,.0001),0.,12.)*pNew.x;w.rgb=clamp(w.rgb/max(pDiffuse.y,.0001),0.,12.)*pNew.y;
 // Partial miscibility at the interface, only where a halo carrier exists.
 float permeability=clamp(w.a/max(pDiffuse.y,.0001),0.,1.);
 vec3 exchange=(o.rgb/max(pNew.x,.0001)-w.rgb/max(pNew.y,.0001))*min(pNew.x,pNew.y)*permeability*bleed*.10;
 o.rgb-=exchange;w.rgb+=exchange;
 w.a=permeability*pNew.y;
 o.a=clamp(o.a/max(pDiffuse.x,.0001),0.,1.)*pNew.x;
 // Film depth follows local liquid motion and slowly levels.
 // Pressure thins the center of the glass gap and thickens its shoulder.
 float pressR=length(uv-pressCenter);
 float load=pressure*(exp(-pressR*pressR*90.)-.42*exp(-pow((pressR-.15)/.075,2.)));
 film.xy+=filmLap.xy*(.025+.12*filmMobility)*(1.-.55*viscosity);
 film.z=clamp(film.z+filmLap.z*.12+load*.045-film.z*.018,-1.,1.);
 film.xy+=(vec2(1.)-film.xy)*.002;
 film.xy-=load*.014*vec2(1.,.72);
 film.w=clamp(film.w+filmLap.w*.025+.012*(pNew.y-film.w),0.,1.);
 if(drip!=0){
  float deviation=.13*(finger-.5)+.08*(fb(uv*36.+seed)-.5)+fingering*.13*(fb(uv*86.+seed)*2.-1.);
  bool immiscible=carrier==0||carrier==2||carrier==3||carrier==4;
  float R=radius*(immiscible?1.+mix(.03,.25,1.-clamp(tension,0.,1.))*deviation:.925+deviation);
  // A real pipette has a dense centre and a thinner, irregular front.
  // Vary absorption and relative depth at deposition, then advect them.
  float localR=rr/max(R,.0001);
  float core=1.-smoothstep(.15,.95,localR);
  float striae=fb(vec2(a*7.+rr*16.,rr*110.)+seed);
  float grain=fb(uv*155.+seed);
  float branches=fb(vec2(a*13.+rr*38.,rr*170.)+seed);
  float densityVariation=.52+.68*core+.36*striae+.22*branches*micrograin;
  float f=1.-smoothstep(R*(carrier==5?.70:.88),R,rr);
  vec3 ink=-log(clamp(dye,vec3(.0002),vec3(.995)))*densityVariation;
  // Neutral density is important for bright saturated dyes: thicker
  // material still attenuates the transmitted band rather than clipping.
  ink+=vec3(.055+.48*core+.14*grain);
  // 0 oil dye, 1 water dye, 2 clear displacer, 3 dense absorber,
  // 4 gas pocket, 5 partially miscible halo dye.
  int k=carrier==0||carrier==3?0:carrier==1||carrier==5?1:carrier==2?2:3;
  vec4 target=vec4(0);target[k]=1.;
  float displace=carrier==5?f*.83:f;
  pNew=normalized(mix(pNew,target,displace));o*=1.-displace;w*=1.-displace;
  if(k==0){o.a+=displace*clamp(grain*grain+.2*branches,0.,1.);o.rgb+=ink*displace*(carrier==3?1.65:1.);film.x=mix(film.x,.65+1.15*core+.28*striae,displace*.72);}
  if(k==1){w.rgb+=ink*displace;w.a+=(carrier==5?1.:0.)*displace;film.y=mix(film.y,.58+1.05*core+.24*striae,displace*.72);}
  if(k>=2)film.xy*=1.-displace*.24;
 }
 film.xy=clamp(film.xy,vec2(.18),vec2(2.4));
 phaseOut=pNew;oilOut=clamp(o,0.,12.);waterOut=clamp(w,0.,12.);filmOut=film;
}
