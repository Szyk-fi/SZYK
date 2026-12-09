#pragma once
#include <SDL.h>
#include <SDL_opengl.h>
#ifndef APIENTRY
#define APIENTRY
#endif
#include <array>
#include <cstdio>
#include <stdexcept>
#include <string>

// projectM 4.1.8 renders to framebuffer 0. Capture each deck's BACK buffer
// to a GPU texture before swapping; no CPU pixel readback.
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
#undef MILK_GL
 GLuint program=0,vao=0,thumb_tex=0,thumb_read=0,thumb_draw=0;
 std::array<GLuint,2> tex{};
 int width=0,height=0;
 GLint mixloc=-1,blackloc=-1;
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
void main(){vec3 a=texture(deckA,uv).rgb;vec3 b=texture(deckB,uv).rgb;color=vec4(mix(a,b,crossfade)*(1.0-blackout),1.0);}
)GL";
  GLuint v=compile(GL_VERTEX_SHADER,vs),f=compile(GL_FRAGMENT_SHADER,fs);
  program=CreateProgram();AttachShader(program,v);AttachShader(program,f);LinkProgram(program);DeleteShader(v);DeleteShader(f);
  GLint ok=0;GetProgramiv(program,GL_LINK_STATUS,&ok);
  if(!ok){char log[2048]{};GetProgramInfoLog(program,sizeof(log),nullptr,log);DeleteProgram(program);program=0;throw std::runtime_error(log);}
  GenVertexArrays(1,&vao);UseProgram(program);Uniform1i(GetUniformLocation(program,"deckA"),0);Uniform1i(GetUniformLocation(program,"deckB"),1);
  mixloc=GetUniformLocation(program,"crossfade");blackloc=GetUniformLocation(program,"blackout");UseProgram(0);
 }
 ~DeckMixer(){if(thumb_tex)DeleteTextures(1,&thumb_tex);if(thumb_read)DeleteFramebuffers(1,&thumb_read);if(thumb_draw)DeleteFramebuffers(1,&thumb_draw);if(tex[0])DeleteTextures(2,tex.data());if(vao)DeleteVertexArrays(1,&vao);if(program)DeleteProgram(program);}
 DeckMixer(const DeckMixer&)=delete;DeckMixer& operator=(const DeckMixer&)=delete;
 void resize(int w,int h){
  if(w==width&&h==height)return;
  width=w;height=h;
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
 void draw(const std::array<GLuint,2>& source,int w,int h,float blend,bool black){
  BindFramebuffer(GL_FRAMEBUFFER,0);DrawBuffer(GL_BACK);Viewport(0,0,w,h);
  Disable(GL_BLEND);Disable(GL_DEPTH_TEST);Disable(GL_CULL_FACE);Disable(GL_SCISSOR_TEST);Disable(GL_STENCIL_TEST);
  ColorMask(GL_TRUE,GL_TRUE,GL_TRUE,GL_TRUE);
  UseProgram(program);BindVertexArray(vao);
  ActiveTexture(GL_TEXTURE0);BindTexture(GL_TEXTURE_2D,source[0]);
  ActiveTexture(GL_TEXTURE1);BindTexture(GL_TEXTURE_2D,source[1]);
  Uniform1f(mixloc,blend);Uniform1f(blackloc,black?1.f:0.f);DrawArrays(GL_TRIANGLES,0,3);
  BindTexture(GL_TEXTURE_2D,0);ActiveTexture(GL_TEXTURE0);BindTexture(GL_TEXTURE_2D,0);BindVertexArray(0);UseProgram(0);
 }
 // Small, rate-limited operator thumbnails. Never read a full UHD frame to CPU.
 static constexpr int ThumbW=160,ThumbH=90;
 bool thumbnail(unsigned deck,std::array<unsigned char,ThumbW*ThumbH*3>& rgb){
  if(width<=0||height<=0)return false;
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
   BindFramebuffer(GL_READ_FRAMEBUFFER,thumb_draw);ReadBuffer(GL_COLOR_ATTACHMENT0);BindBuffer(GL_PIXEL_PACK_BUFFER,0);PixelStorei(GL_PACK_ALIGNMENT,1);
   ReadPixels(0,0,ThumbW,ThumbH,GL_RGB,GL_UNSIGNED_BYTE,rgb.data());PixelStorei(GL_PACK_ALIGNMENT,4);
  }
  BindFramebuffer(GL_FRAMEBUFFER,0);DrawBuffer(GL_BACK);ReadBuffer(GL_BACK);return ok;
 }
 // Preview is optional; synchronize shared GL objects across two contexts.
 void finish(){Finish();}
};
