#pragma once
#include <vector>
// One independently warm-started multigrid hierarchy per plate.
class DarcyFlow {
 struct Level {int n=0,front=1;GLuint tex[4]{},fb[4]{};};
 GLuint prog=0,mg=0;
 std::vector<Level> levels;
 int grid=256,iterations=40,cycles=2;
 bool multigrid=true;
 static int setting(const char* key,int fallback,int lo,int hi){
  const char* s=std::getenv(key);if(!s)return fallback;
  char* end=nullptr;long value=std::strtol(s,&end,10);
  return end!=s&&*end=='\0'?int(std::clamp(value,long(lo),long(hi))):fallback;
 }
 static void target(Level& l,int k){glBindFramebuffer(GL_FRAMEBUFFER,l.fb[k]);glViewport(0,0,l.n,l.n);}
 static void bind(int unit,GLuint texture){glActiveTexture(GL_TEXTURE0+unit);glBindTexture(GL_TEXTURE_2D,texture);}
 static void draw(){glDrawArrays(GL_TRIANGLES,0,3);}
 static void zero(Level& l,int k){target(l,k);glClearColor(0,0,0,0);glClear(GL_COLOR_BUFFER_BIT);}
 void setup(Level& l,int mode,float cap){
  glUseProgram(prog);i(prog,"grid",l.n);i(prog,"pass",mode);f(prog,"capillary",cap);
  i(prog,"phaseTex",0);i(prog,"coeffTex",1);i(prog,"pressureTex",2);
  bind(0,0);bind(1,l.tex[0]);bind(2,l.tex[l.front]);bind(3,0);bind(4,0);
 }
 void smooth(Level& l,int count,float cap){
  setup(l,1,cap);
  for(int j=0;j<count;j++){int back=3-l.front;target(l,back);bind(2,l.tex[l.front]);draw();l.front=back;}
 }
 void residual(Level& l,float cap){setup(l,2,cap);target(l,3);draw();}
 void cycle(std::size_t k,float cap){
  Level& l=levels[k];if(k+1==levels.size()){smooth(l,24,cap);return;}
  smooth(l,3,cap);residual(l,cap);
  Level& coarse=levels[k+1];
  glUseProgram(mg);i(mg,"grid",coarse.n);i(mg,"pass",0);
  i(mg,"fineCoeff",0);i(mg,"fineResidual",1);i(mg,"finePressure",2);i(mg,"coarsePressure",3);
  bind(0,l.tex[0]);bind(1,l.tex[3]);bind(2,0);bind(3,0);target(coarse,0);draw();
  zero(coarse,1);zero(coarse,2);coarse.front=1;
  cycle(k+1,0.f);
  glUseProgram(mg);i(mg,"grid",l.n);i(mg,"pass",1);
  bind(0,0);bind(1,0);bind(2,l.tex[l.front]);bind(3,coarse.tex[coarse.front]);
  int back=3-l.front;target(l,back);draw();l.front=back;
  // Unit 3 may contain a previously bound material film; no active shader samples it here.
  smooth(l,3,cap);
 }
public:
 explicit DarcyFlow(const std::string& root){
  const char* q=std::getenv("ROVE_LIQUID_QUALITY");std::string quality=q?q:"balanced";
  int requested=setting("ROVE_LIQUID_PRESSURE_GRID",quality=="high"?256:quality=="performance"?64:128,64,512);
  grid=64;while(grid*2<=requested)grid*=2;
  iterations=setting("ROVE_LIQUID_PRESSURE_ITERATIONS",40,4,160);
  cycles=setting("ROVE_LIQUID_PRESSURE_CYCLES",quality=="performance"?1:2,1,4);
  if(const char* s=std::getenv("ROVE_LIQUID_PRESSURE_METHOD"))multigrid=std::string(s)!="jacobi";
  prog=program(root+"/darcy.frag");mg=program(root+"/multigrid.frag");
  for(int n=grid;;n/=2){
   levels.emplace_back();auto& l=levels.back();l.n=n;
   glGenTextures(4,l.tex);glGenFramebuffers(4,l.fb);
   for(int k=0;k<4;k++){
    glBindTexture(GL_TEXTURE_2D,l.tex[k]);
    glTexImage2D(GL_TEXTURE_2D,0,k==1||k==2?GL_R32F:GL_RGBA32F,n,n,0,k==1||k==2?GL_RED:GL_RGBA,GL_FLOAT,nullptr);
    glTexParameteri(GL_TEXTURE_2D,GL_TEXTURE_MIN_FILTER,k==0?GL_NEAREST:GL_LINEAR);
    glTexParameteri(GL_TEXTURE_2D,GL_TEXTURE_MAG_FILTER,k==0?GL_NEAREST:GL_LINEAR);
    glTexParameteri(GL_TEXTURE_2D,GL_TEXTURE_WRAP_S,GL_CLAMP_TO_EDGE);glTexParameteri(GL_TEXTURE_2D,GL_TEXTURE_WRAP_T,GL_CLAMP_TO_EDGE);
    target(l,k);glFramebufferTexture2D(GL_FRAMEBUFFER,GL_COLOR_ATTACHMENT0,GL_TEXTURE_2D,l.tex[k],0);
    if(glCheckFramebufferStatus(GL_FRAMEBUFFER)!=GL_FRAMEBUFFER_COMPLETE)throw std::runtime_error("Darcy framebuffer unavailable");
   }
   if(!multigrid||n<=16)break;
  }
  std::fprintf(stderr,"LIQUID LIGHT pressure %d²: %s (%d levels, %d cycles / %d Jacobi iterations)\n",grid,multigrid?"multigrid":"Jacobi",int(levels.size()),cycles,iterations);
  clear();glBindFramebuffer(GL_FRAMEBUFFER,0);
 }
 ~DarcyFlow(){for(auto& l:levels){glDeleteTextures(4,l.tex);glDeleteFramebuffers(4,l.fb);}glDeleteProgram(mg);glDeleteProgram(prog);}
 DarcyFlow(const DarcyFlow&)=delete;
 void clear(){for(auto& l:levels){for(int k=0;k<4;k++)zero(l,k);l.front=1;}}
 GLuint velocity()const{return levels[0].tex[3];}
 void solve(GLuint phase,GLuint aqueous,GLuint film,float ratio,float gap,float capillary,float drive,float spread,float radius,float squeeze,float cx,float cy,float px,float py,float px2,float py2,float squeeze2,float tiltX,float tiltY){
  auto& l=levels[0];
  glUseProgram(prog);i(prog,"grid",grid);i(prog,"phaseTex",0);i(prog,"coeffTex",1);i(prog,"pressureTex",2);i(prog,"aqueousTex",3);i(prog,"filmTex",4);
  f(prog,"ratio",ratio);f(prog,"gap",gap);f(prog,"capillary",capillary);
  f(prog,"drive",drive);f(prog,"spread",spread);f(prog,"radius",radius);f(prog,"squeeze",squeeze);
  v2(prog,"center",cx,cy);v2(prog,"pressCenter",px,py);v2(prog,"pressCenterB",px2,py2);f(prog,"squeezeB",squeeze2);v2(prog,"tilt",tiltX,tiltY);
  target(l,0);bind(0,phase);bind(1,0);bind(2,l.tex[l.front]);bind(3,aqueous);bind(4,film);i(prog,"pass",0);draw();
  if(multigrid){for(int j=0;j<cycles;j++)cycle(0,capillary);}
  else smooth(l,iterations,capillary);
  residual(l,capillary);glActiveTexture(GL_TEXTURE0);
 }
};
