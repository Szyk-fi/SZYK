#pragma once
// Optional output-space finish, using one scene target. No GPU readback.
class FilmFinish {
 GLuint tex=0,fb=0,prog=0;
 int width=0,height=0,taps=8;bool valid=false;
public:
 explicit FilmFinish(const std::string& root){const char* q=std::getenv("ROVE_LIQUID_QUALITY");std::string quality=q?q:"balanced";taps=quality=="performance"?4:quality=="high"?8:6;prog=program(root+"/film_finish.frag");glGenTextures(1,&tex);glGenFramebuffers(1,&fb);}
 ~FilmFinish(){glDeleteFramebuffers(1,&fb);glDeleteTextures(1,&tex);glDeleteProgram(prog);}
 bool begin(int w,int h){
  if(w!=width||h!=height){width=w;height=h;
   glActiveTexture(GL_TEXTURE0);glBindTexture(GL_TEXTURE_2D,tex);
   glTexImage2D(GL_TEXTURE_2D,0,GL_RGBA16F,w,h,0,GL_RGBA,GL_FLOAT,nullptr);
   glTexParameteri(GL_TEXTURE_2D,GL_TEXTURE_MIN_FILTER,GL_LINEAR);glTexParameteri(GL_TEXTURE_2D,GL_TEXTURE_MAG_FILTER,GL_LINEAR);
   glTexParameteri(GL_TEXTURE_2D,GL_TEXTURE_WRAP_S,GL_CLAMP_TO_EDGE);glTexParameteri(GL_TEXTURE_2D,GL_TEXTURE_WRAP_T,GL_CLAMP_TO_EDGE);
   glBindFramebuffer(GL_FRAMEBUFFER,fb);glFramebufferTexture2D(GL_FRAMEBUFFER,GL_COLOR_ATTACHMENT0,GL_TEXTURE_2D,tex,0);
   valid=glCheckFramebufferStatus(GL_FRAMEBUFFER)==GL_FRAMEBUFFER_COMPLETE;
   if(!valid)std::fprintf(stderr,"LIQUID LIGHT: film finish target unavailable; bypassing\n");
  }
  glBindFramebuffer(GL_FRAMEBUFFER,valid?fb:0);glViewport(0,0,w,h);return valid;
 }
 void draw(float halo,float grain,float drift,float clock,int view,float feather,float roundness){
  glBindFramebuffer(GL_FRAMEBUFFER,0);glViewport(0,0,width,height);
  glUseProgram(prog);glActiveTexture(GL_TEXTURE0);glBindTexture(GL_TEXTURE_2D,tex);i(prog,"projection",0);
  f(prog,"halation",halo);f(prog,"filmGrain",grain);f(prog,"lampDrift",drift);f(prog,"clockTime",clock);
  i(prog,"haloTaps",taps);i(prog,"viewMode",view);f(prog,"feather",feather);f(prog,"roundness",roundness);glDrawArrays(GL_TRIANGLES,0,3);
 }
};
