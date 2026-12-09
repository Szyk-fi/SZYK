#version 330 core
// Dimensionless finite-volume Hele-Shaw prototype.
// Face flux q_ij = K_ij (p_i - p_j + f_ij).
// Sum of outgoing face fluxes = prescribed local injection/squeeze source.
in vec2 uv;out vec4 color;
uniform sampler2D phaseTex,coeffTex,pressureTex,aqueousTex,filmTex;
uniform int pass,grid;
uniform float ratio,gap,capillary,drive,spread,radius,squeeze;
uniform vec2 center,pressCenter,pressCenterB,tilt;
uniform float squeezeB;
ivec2 dims(){return ivec2(grid);}
ivec2 bounded(ivec2 c){return clamp(c,ivec2(0),dims()-1);}
bool edge(ivec2 c){return any(lessThanEqual(c,ivec2(0)))||any(greaterThanEqual(c,dims()-1));}
vec4 phase(ivec2 c){vec4 p=max(texture(phaseTex,(vec2(bounded(c))+.5)/vec2(dims())),0.);return p/max(dot(p,vec4(1)),1e-6);}
float phi(ivec2 c){vec4 p=phase(c);return p.x-p.y;}
vec2 normal(ivec2 c){vec2 n=vec2(phi(c+ivec2(1,0))-phi(c-ivec2(1,0)),phi(c+ivec2(0,1))-phi(c-ivec2(0,1)));return n/max(length(n),.04);}
vec4 coeff(ivec2 c){return texelFetch(coeffTex,bounded(c),0);}
float p(ivec2 c){return texelFetch(pressureTex,bounded(c),0).r;}
bool inside(ivec2 c){return all(greaterThanEqual(c,ivec2(0)))&&all(lessThan(c,dims()));}
float loading(ivec2 c){vec2 q=(vec2(c)+.5)/vec2(dims());vec2 d=q-center,e=q-pressCenter;float width=max(radius*.55,.008);return drive*(spread*exp(-dot(d,d)/(width*width))+.6*squeeze*exp(-dot(e,e)/.008)+.6*squeezeB*exp(-dot(q-pressCenterB,q-pressCenterB)/.008)+dot(q-.5,tilt)*.45);}
float mobility(vec4 a,vec4 b){return 2.*a.x*b.x/max(a.x+b.x,1e-6);}
float force(vec4 a,vec4 b){return -.5*capillary*(a.z+b.z)*(b.y-a.y);}
float flux(ivec2 c,ivec2 n){if(!inside(n))return 0.;vec4 a=coeff(c),b=coeff(n);return mobility(a,b)*(p(c)-p(n)+force(a,b));}
void main(){
 ivec2 c=ivec2(gl_FragCoord.xy);ivec2 e=ivec2(1,0),n=ivec2(0,1);
 if(pass==0){
  vec4 ph=phase(c);
  // Relative mobilities: K = b^2/(12 mu); common factor 1/12 absorbed
  // into the dimensionless pressure units. Oil/water ratio is adjustable.
  float mu=dot(ph,vec4(ratio,1.,1.4,.35));
  vec4 raw=texture(phaseTex,uv),film=texture(filmTex,uv);
  float localGap=gap*clamp(dot(raw,vec4(1)),.65,1.35);
  float k=localGap*localGap/max(mu,.15);
  float curv=.5*(normal(c+e).x-normal(c-e).x+normal(c+n).y-normal(c-n).y);
  // Curvature from divergence of normalized phase gradients. A halo
  // tracer reduces effective tension locally; still a dimensionless model.
  float halo=clamp(texture(aqueousTex,uv).a/max(raw.y,1e-6),0.,1.);
  curv*=float(grid)/256.*(1.-.55*halo);
  // Closed plate: a pressure pulse redistributes volume rather than
  // creating it. The graph Laplacian of a loading potential sums to zero.
  float source=0.;
  for(int j=0;j<4;j++){ivec2 d=j==0?e:j==1?-e:j==2?n:-n;if(inside(c+d))source+=loading(c)-loading(c+d);}
  source*=.20*pow(float(grid)/128.,2.);
  color=vec4(clamp(k,.005,16.),ph.x-ph.y,clamp(curv,-2.,2.),source);return;
 }
 vec4 a=coeff(c);
 if(pass==1){
  float den=0.,sum=a.w;
  for(int j=0;j<4;j++){
   ivec2 d=j==0?e:j==1?-e:j==2?n:-n;if(!inside(c+d))continue;vec4 b=coeff(c+d);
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
