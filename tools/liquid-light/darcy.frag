#version 330 core
// Dimensionless finite-volume Hele-Shaw prototype.
// Face flux q_ij = K_ij (p_i - p_j + f_ij).
// Sum of outgoing face fluxes = prescribed local injection/squeeze source.
in vec2 uv;out vec4 color;
uniform sampler2D phaseTex,coeffTex,pressureTex,aqueousTex,filmTex;
uniform int pass,grid;
uniform float ratio,gap,capillary,drive,spread,radius,squeeze;
uniform vec2 center,pressCenter;
ivec2 dims(){return ivec2(grid);}
ivec2 bounded(ivec2 c){return clamp(c,ivec2(0),dims()-1);}
bool edge(ivec2 c){return any(lessThanEqual(c,ivec2(0)))||any(greaterThanEqual(c,dims()-1));}
vec4 phase(ivec2 c){vec4 p=max(texture(phaseTex,(vec2(bounded(c))+.5)/vec2(dims())),0.);return p/max(dot(p,vec4(1)),1e-6);}
float phi(ivec2 c){vec4 p=phase(c);return p.x-p.y;}
vec2 normal(ivec2 c){vec2 n=vec2(phi(c+ivec2(1,0))-phi(c-ivec2(1,0)),phi(c+ivec2(0,1))-phi(c-ivec2(0,1)));return n/max(length(n),.04);}
vec4 coeff(ivec2 c){return texelFetch(coeffTex,bounded(c),0);}
float p(ivec2 c){return edge(c)?0.:texelFetch(pressureTex,c,0).r;}
float mobility(vec4 a,vec4 b){return 2.*a.x*b.x/max(a.x+b.x,1e-6);}
float force(vec4 a,vec4 b){return -.5*capillary*(a.z+b.z)*(b.y-a.y);}
float flux(ivec2 c,ivec2 n){vec4 a=coeff(c),b=coeff(n);return mobility(a,b)*(p(c)-p(n)+force(a,b));}
void main(){
 ivec2 c=ivec2(gl_FragCoord.xy);ivec2 e=ivec2(1,0),n=ivec2(0,1);
 if(pass==0){
  vec4 ph=phase(c);
  // Relative mobilities: K = b^2/(12 mu); common factor 1/12 absorbed
  // into the dimensionless pressure units. Oil/water ratio is adjustable.
  float mu=dot(ph,vec4(ratio,1.,1.4,.35));
  vec4 raw=texture(phaseTex,uv),film=texture(filmTex,uv);
  float localGap=gap*clamp(1.-.20*film.z,.70,1.30);
  float k=localGap*localGap/max(mu,.15);
  float curv=.5*(normal(c+e).x-normal(c-e).x+normal(c+n).y-normal(c-n).y);
  // Curvature from divergence of normalized phase gradients. A halo
  // tracer reduces effective tension locally; still a dimensionless model.
  float halo=clamp(texture(aqueousTex,uv).a/max(raw.y,1e-6),0.,1.);
  curv*=float(grid)/256.*(1.-.55*halo);
  float rr=length(uv-center),pr=length(uv-pressCenter);
  float width=max(radius*.55,.008);
  // Open edge reservoir at p=0; injection supplies fluid, squeeze
  // represents a local volume source/sink from moving glass.
  float source=drive*(.20*spread*exp(-rr*rr/(width*width))+
      .12*squeeze*exp(-pr*pr/.008));
  color=vec4(clamp(k,.005,16.),ph.x-ph.y,clamp(curv,-2.,2.),edge(c)?0.:source);return;
 }
 if(edge(c)){color=vec4(0.);return;}
 vec4 a=coeff(c);
 if(pass==1){
  float den=0.,sum=a.w;
  for(int j=0;j<4;j++){
   ivec2 d=j==0?e:j==1?-e:j==2?n:-n;vec4 b=coeff(c+d);
   float k=mobility(a,b);den+=k;sum+=k*(p(c+d)-force(a,b));
  }
  float candidate=sum/max(den,1e-6);
  color=vec4(mix(p(c),candidate,.8),0.,0.,1.);return;
 }
 float r=flux(c,c+e),l=flux(c,c-e),t=flux(c,c+n),b=flux(c,c-n);
 // Cell-centred velocity in normalized plate coordinates per simulation step.
 vec2 velocity=.5*vec2(r-l,t-b)/vec2(dims());
 float residual=r+l+t+b-a.w;
 color=vec4(velocity,residual,p(c));
}
