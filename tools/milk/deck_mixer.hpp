#pragma once
#include <SDL.h>
#include <SDL_opengl.h>
#ifndef APIENTRY
#define APIENTRY
#endif
#include <array>
#include <algorithm>
#include <cstring>
#include <cstdlib>
#include <cstdio>
#include <stdexcept>
#include <string>
#include "native_visuals.hpp"

// projectM 4.1.8 renders to framebuffer 0. Capture each deck's BACK buffer
// to a GPU texture before swapping; no CPU pixel readback.
struct MilkVideo {float opacity=1.f;int mode=0;bool enabled=false;};
struct MilkFx {
 // Kaleido, mirror, pixels, RGB, warp, hue, glow, luma, feedback.
 std::array<float,9> amount{};
 bool bypass=false,reactive=true;
 float energy=0.f,time=0.f;
};
class DeckMixer {
 template<class T> static T proc(const char* n){
  auto p=reinterpret_cast<T>(SDL_GL_GetProcAddress(n));
  if(!p)throw std::runtime_error(std::string("missing GL function: ")+n);
  return p;
 }
#define MILK_GL(ret,name,args) using name##_fn=ret (APIENTRY*) args; name##_fn name=proc<name##_fn>("gl" #name)
 MILK_GL(void,GenTextures,(GLsizei,GLuint*));
 MILK_GL(void,DeleteTextures,(GLsizei,const GLuint*));
 MILK_GL(void,BindTexture,(GLenum,GLuint));
 MILK_GL(void,TexParameteri,(GLenum,GLenum,GLint));
 MILK_GL(void,TexImage2D,(GLenum,GLint,GLint,GLsizei,GLsizei,GLint,GLenum,GLenum,const void*));
 MILK_GL(void,TexSubImage2D,(GLenum,GLint,GLint,GLint,GLsizei,GLsizei,GLenum,GLenum,const void*));
 MILK_GL(void,CopyTexSubImage2D,(GLenum,GLint,GLint,GLint,GLint,GLint,GLsizei,GLsizei));
 MILK_GL(void,BindFramebuffer,(GLenum,GLuint));
 MILK_GL(void,ReadBuffer,(GLenum));
 MILK_GL(void,DrawBuffer,(GLenum));
 MILK_GL(void,ActiveTexture,(GLenum));
 MILK_GL(GLuint,CreateShader,(GLenum));
 MILK_GL(void,ShaderSource,(GLuint,GLsizei,const GLchar* const*,const GLint*));
 MILK_GL(void,CompileShader,(GLuint));
 MILK_GL(void,GetShaderiv,(GLuint,GLenum,GLint*));
 MILK_GL(void,GetShaderInfoLog,(GLuint,GLsizei,GLsizei*,GLchar*));
 MILK_GL(void,DeleteShader,(GLuint));
 MILK_GL(GLuint,CreateProgram,());
 MILK_GL(void,AttachShader,(GLuint,GLuint));
 MILK_GL(void,LinkProgram,(GLuint));
 MILK_GL(void,GetProgramiv,(GLuint,GLenum,GLint*));
 MILK_GL(void,GetProgramInfoLog,(GLuint,GLsizei,GLsizei*,GLchar*));
 MILK_GL(void,DeleteProgram,(GLuint));
 MILK_GL(void,UseProgram,(GLuint));
 MILK_GL(GLint,GetUniformLocation,(GLuint,const GLchar*));
 MILK_GL(void,Uniform1i,(GLint,GLint));
 MILK_GL(void,Uniform1f,(GLint,GLfloat));
 MILK_GL(void,Uniform1fv,(GLint,GLsizei,const GLfloat*));
 MILK_GL(void,GenVertexArrays,(GLsizei,GLuint*));
 MILK_GL(void,BindVertexArray,(GLuint));
 MILK_GL(void,DeleteVertexArrays,(GLsizei,const GLuint*));
 MILK_GL(void,DrawArrays,(GLenum,GLint,GLsizei));
 MILK_GL(void,Viewport,(GLint,GLint,GLsizei,GLsizei));
 MILK_GL(void,Disable,(GLenum));
 MILK_GL(void,ColorMask,(GLboolean,GLboolean,GLboolean,GLboolean));
 MILK_GL(void,Finish,());
 MILK_GL(void,GenFramebuffers,(GLsizei,GLuint*));
 MILK_GL(void,DeleteFramebuffers,(GLsizei,const GLuint*));
 MILK_GL(void,FramebufferTexture2D,(GLenum,GLenum,GLenum,GLuint,GLint));
 MILK_GL(GLenum,CheckFramebufferStatus,(GLenum));
 MILK_GL(void,BlitFramebuffer,(GLint,GLint,GLint,GLint,GLint,GLint,GLint,GLint,GLbitfield,GLenum));
 MILK_GL(void,ReadPixels,(GLint,GLint,GLsizei,GLsizei,GLenum,GLenum,void*));
 MILK_GL(void,PixelStorei,(GLenum,GLint));
 MILK_GL(void,BindBuffer,(GLenum,GLuint));
 MILK_GL(void,GenBuffers,(GLsizei,GLuint*));
 MILK_GL(void,DeleteBuffers,(GLsizei,const GLuint*));
 MILK_GL(void,BufferData,(GLenum,GLsizeiptr,const void*,GLenum));
 MILK_GL(void*,MapBufferRange,(GLenum,GLintptr,GLsizeiptr,GLbitfield));
 MILK_GL(GLboolean,UnmapBuffer,(GLenum));
 MILK_GL(GLsync,FenceSync,(GLenum,GLbitfield));
 MILK_GL(GLenum,ClientWaitSync,(GLsync,GLbitfield,GLuint64));
 MILK_GL(void,DeleteSync,(GLsync));
#undef MILK_GL
 GLuint program=0,vao=0,thumb_tex=0,thumb_read=0,thumb_draw=0,history=0;
 GLuint gen_program=0,gen_fbo=0,gen_scaled_tex=0,gen_scaled_fbo=0;int gen_w=0,gen_h=0;GLint gen_scene=-1,gen_phase=-1,gen_aspect=-1,gen_params=-1,gen_bands=-1;bool gen_failed=false;
 GLuint video_tex=0;int video_w=0,video_h=0;bool video_valid=false;
 GLint video_opacity=-1,video_mode=-1;
 bool history_valid=false;
 struct Readback { GLuint pbo=0;GLsync fence=nullptr; };
 std::array<std::array<Readback,3>,2> readbacks{};
 std::array<unsigned,2> next_read{};
 std::array<GLuint,2> tex{};
 int width=0,height=0;
 GLint mixloc=-1,blackloc=-1,fxloc=-1,energyloc=-1,timeloc=-1;
 GLuint compile(GLenum type,const char* src){
  GLuint shader=CreateShader(type);ShaderSource(shader,1,&src,nullptr);CompileShader(shader);
  GLint ok=0;GetShaderiv(shader,GL_COMPILE_STATUS,&ok);
  if(!ok){char log[2048]{};GetShaderInfoLog(shader,sizeof(log),nullptr,log);DeleteShader(shader);throw std::runtime_error(log);}
  return shader;
 }
public:
 DeckMixer(){
  const char* vs=R"GL(#version 330 core
out vec2 uv;
void main(){vec2 p=vec2(float((gl_VertexID<<1)&2),float(gl_VertexID&2));uv=p;gl_Position=vec4(p*2.0-1.0,0.0,1.0);}
)GL";
  const char* fs=R"GL(#version 330 core
in vec2 uv;out vec4 color;
uniform sampler2D deckA;uniform sampler2D deckB;uniform float crossfade;uniform float blackout;
uniform sampler2D historyTex;
uniform sampler2D videoTex;uniform float videoOpacity;uniform int videoMode;
uniform float fx[9];uniform float energy;uniform float clockTime;
const float PI=3.14159265359;
vec3 decks(vec2 p){
 p=clamp(p,vec2(0.0),vec2(1.0));
 vec3 a=texture(deckA,p).rgb,b=texture(deckB,p).rgb;
 float f=crossfade;
 if(fx[7]>0.001 && f>0.0 && f<1.0){
  float lum=dot(b,vec3(0.2126,0.7152,0.0722));
  float threshold=mix(1.2,-0.2,f);
  f=mix(f,smoothstep(threshold-0.12,threshold+0.12,lum),fx[7]);
 }
 return mix(a,b,f);
}
void main(){
 if(blackout>0.5){color=vec4(0,0,0,1);return;}
 vec2 p=uv;vec2 q=p-0.5;
 if(fx[0]>0.001){
  float sectors=2.0+floor(fx[0]*10.0);
  float wedge=2.0*PI/sectors;
  float angle=abs(mod(atan(q.y,q.x)+wedge*0.5,wedge)-wedge*0.5);
  vec2 folded=vec2(cos(angle),sin(angle))*length(q);
  p=mix(p,folded+0.5,smoothstep(0.0,0.12,fx[0]));
 }
 if(fx[1]>0.001)p.x=mix(p.x,abs(p.x-0.5)+0.5,fx[1]);
 if(fx[4]>0.001){
  float force=fx[4]*(0.015+0.045*energy);
  p+=force*vec2(sin(p.y*18.0+clockTime*1.7),cos(p.x*15.0-clockTime*1.3));
 }
 if(fx[2]>0.001){float cells=mix(360.0,16.0,fx[2]);vec2 g=vec2(cells,cells*0.5625);p=(floor(p*g)+0.5)/g;}
 vec3 c=decks(p);
 if(fx[3]>0.001){vec2 d=(uv-0.5)*fx[3]*(0.018+energy*0.018);c.r=decks(p+d).r;c.b=decks(p-d).b;}
 if(fx[5]>0.001){
  vec3 axis=normalize(vec3(1.0));
  float a=fx[5]*2.0*PI;
  c=c*cos(a)+cross(axis,c)*sin(a)+axis*dot(axis,c)*(1.0-cos(a));
 }
 if(fx[6]>0.001){
  vec2 d=vec2(0.003+0.005*fx[6],0.0);
  vec3 glow=(max(decks(p+d)-0.58,0.0)+max(decks(p-d)-0.58,0.0)+max(decks(p+d.yx)-0.58,0.0)+max(decks(p-d.yx)-0.58,0.0))*0.25;
  c+=glow*fx[6]*1.8;
 }
 if(fx[8]>0.001){
  vec2 h=(uv-0.5)*(1.0-0.012*fx[8])+0.5;
  c=mix(c,texture(historyTex,h).rgb,fx[8]*0.88);
 }
 // Video is an independent post-FX layer. Feedback captures the final mix.
 if(videoOpacity>0.001){
  vec3 v=texture(videoTex,vec2(uv.x,1.0-uv.y)).rgb;
  vec3 layer=v;float alpha=videoOpacity;
  if(videoMode==1)layer=1.0-(1.0-c)*(1.0-v);
  else if(videoMode==2)layer=min(c+v,1.0);
  else if(videoMode==3)layer=c*v;
  else if(videoMode==4)layer=abs(c-v);
  else if(videoMode==5)alpha*=smoothstep(0.08,0.42,dot(v,vec3(0.2126,0.7152,0.0722)));
  c=mix(c,layer,alpha);
 }
 color=vec4(clamp(c,0.0,1.0),1.0);
}
)GL";
  GLuint v=compile(GL_VERTEX_SHADER,vs),f=compile(GL_FRAGMENT_SHADER,fs);
  program=CreateProgram();AttachShader(program,v);AttachShader(program,f);LinkProgram(program);DeleteShader(v);DeleteShader(f);
  GLint ok=0;GetProgramiv(program,GL_LINK_STATUS,&ok);
  if(!ok){char log[2048]{};GetProgramInfoLog(program,sizeof(log),nullptr,log);DeleteProgram(program);program=0;throw std::runtime_error(log);}
  GenVertexArrays(1,&vao);UseProgram(program);Uniform1i(GetUniformLocation(program,"deckA"),0);Uniform1i(GetUniformLocation(program,"deckB"),1);
  mixloc=GetUniformLocation(program,"crossfade");blackloc=GetUniformLocation(program,"blackout");fxloc=GetUniformLocation(program,"fx[0]");energyloc=GetUniformLocation(program,"energy");timeloc=GetUniformLocation(program,"clockTime");Uniform1i(GetUniformLocation(program,"historyTex"),2);Uniform1i(GetUniformLocation(program,"videoTex"),3);video_opacity=GetUniformLocation(program,"videoOpacity");video_mode=GetUniformLocation(program,"videoMode");UseProgram(0);
 }
 ~DeckMixer(){if(gen_scaled_tex)DeleteTextures(1,&gen_scaled_tex);if(gen_scaled_fbo)DeleteFramebuffers(1,&gen_scaled_fbo);if(gen_fbo)DeleteFramebuffers(1,&gen_fbo);if(gen_program)DeleteProgram(gen_program);if(video_tex)DeleteTextures(1,&video_tex);for(auto& ring:readbacks)for(auto& slot:ring){if(slot.fence)DeleteSync(slot.fence);if(slot.pbo)DeleteBuffers(1,&slot.pbo);}if(history)DeleteTextures(1,&history);if(thumb_tex)DeleteTextures(1,&thumb_tex);if(thumb_read)DeleteFramebuffers(1,&thumb_read);if(thumb_draw)DeleteFramebuffers(1,&thumb_draw);if(tex[0])DeleteTextures(2,tex.data());if(vao)DeleteVertexArrays(1,&vao);if(program)DeleteProgram(program);}
 DeckMixer(const DeckMixer&)=delete;DeckMixer& operator=(const DeckMixer&)=delete;
 void resize(int w,int h){
  if(w==width&&h==height)return;
  width=w;height=h;history_valid=false;if(history){DeleteTextures(1,&history);history=0;}
  if(!tex[0])GenTextures(2,tex.data());
  ActiveTexture(GL_TEXTURE0);
  for(auto t:tex){BindTexture(GL_TEXTURE_2D,t);TexParameteri(GL_TEXTURE_2D,GL_TEXTURE_MIN_FILTER,GL_LINEAR);TexParameteri(GL_TEXTURE_2D,GL_TEXTURE_MAG_FILTER,GL_LINEAR);TexParameteri(GL_TEXTURE_2D,GL_TEXTURE_WRAP_S,GL_CLAMP_TO_EDGE);TexParameteri(GL_TEXTURE_2D,GL_TEXTURE_WRAP_T,GL_CLAMP_TO_EDGE);TexImage2D(GL_TEXTURE_2D,0,GL_RGBA8,w,h,0,GL_RGBA,GL_UNSIGNED_BYTE,nullptr);}
  BindTexture(GL_TEXTURE_2D,0);
 }
 void capture(unsigned deck){
  BindFramebuffer(GL_READ_FRAMEBUFFER,0);ReadBuffer(GL_BACK);ActiveTexture(GL_TEXTURE0);BindTexture(GL_TEXTURE_2D,tex.at(deck));
  CopyTexSubImage2D(GL_TEXTURE_2D,0,0,0,0,0,width,height);BindTexture(GL_TEXTURE_2D,0);
 }
 const std::array<GLuint,2>& textures()const{return tex;}
 bool generator_ready(){
  if(gen_failed)return false;if(gen_program)return true;
  GLuint v=0,f=0,p=0;
  try{
   v=compile(GL_VERTEX_SHADER,MilkGeneratorVertex);f=compile(GL_FRAGMENT_SHADER,MilkGeneratorFragment);
   p=CreateProgram();AttachShader(p,v);AttachShader(p,f);LinkProgram(p);
   GLint ok=0;GetProgramiv(p,GL_LINK_STATUS,&ok);
   if(!ok){char log[2048]{};GetProgramInfoLog(p,sizeof(log),nullptr,log);throw std::runtime_error(log);}
   gen_program=p;gen_scene=GetUniformLocation(p,"scene");gen_phase=GetUniformLocation(p,"phase");gen_aspect=GetUniformLocation(p,"aspect");
   gen_params=GetUniformLocation(p,"params[0]");gen_bands=GetUniformLocation(p,"bands[0]");
   GenFramebuffers(1,&gen_fbo);
  }catch(const std::exception& e){if(p)DeleteProgram(p);gen_program=0;gen_failed=true;std::fprintf(stderr,"MILK native visual shader: %s\n",e.what());}
  if(v)DeleteShader(v);if(f)DeleteShader(f);return gen_program!=0;
 }
 bool generate(unsigned deck,const MilkGenerator& g,const std::array<float,4>& bands){
  if(g.mode==0||!generator_ready()||width<=0||height<=0)return false;
  // Optional 1080p internal render ceiling; the final deck texture and
  // audience compositor remain at full drawable resolution.
  static const std::string quality=[](){const char* q=std::getenv("ROVE_MILK_GEN_QUALITY");return q?std::string(q):"auto";}();
  int rw=width,rh=height;
  int maxw=width,maxh=height;
  if(quality=="720p"||(quality=="auto"&&g.mode>=7)){maxw=1280;maxh=720;}
  else if(quality=="1080p"){maxw=1920;maxh=1080;}
  if(width>maxw||height>maxh){
   const float scale=std::min(float(maxw)/width,float(maxh)/height);
   rw=std::max(1,int(width*scale));rh=std::max(1,int(height*scale));
  }
  const bool scaled=rw!=width||rh!=height;
  if(scaled){
   if(!gen_scaled_tex){GenTextures(1,&gen_scaled_tex);GenFramebuffers(1,&gen_scaled_fbo);}
   if(gen_w!=rw||gen_h!=rh){
    ActiveTexture(GL_TEXTURE0);BindTexture(GL_TEXTURE_2D,gen_scaled_tex);
    TexParameteri(GL_TEXTURE_2D,GL_TEXTURE_MIN_FILTER,GL_LINEAR);TexParameteri(GL_TEXTURE_2D,GL_TEXTURE_MAG_FILTER,GL_LINEAR);
    TexImage2D(GL_TEXTURE_2D,0,GL_RGBA8,rw,rh,0,GL_RGBA,GL_UNSIGNED_BYTE,nullptr);BindTexture(GL_TEXTURE_2D,0);gen_w=rw;gen_h=rh;
   }
   BindFramebuffer(GL_FRAMEBUFFER,gen_scaled_fbo);FramebufferTexture2D(GL_FRAMEBUFFER,GL_COLOR_ATTACHMENT0,GL_TEXTURE_2D,gen_scaled_tex,0);DrawBuffer(GL_COLOR_ATTACHMENT0);
  }else{
   BindFramebuffer(GL_FRAMEBUFFER,gen_fbo);FramebufferTexture2D(GL_FRAMEBUFFER,GL_COLOR_ATTACHMENT0,GL_TEXTURE_2D,tex.at(deck),0);DrawBuffer(GL_COLOR_ATTACHMENT0);
  }
  bool ok=CheckFramebufferStatus(GL_FRAMEBUFFER)==GL_FRAMEBUFFER_COMPLETE;
  if(ok){
   Viewport(0,0,rw,rh);Disable(GL_BLEND);Disable(GL_DEPTH_TEST);Disable(GL_CULL_FACE);Disable(GL_SCISSOR_TEST);Disable(GL_STENCIL_TEST);
   ColorMask(GL_TRUE,GL_TRUE,GL_TRUE,GL_TRUE);UseProgram(gen_program);BindVertexArray(vao);
   Uniform1i(gen_scene,g.mode);Uniform1f(gen_phase,g.phase);Uniform1f(gen_aspect,float(width)/height);
   Uniform1fv(gen_params,4,g.params.data());Uniform1fv(gen_bands,4,bands.data());
   DrawArrays(GL_TRIANGLES,0,3);BindVertexArray(0);UseProgram(0);
   if(scaled){
    BindFramebuffer(GL_READ_FRAMEBUFFER,gen_scaled_fbo);ReadBuffer(GL_COLOR_ATTACHMENT0);
    BindFramebuffer(GL_DRAW_FRAMEBUFFER,gen_fbo);FramebufferTexture2D(GL_DRAW_FRAMEBUFFER,GL_COLOR_ATTACHMENT0,GL_TEXTURE_2D,tex.at(deck),0);DrawBuffer(GL_COLOR_ATTACHMENT0);
    ok=CheckFramebufferStatus(GL_DRAW_FRAMEBUFFER)==GL_FRAMEBUFFER_COMPLETE;
    if(ok)BlitFramebuffer(0,0,rw,rh,0,0,width,height,GL_COLOR_BUFFER_BIT,GL_LINEAR);
   }
  }
  BindFramebuffer(GL_FRAMEBUFFER,0);DrawBuffer(GL_BACK);ReadBuffer(GL_BACK);return ok;
 }
 void clear_video(){video_valid=false;}
 void upload_video(int w,int h,const unsigned char* rgb){
  ActiveTexture(GL_TEXTURE3);
  if(!video_tex){GenTextures(1,&video_tex);}
  BindTexture(GL_TEXTURE_2D,video_tex);BindBuffer(GL_PIXEL_UNPACK_BUFFER,0);PixelStorei(GL_UNPACK_ALIGNMENT,1);
  if(w!=video_w||h!=video_h){
   TexParameteri(GL_TEXTURE_2D,GL_TEXTURE_MIN_FILTER,GL_LINEAR);TexParameteri(GL_TEXTURE_2D,GL_TEXTURE_MAG_FILTER,GL_LINEAR);
   TexParameteri(GL_TEXTURE_2D,GL_TEXTURE_WRAP_S,GL_CLAMP_TO_EDGE);TexParameteri(GL_TEXTURE_2D,GL_TEXTURE_WRAP_T,GL_CLAMP_TO_EDGE);
   TexImage2D(GL_TEXTURE_2D,0,GL_RGB8,w,h,0,GL_RGB,GL_UNSIGNED_BYTE,rgb);video_w=w;video_h=h;
  }else TexSubImage2D(GL_TEXTURE_2D,0,0,0,w,h,GL_RGB,GL_UNSIGNED_BYTE,rgb);
  PixelStorei(GL_UNPACK_ALIGNMENT,4);BindTexture(GL_TEXTURE_2D,0);ActiveTexture(GL_TEXTURE0);video_valid=true;
 }
 void draw(const std::array<GLuint,2>& source,int w,int h,float blend,bool black,const MilkFx* fx=nullptr,const MilkVideo* video=nullptr){
  BindFramebuffer(GL_FRAMEBUFFER,0);DrawBuffer(GL_BACK);Viewport(0,0,w,h);
  Disable(GL_BLEND);Disable(GL_DEPTH_TEST);Disable(GL_CULL_FACE);Disable(GL_SCISSOR_TEST);Disable(GL_STENCIL_TEST);
  ColorMask(GL_TRUE,GL_TRUE,GL_TRUE,GL_TRUE);
  UseProgram(program);BindVertexArray(vao);
  ActiveTexture(GL_TEXTURE0);BindTexture(GL_TEXTURE_2D,source[0]);
  ActiveTexture(GL_TEXTURE1);BindTexture(GL_TEXTURE_2D,source[1]);
  std::array<float,9> values{};
  if(fx&&!fx->bypass)values=fx->amount;
  const bool record_history=fx&&!black&&values[8]>0.001f;
  if(record_history&&!history){
   GenTextures(1,&history);ActiveTexture(GL_TEXTURE2);BindTexture(GL_TEXTURE_2D,history);
   TexParameteri(GL_TEXTURE_2D,GL_TEXTURE_MIN_FILTER,GL_LINEAR);TexParameteri(GL_TEXTURE_2D,GL_TEXTURE_MAG_FILTER,GL_LINEAR);
   TexParameteri(GL_TEXTURE_2D,GL_TEXTURE_WRAP_S,GL_CLAMP_TO_EDGE);TexParameteri(GL_TEXTURE_2D,GL_TEXTURE_WRAP_T,GL_CLAMP_TO_EDGE);
   TexImage2D(GL_TEXTURE_2D,0,GL_RGBA8,w,h,0,GL_RGBA,GL_UNSIGNED_BYTE,nullptr);
  }
  ActiveTexture(GL_TEXTURE2);BindTexture(GL_TEXTURE_2D,history?history:source[0]);
  if(!history_valid)values[8]=0.f;
  Uniform1fv(fxloc,9,values.data());Uniform1f(energyloc,fx&&fx->reactive?fx->energy:0.f);Uniform1f(timeloc,fx?fx->time:0.f);
  ActiveTexture(GL_TEXTURE3);BindTexture(GL_TEXTURE_2D,video_valid?video_tex:source[0]);
  Uniform1f(video_opacity,video&&video->enabled&&video_valid?video->opacity:0.f);
  Uniform1i(video_mode,video?video->mode:0);
  Uniform1f(mixloc,blend);Uniform1f(blackloc,black?1.f:0.f);DrawArrays(GL_TRIANGLES,0,3);
  BindTexture(GL_TEXTURE_2D,0);ActiveTexture(GL_TEXTURE2);
  if(record_history){
   BindFramebuffer(GL_READ_FRAMEBUFFER,0);ReadBuffer(GL_BACK);
   CopyTexSubImage2D(GL_TEXTURE_2D,0,0,0,0,0,w,h);history_valid=true;
  }else if(fx)history_valid=false;
  BindTexture(GL_TEXTURE_2D,0);ActiveTexture(GL_TEXTURE1);
  BindTexture(GL_TEXTURE_2D,0);ActiveTexture(GL_TEXTURE0);BindTexture(GL_TEXTURE_2D,0);BindVertexArray(0);UseProgram(0);
 }
 // Small, rate-limited operator thumbnails. Never read a full UHD frame to CPU.
 static constexpr int ThumbW=160,ThumbH=90;
 static constexpr size_t ThumbBytes=ThumbW*ThumbH*3;
 bool thumbnail(unsigned deck,std::array<unsigned char,ThumbW*ThumbH*3>& rgb){
  if(width<=0||height<=0)return false;
  auto& slot=readbacks.at(deck).at(next_read.at(deck));
  bool ready=false;
  if(slot.fence){
   const auto state=ClientWaitSync(slot.fence,0,0);
   if(state==GL_TIMEOUT_EXPIRED)return false;
   if(state==GL_ALREADY_SIGNALED||state==GL_CONDITION_SATISFIED){
    BindBuffer(GL_PIXEL_PACK_BUFFER,slot.pbo);
    if(void* p=MapBufferRange(GL_PIXEL_PACK_BUFFER,0,ThumbBytes,GL_MAP_READ_BIT)){std::memcpy(rgb.data(),p,ThumbBytes);ready=UnmapBuffer(GL_PIXEL_PACK_BUFFER)==GL_TRUE;}
    BindBuffer(GL_PIXEL_PACK_BUFFER,0);
   }
   DeleteSync(slot.fence);slot.fence=nullptr;
  }
  if(!slot.pbo){GenBuffers(1,&slot.pbo);BindBuffer(GL_PIXEL_PACK_BUFFER,slot.pbo);BufferData(GL_PIXEL_PACK_BUFFER,ThumbBytes,nullptr,GL_STREAM_READ);BindBuffer(GL_PIXEL_PACK_BUFFER,0);}
  if(!thumb_tex){
   GenTextures(1,&thumb_tex);ActiveTexture(GL_TEXTURE0);BindTexture(GL_TEXTURE_2D,thumb_tex);
   TexParameteri(GL_TEXTURE_2D,GL_TEXTURE_MIN_FILTER,GL_LINEAR);TexParameteri(GL_TEXTURE_2D,GL_TEXTURE_MAG_FILTER,GL_LINEAR);
   TexImage2D(GL_TEXTURE_2D,0,GL_RGBA8,ThumbW,ThumbH,0,GL_RGBA,GL_UNSIGNED_BYTE,nullptr);BindTexture(GL_TEXTURE_2D,0);
   GenFramebuffers(1,&thumb_read);GenFramebuffers(1,&thumb_draw);
  }
  BindFramebuffer(GL_READ_FRAMEBUFFER,thumb_read);FramebufferTexture2D(GL_READ_FRAMEBUFFER,GL_COLOR_ATTACHMENT0,GL_TEXTURE_2D,tex.at(deck),0);ReadBuffer(GL_COLOR_ATTACHMENT0);
  BindFramebuffer(GL_DRAW_FRAMEBUFFER,thumb_draw);FramebufferTexture2D(GL_DRAW_FRAMEBUFFER,GL_COLOR_ATTACHMENT0,GL_TEXTURE_2D,thumb_tex,0);DrawBuffer(GL_COLOR_ATTACHMENT0);
  bool ok=CheckFramebufferStatus(GL_READ_FRAMEBUFFER)==GL_FRAMEBUFFER_COMPLETE&&CheckFramebufferStatus(GL_DRAW_FRAMEBUFFER)==GL_FRAMEBUFFER_COMPLETE;
  if(ok){
   Disable(GL_SCISSOR_TEST);BlitFramebuffer(0,0,width,height,0,ThumbH,ThumbW,0,GL_COLOR_BUFFER_BIT,GL_LINEAR);
   BindFramebuffer(GL_READ_FRAMEBUFFER,thumb_draw);ReadBuffer(GL_COLOR_ATTACHMENT0);BindBuffer(GL_PIXEL_PACK_BUFFER,slot.pbo);PixelStorei(GL_PACK_ALIGNMENT,1);
   ReadPixels(0,0,ThumbW,ThumbH,GL_RGB,GL_UNSIGNED_BYTE,nullptr);slot.fence=FenceSync(GL_SYNC_GPU_COMMANDS_COMPLETE,0);PixelStorei(GL_PACK_ALIGNMENT,4);BindBuffer(GL_PIXEL_PACK_BUFFER,0);
   next_read[deck]=(next_read[deck]+1)%3;
  }
  BindFramebuffer(GL_FRAMEBUFFER,0);DrawBuffer(GL_BACK);ReadBuffer(GL_BACK);return ready;
 }
 // Preview is optional; synchronize shared GL objects across two contexts.
 void finish(){Finish();}
};
