#include "bubble_physics.hpp"
#include <cassert>
#include <cstdio>
int main(){
 liquid::BubbleWorld w;w.reset(10956);
 const auto count=w.bubbles.size();assert(count==660);
 auto area=[&](){double a=0;for(auto b:w.bubbles)a+=b.r*b.r;return a;};
 const double a=area();
 for(int j=0;j<=600;j++){
  w.step(1.f/60,j/60.f,.6f,.7f,-1.7f,.72f,.54f,1.f,.15f);
  for(auto b:w.bubbles)assert(std::isfinite(b.x)&&std::isfinite(b.y)&&b.r>0&&b.flatten<=.34f);
 }
 assert(std::abs(area()-a)<1e-6);assert(w.bubbles.size()<count);
 std::printf("Population %zu -> %zu; squared-radius sum delta %.9f\n",count,w.bubbles.size(),area()-a);
}
