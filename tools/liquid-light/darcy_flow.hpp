#pragma once
// GPU pressure solve; one independent instance for each material plate.
class DarcyFlow {
 GLuint prog=0,tex[4]{},fb[4]{};
 int front=1,grid=256,iterations=40;
 void target(int k){glBindFramebuffer(GL_FRAMEBUFFER,fb[k]);glViewport(0,0,grid,grid);}
 void bind(int unit,GLuint texture){glActiveTexture(GL_TEXTURE0+unit);glBindTexture(GL_TEXTURE_2D,texture);}
 static int setting(const char* key,int fallback,int lo,int hi){
  const char* s=std::getenv(key);if(!s)return fallback;
  char* end=nullptr;long value=std::strtol(s,&end,10);
  return end!=s&&*end=='\0'?int(std::clamp(value,long(lo),long(hi))):fallback;
 }
public:
 explicit DarcyFlow(const std::string& root){
  grid=setting("ROVE_LIQUID_PRESSURE_GRID",256,64,512);
  iterations=setting("ROVE_LIQUID_PRESSURE_ITERATIONS",40,4,160);
  prog=program(root+"/darcy.frag");
  std::fprintf(stderr,"LIQUID LIGHT pressure grid: %d x %d, %d Jacobi iterations\n",grid,grid,iterations);
  glGenTextures(4,tex);glGenFramebuffers(4,fb);
  for(int k=0;k<4;k++){
   glBindTexture(GL_TEXTURE_2D,tex[k]);glTexImage2D(GL_TEXTURE_2D,0,GL_RGBA32F,grid,grid,0,GL_RGBA,GL_FLOAT,nullptr);
   glTexParameteri(GL_TEXTURE_2D,GL_TEXTURE_MIN_FILTER,k==3?GL_LINEAR:GL_NEAREST);
   glTexParameteri(GL_TEXTURE_2D,GL_TEXTURE_MAG_FILTER,k==3?GL_LINEAR:GL_NEAREST);
   glTexParameteri(GL_TEXTURE_2D,GL_TEXTURE_WRAP_S,GL_CLAMP_TO_EDGE);glTexParameteri(GL_TEXTURE_2D,GL_TEXTURE_WRAP_T,GL_CLAMP_TO_EDGE);
   target(k);glFramebufferTexture2D(GL_FRAMEBUFFER,GL_COLOR_ATTACHMENT0,GL_TEXTURE_2D,tex[k],0);
   if(glCheckFramebufferStatus(GL_FRAMEBUFFER)!=GL_FRAMEBUFFER_COMPLETE)throw std::runtime_error("Darcy framebuffer unavailable");
  }
  clear();glBindFramebuffer(GL_FRAMEBUFFER,0);
 }
 ~DarcyFlow(){glDeleteTextures(4,tex);glDeleteFramebuffers(4,fb);glDeleteProgram(prog);}
 DarcyFlow(const DarcyFlow&)=delete;
 void clear(){for(int k=0;k<4;k++){target(k);glClearColor(0,0,0,0);glClear(GL_COLOR_BUFFER_BIT);}front=1;}
 GLuint velocity()const{return tex[3];}
 void solve(GLuint phase,float ratio,float gap,float capillary,float drive,float spread,float radius,float squeeze,float cx,float cy,float px,float py){
  glUseProgram(prog);i(prog,"grid",grid);i(prog,"phaseTex",0);i(prog,"coeffTex",1);i(prog,"pressureTex",2);
  f(prog,"ratio",ratio);f(prog,"gap",gap);f(prog,"capillary",capillary);
  f(prog,"drive",drive);f(prog,"spread",spread);f(prog,"radius",radius);f(prog,"squeeze",squeeze);
  v2(prog,"center",cx,cy);v2(prog,"pressCenter",px,py);
  // Never sample the texture attached to the current draw framebuffer.
  target(0);bind(0,phase);bind(1,tex[front]);bind(2,tex[front]);i(prog,"pass",0);glDrawArrays(GL_TRIANGLES,0,3);
  bind(1,tex[0]);i(prog,"pass",1);
  for(int j=0;j<iterations;j++){
   int back=3-front;target(back);bind(2,tex[front]);glDrawArrays(GL_TRIANGLES,0,3);front=back;
  }
  target(3);bind(2,tex[front]);i(prog,"pass",2);glDrawArrays(GL_TRIANGLES,0,3);
  glActiveTexture(GL_TEXTURE0);
 }
};
