#pragma once
#include <algorithm>
#include <cmath>
#include <cstdint>
#include <cstddef>
#include <vector>
#include <array>
namespace liquid {
struct Bubble {
 float x,y,r,vx=0,vy=0,angle=0,flatten=0,tint=0,contact=0;
};
class BubbleWorld {
 uint32_t rng=1;
 float random(){rng^=rng<<13;rng^=rng>>17;rng^=rng<<5;return float(rng>>8)/16777216.f;}
public:
 std::vector<Bubble> bubbles;
 static constexpr unsigned limit=720;
 void reset(uint32_t seed){
  rng=seed?seed:1;bubbles.clear();
  // Largest oil pools are outside the central ink flower. Fill smaller
  // gaps with several size classes, accepting only non-overlapping seeds.
  for(int tier=0;tier<4;tier++){
   const unsigned target[]={28,145,380,660};
   const float low[]={.032f,.012f,.0045f,.002f};
   const float high[]={.080f,.032f,.012f,.005f};
   for(unsigned attempt=0;attempt<22000&&bubbles.size()<target[tier];attempt++){
    float a=random()*6.2831853f;
    float radial=tier==0?.34f+.25f*random():.184f+.34f*std::pow(random(),1.5f);
    Bubble b{.48f+radial*std::cos(a),.50f+radial*std::sin(a),low[tier]+(high[tier]-low[tier])*random()};
    if(b.x-b.r<0||b.x+b.r>1||b.y-b.r<0||b.y+b.r>1)continue;
    if(radial-b.r<.183f)continue;
    if(tier==0&&radial<.35f)continue;
    bool ok=true;for(const auto& o:bubbles){float dx=b.x-o.x,dy=b.y-o.y,rr=(b.r+o.r)*1.012f;if(dx*dx+dy*dy<rr*rr){ok=false;break;}}
    if(ok){b.tint=random();b.angle=random()*6.2831853f;bubbles.push_back(b);}
   }
  }
 }
 void add(float x,float y,float radius){
  if(bubbles.size()>=limit)return;
  Bubble b{std::clamp(x,.08f,.92f),std::clamp(y,.08f,.92f),std::clamp(radius,.003f,.075f)};
  b.tint=random();bubbles.push_back(b);
 }
 void step(float dt,float time,float speed,float viscosity,float pressure,float px,float py,float merge,float tension){
  dt=std::clamp(dt,0.f,.025f);if(dt<=0)return;
  speed=std::clamp(speed,0.f,2.f);viscosity=std::clamp(viscosity,0.f,1.f);
  merge=std::clamp(merge,0.f,1.f);tension=std::clamp(tension,0.f,1.f);
  const float drag=1.f-std::exp(-dt*(3.f+viscosity*9.f));
  for(auto& b:bubbles){
   float x=b.x-.48f,y=b.y-.5f;
   float dx=b.x-px,dy=b.y-py,force=std::exp(-(dx*dx+dy*dy)*15.f)*pressure*.25f;
   float u=speed*(-y*.17f+.024f*std::sin(y*13.f+time*.6f))+force*dx;
   float v=speed*( x*.17f+.023f*std::cos(x*11.f-time*.5f))+force*dy;
   b.vx+=(u-b.vx)*drag;b.vy+=(v-b.vy)*drag;b.x+=b.vx*dt;b.y+=b.vy*dt;
   b.flatten*=std::exp(-dt*(5.f+12.f*tension));b.contact=std::max(0.f,b.contact-dt*.3f);
  }
  // Pair constraints. The contact normal sets the compression axis. Radius
  // is the equivalent circular area; rendering stretches the tangent to
  // preserve that area while pressure flattens the normal.
  for(std::size_t i=0;i<bubbles.size();i++)for(std::size_t j=i+1;j<bubbles.size();){
   auto& a=bubbles[i];auto& b=bubbles[j];float dx=b.x-a.x,dy=b.y-a.y,rr=a.r+b.r;
   float d2=dx*dx+dy*dy;
   if(d2>=rr*rr){++j;continue;}
   float d=std::sqrt(std::max(d2,1e-12f)),nx=d2>1e-12f?dx/d:1.f,ny=d2>1e-12f?dy/d:0.f;
   float overlap=rr-d,compression=overlap/std::max(rr,.001f);
   float massA=a.r*a.r,massB=b.r*b.r,total=massA+massB;
   // Sustained contact with strong merge setting drains the separating film.
   a.contact+=dt;b.contact+=dt;
   if(merge>0.f&&a.contact>.16f&&b.contact>.16f&&compression>.025f&&std::sqrt(total)<.13f&&random()<merge*dt*1.6f){
    a.x=(a.x*massA+b.x*massB)/total;a.y=(a.y*massA+b.y*massB)/total;
    a.vx=(a.vx*massA+b.vx*massB)/total;a.vy=(a.vy*massA+b.vy*massB)/total;
    a.tint=(a.tint*massA+b.tint*massB)/total;a.r=std::sqrt(total);
    a.angle=std::atan2(ny,nx);a.flatten=.12f;a.contact=0;
    bubbles.erase(bubbles.begin()+j);continue;
   }
   const float correction=overlap*(.52f+.42f*tension);
   a.x-=nx*correction*massB/total;a.y-=ny*correction*massB/total;
   b.x+=nx*correction*massA/total;b.y+=ny*correction*massA/total;
   float impulse=std::max(0.f,(a.vx-b.vx)*nx+(a.vy-b.vy)*ny)*.65f;
   a.vx-=nx*impulse*massB/total;a.vy-=ny*impulse*massB/total;
   b.vx+=nx*impulse*massA/total;b.vy+=ny*impulse*massA/total;
   float flatten=std::min(.34f,compression*(1.55f-.65f*tension));
   if(flatten>a.flatten){a.flatten=flatten;a.angle=std::atan2(ny,nx);}
   if(flatten>b.flatten){b.flatten=flatten;b.angle=std::atan2(ny,nx);}
   ++j;
  }
  for(auto& b:bubbles){float margin=std::min(.19f,b.r*1.25f);b.x=std::clamp(b.x,margin,1.f-margin);b.y=std::clamp(b.y,margin,1.f-margin);}
 }
 // Two RGBA32F texels per bubble. Stable order, no GPU readback.
 std::vector<std::array<float,4>> packed() const {
  std::vector<std::array<float,4>> out;out.reserve(bubbles.size()*2);
  for(const auto& b:bubbles){out.push_back({b.x,b.y,b.r,b.angle});out.push_back({b.flatten,b.tint,b.contact,0.f});}return out;
 }
};
}
