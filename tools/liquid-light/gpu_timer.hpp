#pragma once
#include <array>
// Nonblocking GL 3.3 timer queries. Never force completion to sample time.
// Results measure queued GPU elapsed time, not display presentation.
class LiquidGpuTimer {
 static constexpr unsigned Slots=8;
 std::array<GLuint,Slots> ids{};
 std::array<bool,Slots> pending{};
 bool enabled=false,active=false;
 unsigned cursor=0,count=0,misses=0;
 double total=0.,peak=0.;
public:
 explicit LiquidGpuTimer(bool on):enabled(on){
  if(!enabled)return;
  GLint bits=0;glGetQueryiv(GL_TIME_ELAPSED,GL_QUERY_COUNTER_BITS,&bits);
  enabled=bits>0;if(enabled)glGenQueries(Slots,ids.data());
 }
 ~LiquidGpuTimer(){if(active)glEndQuery(GL_TIME_ELAPSED);if(enabled)glDeleteQueries(Slots,ids.data());}
 void begin(){
  if(!enabled)return;
  for(unsigned k=0;k<Slots;k++)if(pending[k]){
   GLint available=0;glGetQueryObjectiv(ids[k],GL_QUERY_RESULT_AVAILABLE,&available);
   if(available){GLuint64 ns=0;glGetQueryObjectui64v(ids[k],GL_QUERY_RESULT,&ns);double ms=double(ns)*1e-6;total+=ms;peak=std::max(peak,ms);++count;pending[k]=false;}
  }
  if(pending[cursor]){++misses;return;}
  glBeginQuery(GL_TIME_ELAPSED,ids[cursor]);active=true;
 }
 void end(){if(active){glEndQuery(GL_TIME_ELAPSED);active=false;pending[cursor]=true;cursor=(cursor+1)%Slots;}}
 void report(){
  if(!enabled){std::fprintf(stderr,"LIQUID GPU timers unavailable\n");return;}
  if(count)std::fprintf(stderr,"LIQUID GPU %.2f ms mean / %.2f ms peak (%u completed, %u skipped samples)\n",total/count,peak,count,misses);
  else std::fprintf(stderr,"LIQUID GPU no completed samples (%u skipped)\n",misses);
  count=misses=0;total=peak=0.;
 }
};
