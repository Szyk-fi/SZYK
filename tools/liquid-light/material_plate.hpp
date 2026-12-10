#pragma once
#include "darcy_flow.hpp"
#include <vector>
// Included after the projector's GL shader utilities, while a GL context exists.
class MaterialPlate {
 GLuint tex[2][4]{},fb[2]{},prog=0,contactProg=0,pigmentProg=0,drainProg=0,surfaceProg=0,extensionProg=0;
 GLuint drainTex[2]{},drainFb[2]{};int drainFront=0;bool drainValid=false;
 float contactStrength=.75f,naturalInit=.8f,rounding=.85f,settling=0.f,drainage=0.f,surfaceFlow=0.f,extension=0.f,stretchAngle=0.f,stretchRadius=.25f,detailTransport=1.f,dishDensity=.85f;
 int front=0;
 int N=512;
 bool previousPhysical=false;
 DarcyFlow darcy;
 void bindState(GLuint p){
  glBindFramebuffer(GL_FRAMEBUFFER,fb[1-front]);glViewport(0,0,N,N);glUseProgram(p);
  for(int k=0;k<4;k++){glActiveTexture(GL_TEXTURE0+k);glBindTexture(GL_TEXTURE_2D,tex[front][k]);}
  i(p,"phaseIn",0);i(p,"oilIn",1);i(p,"waterIn",2);i(p,"filmIn",3);
 }
 void stepDrain(float load){
  if(!drainTex[0]){
   glGenTextures(2,drainTex);glGenFramebuffers(2,drainFb);
   for(int j=0;j<2;j++){
    glActiveTexture(GL_TEXTURE0);glBindTexture(GL_TEXTURE_2D,drainTex[j]);
    glTexImage2D(GL_TEXTURE_2D,0,GL_RG32F,N,N,0,GL_RG,GL_FLOAT,nullptr);
    glTexParameteri(GL_TEXTURE_2D,GL_TEXTURE_MIN_FILTER,GL_NEAREST);glTexParameteri(GL_TEXTURE_2D,GL_TEXTURE_MAG_FILTER,GL_NEAREST);
    glTexParameteri(GL_TEXTURE_2D,GL_TEXTURE_WRAP_S,GL_CLAMP_TO_EDGE);glTexParameteri(GL_TEXTURE_2D,GL_TEXTURE_WRAP_T,GL_CLAMP_TO_EDGE);
    glBindFramebuffer(GL_FRAMEBUFFER,drainFb[j]);glFramebufferTexture2D(GL_FRAMEBUFFER,GL_COLOR_ATTACHMENT0,GL_TEXTURE_2D,drainTex[j],0);
    const GLenum target=GL_COLOR_ATTACHMENT0;glDrawBuffers(1,&target);
    if(glCheckFramebufferStatus(GL_FRAMEBUFFER)!=GL_FRAMEBUFFER_COMPLETE)throw std::runtime_error("Drainage history framebuffer unavailable");
   }
  }
  if(!drainValid){
   const GLfloat initial[]={1.f,0.f,0.f,0.f};
   for(int j=0;j<2;j++){glBindFramebuffer(GL_FRAMEBUFFER,drainFb[j]);glClearBufferfv(GL_COLOR,0,initial);}
   drainFront=0;drainValid=true;
  }
  glBindFramebuffer(GL_FRAMEBUFFER,drainFb[1-drainFront]);glViewport(0,0,N,N);glUseProgram(drainProg);
  glActiveTexture(GL_TEXTURE0);glBindTexture(GL_TEXTURE_2D,tex[front][0]);
  glActiveTexture(GL_TEXTURE1);glBindTexture(GL_TEXTURE_2D,drainTex[drainFront]);
  i(drainProg,"phaseIn",0);i(drainProg,"historyIn",1);f(drainProg,"drainage",drainage);f(drainProg,"load",load);
  glDrawArrays(GL_TRIANGLES,0,3);drainFront=1-drainFront;
 }
public:
 explicit MaterialPlate(const std::string& root):darcy(root){
  const char* q=std::getenv("ROVE_LIQUID_QUALITY");std::string quality=q?q:"balanced";
  N=quality=="high"?1024:quality=="performance"?256:512;
  if(const char* x=std::getenv("ROVE_LIQUID_MATERIAL_GRID")){char* end=nullptr;long n=std::strtol(x,&end,10);if(end!=x&&*end==0)N=int(std::clamp(n,256L,1024L));}
  std::fprintf(stderr,"LIQUID LIGHT material grid: %d x %d\n",N,N);
  prog=program(root+"/material.frag");contactProg=program(root+"/contact.frag");pigmentProg=program(root+"/pigment.frag");drainProg=program(root+"/drain.frag");surfaceProg=program(root+"/surface_flow.frag");extensionProg=program(root+"/extension.frag");
  if(const char* x=std::getenv("ROVE_LIQUID_CONTACT")){char* end=nullptr;float value=std::strtof(x,&end);if(end!=x&&*end==0&&std::isfinite(value))contactStrength=std::clamp(value,0.f,1.f);}
  if(const char* x=std::getenv("ROVE_LIQUID_NATURAL_INIT")){char* end=nullptr;float value=std::strtof(x,&end);if(end!=x&&*end==0&&std::isfinite(value))naturalInit=std::clamp(value,0.f,1.f);}
  if(const char* x=std::getenv("ROVE_LIQUID_ROUNDING")){char* end=nullptr;float value=std::strtof(x,&end);if(end!=x&&*end==0&&std::isfinite(value))rounding=std::clamp(value,0.f,1.f);}
  if(const char* x=std::getenv("ROVE_LIQUID_SETTLING")){char* end=nullptr;float value=std::strtof(x,&end);if(end!=x&&*end==0&&std::isfinite(value))settling=std::clamp(value,0.f,1.f);}
  if(const char* x=std::getenv("ROVE_LIQUID_DRAINAGE")){char* end=nullptr;float value=std::strtof(x,&end);if(end!=x&&*end==0&&std::isfinite(value))drainage=std::clamp(value,0.f,1.f);}
  if(const char* x=std::getenv("ROVE_LIQUID_SURFACE_FLOW")){char* end=nullptr;float value=std::strtof(x,&end);if(end!=x&&*end==0&&std::isfinite(value))surfaceFlow=std::clamp(value,0.f,1.f);}
  auto readStretch=[](const char* name,float fallback,float lo,float hi){const char* x=std::getenv(name);if(!x)return fallback;char* end=nullptr;float value=std::strtof(x,&end);return end!=x&&*end==0&&std::isfinite(value)?std::clamp(value,lo,hi):fallback;};
  extension=readStretch("ROVE_LIQUID_EXTENSION",0.f,-1.f,1.f);
  stretchAngle=readStretch("ROVE_LIQUID_STRETCH_ANGLE",0.f,-3.141593f,3.141593f);
  stretchRadius=readStretch("ROVE_LIQUID_STRETCH_RADIUS",.25f,.06f,.45f);
  detailTransport=readStretch("ROVE_LIQUID_DETAIL_TRANSPORT",1.f,0.f,1.f);
  dishDensity=readStretch("ROVE_LIQUID_DISH_DENSITY",.85f,0.f,1.f);
  glGenFramebuffers(2,fb);
  const GLenum targets[]={GL_COLOR_ATTACHMENT0,GL_COLOR_ATTACHMENT1,GL_COLOR_ATTACHMENT2,GL_COLOR_ATTACHMENT3};
  for(int j=0;j<2;j++){
   glGenTextures(4,tex[j]);glBindFramebuffer(GL_FRAMEBUFFER,fb[j]);
   for(int k=0;k<4;k++){
    glBindTexture(GL_TEXTURE_2D,tex[j][k]);glTexImage2D(GL_TEXTURE_2D,0,GL_RGBA32F,N,N,0,GL_RGBA,GL_FLOAT,nullptr);
    glTexParameteri(GL_TEXTURE_2D,GL_TEXTURE_MIN_FILTER,GL_LINEAR);glTexParameteri(GL_TEXTURE_2D,GL_TEXTURE_MAG_FILTER,GL_LINEAR);
    glTexParameteri(GL_TEXTURE_2D,GL_TEXTURE_WRAP_S,GL_CLAMP_TO_EDGE);glTexParameteri(GL_TEXTURE_2D,GL_TEXTURE_WRAP_T,GL_CLAMP_TO_EDGE);
    glFramebufferTexture2D(GL_FRAMEBUFFER,targets[k],GL_TEXTURE_2D,tex[j][k],0);
   }
   glDrawBuffers(4,targets);
   if(glCheckFramebufferStatus(GL_FRAMEBUFFER)!=GL_FRAMEBUFFER_COMPLETE)throw std::runtime_error("Material plate MRT framebuffer unavailable");
  }
  glBindFramebuffer(GL_FRAMEBUFFER,0);
 }
 ~MaterialPlate(){glDeleteTextures(4,tex[0]);glDeleteTextures(4,tex[1]);glDeleteFramebuffers(2,fb);glDeleteProgram(prog);glDeleteProgram(contactProg);glDeleteProgram(pigmentProg);glDeleteProgram(drainProg);glDeleteProgram(surfaceProg);glDeleteProgram(extensionProg);glDeleteTextures(2,drainTex);glDeleteFramebuffers(2,drainFb);}
 MaterialPlate(const MaterialPlate&)=delete;
 void setContactStrength(float value){contactStrength=std::clamp(value,0.f,1.f);}
 void setNaturalInit(float value){naturalInit=std::clamp(value,0.f,1.f);}
 void setRounding(float value){rounding=std::clamp(value,0.f,1.f);}
 void setExtension(float value){extension=std::clamp(value,-1.f,1.f);}
 float extensionAmount()const{return extension;}
 float extensionAngle()const{return stretchAngle;}
 void setStretchAngle(float value){stretchAngle=std::clamp(value,-3.141593f,3.141593f);}
 void setDishDensity(float value){dishDensity=std::clamp(value,0.f,1.f);}
 void setDetailTransport(float value){detailTransport=std::clamp(value,0.f,1.f);}
 void setStretchRadius(float value){stretchRadius=std::clamp(value,.06f,.45f);}
 void setSurfaceFlow(float value){surfaceFlow=std::clamp(value,0.f,1.f);}
 void setSettling(float value){settling=std::clamp(value,0.f,1.f);}
 void setDrainage(float value){if((drainage>0.f)!=(value>0.f))drainValid=false;drainage=std::clamp(value,0.f,1.f);}
 void step(bool reset,bool drip,int carrier,int recipe,float time,float seed,float speed,float viscosity,float tension,float diffusion,float bleed,float branching,float spread,float radius,float pressure,float cx,float cy,float px,float py,float mobility,float fingering,float marangoni,float filament,float micrograin,float capillary,const std::array<float,3>& dye,bool physicalFlow,float ratio,float gap,float drive,float sourceRadius,float px2,float py2,float squeeze2,float tiltX,float tiltY,float agitation){
  if(reset||physicalFlow!=previousPhysical){darcy.clear();drainValid=false;}
  previousPhysical=physicalFlow;
  if(!reset&&physicalFlow)darcy.solve(tex[front][0],tex[front][2],tex[front][3],ratio,gap,capillary*.12f,drive,spread,sourceRadius,pressure,cx,cy,px,py,px2,py2,squeeze2,tiltX,tiltY);
  glActiveTexture(GL_TEXTURE0);
  glBindFramebuffer(GL_FRAMEBUFFER,fb[1-front]);glViewport(0,0,N,N);glUseProgram(prog);
  for(int k=0;k<4;k++){glActiveTexture(GL_TEXTURE0+k);glBindTexture(GL_TEXTURE_2D,tex[front][k]);}
  glActiveTexture(GL_TEXTURE4);glBindTexture(GL_TEXTURE_2D,darcy.velocity());i(prog,"darcyVelocity",4);i(prog,"physicalFlow",physicalFlow);
  i(prog,"phaseIn",0);i(prog,"oilIn",1);i(prog,"waterIn",2);i(prog,"filmIn",3);f(prog,"filmMobility",mobility);f(prog,"fingering",fingering);f(prog,"marangoni",marangoni);f(prog,"filament",filament);f(prog,"micrograin",micrograin);f(prog,"capillary",capillary);
  f(prog,"naturalInit",naturalInit);f(prog,"detailTransport",detailTransport);f(prog,"dishDensity",dishDensity);i(prog,"reset",reset);i(prog,"drip",drip);i(prog,"carrier",carrier);i(prog,"recipe",recipe);
  f(prog,"time",time);f(prog,"seed",seed);f(prog,"speed",speed);f(prog,"viscosity",viscosity);f(prog,"tension",tension);
  f(prog,"diffusion",diffusion);f(prog,"bleed",bleed);f(prog,"branching",branching);f(prog,"spread",spread);f(prog,"radius",radius);f(prog,"pressure",pressure);
  v2(prog,"center",cx,cy);v2(prog,"pressCenter",px,py);v2(prog,"texel",1.f/N,1.f/N);
  glUniform3fv(glGetUniformLocation(prog,"dye"),1,dye.data());glDrawArrays(GL_TRIANGLES,0,3);
  front=1-front;
  // Autonomous motion uses the same conservative material transport as manual strain.
  // Slowly moving center and axis keep large lenses flowing in the absence of input.
  // An explicit manual strain takes priority; zero agitation and speed disable idle strain.
  const bool manual=std::abs(extension)>.001f;
  // High capillary rounding should not fight a perpetual strong idle strain.
  // Explicit manual extension, pressure and Darcy flow remain independent.
  const float idleScale=1.f-.94f*rounding;
  const float idle=std::clamp(.75f*agitation*speed/.30f*idleScale,0.f,1.f);
  const float motion=manual?extension:idle*(.80f+.20f*std::sin(time*.61f));
  const float angle=manual?stretchAngle:time*.29f+.35f*std::sin(time*.47f);
  const float rad=manual?stretchRadius:.40f;
  const float mx=manual?cx:.5f+.15f*std::sin(time*.37f);
  const float my=manual?cy:.5f+.12f*std::cos(time*.43f);
  if(!reset&&physicalFlow&&std::abs(motion)>.001f){
   // Match the normalized plate displacement of the 256-grid reference.
   // Split the timestep to keep per-face transport within the donor limit.
   const int substeps=(N+255)/256;
   const float stepScale=float(N)/(256.f*substeps);
   for(int sub=0;sub<substeps;sub++){
    bindState(extensionProg);f(extensionProg,"extension",motion);f(extensionProg,"stretchAngle",angle);f(extensionProg,"stretchRadius",rad);f(extensionProg,"stepScale",stepScale);f(extensionProg,"detailTransport",detailTransport);v2(extensionProg,"stretchCenter",mx,my);
    glDrawArrays(GL_TRIANGLES,0,3);front=1-front;
   }
  }
  if(!reset&&physicalFlow&&(contactStrength>0.f||rounding>0.f)){
   if(drainage>0.f)stepDrain(pressure);
   bindState(contactProg);
   glActiveTexture(GL_TEXTURE4);glBindTexture(GL_TEXTURE_2D,drainage>0.f?drainTex[drainFront]:0);
   i(contactProg,"drainHistory",4);f(contactProg,"drainage",drainage);
   f(contactProg,"strength",contactStrength*std::clamp(.3f+.7f*tension,0.f,1.f));f(contactProg,"rounding",rounding);glDrawArrays(GL_TRIANGLES,0,3);front=1-front;
  }
  if(!reset&&physicalFlow&&surfaceFlow>0.f){
   bindState(surfaceProg);f(surfaceProg,"surfaceFlow",surfaceFlow);glDrawArrays(GL_TRIANGLES,0,3);front=1-front;
  }
  if(!reset&&physicalFlow&&settling>0.f){
   bindState(pigmentProg);f(pigmentProg,"settling",settling);v2(pigmentProg,"gravity",tiltX,tiltY);
   glDrawArrays(GL_TRIANGLES,0,3);front=1-front;
  }
  glActiveTexture(GL_TEXTURE0);
 }
 // Explicit offline checkpoint only: no readback in ordinary playback.
 using State=std::array<std::vector<float>,4>;
 int resolution()const{return N;}
 State snapshot(){
  State a;glActiveTexture(GL_TEXTURE0);glBindBuffer(GL_PIXEL_PACK_BUFFER,0);
  for(int k=0;k<4;k++){a[k].resize(size_t(N)*N*4);glBindTexture(GL_TEXTURE_2D,tex[front][k]);glGetTexImage(GL_TEXTURE_2D,0,GL_RGBA,GL_FLOAT,a[k].data());}
  return a;
 }
 bool readState(std::istream& in,State& a)const{
  for(int k=0;k<4;k++){a[k].resize(size_t(N)*N*4);if(!in.read(reinterpret_cast<char*>(a[k].data()),a[k].size()*sizeof(float)))return false;
   for(float v:a[k])if(!std::isfinite(v)||std::abs(v)>100.f)return false;}
  // Validate physical invariants before uploading either plate.
  for(size_t j=0;j<a[0].size();j+=4){
   float volume=0.f;
   for(int c=0;c<4;c++){if(a[0][j+c]<-1e-5f||a[1][j+c]<-1e-5f||a[2][j+c]<-1e-5f)return false;volume+=a[0][j+c];}
   if(volume<.649f||volume>1.351f)return false;
   if(a[3][j]<.179f||a[3][j]>2.401f||a[3][j+1]<.179f||a[3][j+1]>2.401f||std::abs(a[3][j+2])>1.001f||a[3][j+3]<-.001f||a[3][j+3]>1.001f)return false;
  }
  return true;
 }
 void restore(const State& a){
  glActiveTexture(GL_TEXTURE0);glBindBuffer(GL_PIXEL_UNPACK_BUFFER,0);
  for(int k=0;k<4;k++){glBindTexture(GL_TEXTURE_2D,tex[front][k]);glTexSubImage2D(GL_TEXTURE_2D,0,0,0,N,N,GL_RGBA,GL_FLOAT,a[k].data());}
  darcy.clear();previousPhysical=false;drainValid=false;glBindFramebuffer(GL_FRAMEBUFFER,0);
 }
 void bind(GLuint projection,bool second=false){
  const int base=second?8:4;
  for(int k=0;k<4;k++){glActiveTexture(GL_TEXTURE0+base+k);glBindTexture(GL_TEXTURE_2D,tex[front][k]);}
  i(projection,second?"materialPhaseB":"materialPhase",base);i(projection,second?"materialOilB":"materialOil",base+1);i(projection,second?"materialWaterB":"materialWater",base+2);i(projection,second?"materialFilmB":"materialFilm",base+3);glActiveTexture(GL_TEXTURE0);
 }
};
