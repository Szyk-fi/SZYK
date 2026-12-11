#pragma once
#include <vector>
#include "../milk/preview_pipe.hpp"
// Downsample on the GPU, then asynchronously transfer only a small monitor.
// Never wait for a GPU fence: an overdue preview is dropped.
class LiquidPreview {
 GLuint tex=0,fb=0,pbo[2]{};
 GLsync fence[2]{};
 unsigned next=0;
 bool enabled=false;
public:
 // 640x360 is a 3x enlargement to the 1080p panel and 6x to the 4K viewer (was 320x180). Keep in step
 // with THUMB_W/THUMB_H in src/apps/liquid_light.rs: the receiver rejects any other frame size.
 static constexpr int W=640,H=360,Bytes=W*H*3;
 explicit LiquidPreview(bool on):enabled(on){
  if(!on)return;
  glGenTextures(1,&tex);glBindTexture(GL_TEXTURE_2D,tex);
  glTexImage2D(GL_TEXTURE_2D,0,GL_RGB8,W,H,0,GL_RGB,GL_UNSIGNED_BYTE,nullptr);
  glGenFramebuffers(1,&fb);glBindFramebuffer(GL_FRAMEBUFFER,fb);
  glFramebufferTexture2D(GL_FRAMEBUFFER,GL_COLOR_ATTACHMENT0,GL_TEXTURE_2D,tex,0);
  enabled=glCheckFramebufferStatus(GL_FRAMEBUFFER)==GL_FRAMEBUFFER_COMPLETE;
  glGenBuffers(2,pbo);for(auto p:pbo){glBindBuffer(GL_PIXEL_PACK_BUFFER,p);glBufferData(GL_PIXEL_PACK_BUFFER,Bytes,nullptr,GL_STREAM_READ);}
  glBindBuffer(GL_PIXEL_PACK_BUFFER,0);glBindFramebuffer(GL_FRAMEBUFFER,0);
 }
 ~LiquidPreview(){for(auto f:fence)if(f)glDeleteSync(f);glDeleteBuffers(2,pbo);if(fb)glDeleteFramebuffers(1,&fb);if(tex)glDeleteTextures(1,&tex);}
 void poll(PreviewPipe& pipe){
  if(!enabled)return;
  for(unsigned k=0;k<2;k++){
   if(!fence[k])continue;
   GLenum status=glClientWaitSync(fence[k],0,0);
   if(status==GL_TIMEOUT_EXPIRED)continue;
   glDeleteSync(fence[k]);fence[k]=nullptr;
   if(status==GL_WAIT_FAILED)continue;
   glBindBuffer(GL_PIXEL_PACK_BUFFER,pbo[k]);
   auto src=static_cast<const unsigned char*>(glMapBufferRange(GL_PIXEL_PACK_BUFFER,0,Bytes,GL_MAP_READ_BIT));
   if(src){static std::vector<unsigned char> rgb(Bytes);for(int y=0;y<H;y++)std::copy_n(src+(H-1-y)*W*3,W*3,rgb.data()+y*W*3);glUnmapBuffer(GL_PIXEL_PACK_BUFFER);pipe.frame(0,rgb.data(),rgb.size());}
   glBindBuffer(GL_PIXEL_PACK_BUFFER,0);
  }
 }
 void capture(int width,int height){
  if(!enabled||fence[next])return;
  glBindFramebuffer(GL_READ_FRAMEBUFFER,0);glReadBuffer(GL_BACK);
  glBindFramebuffer(GL_DRAW_FRAMEBUFFER,fb);glDrawBuffer(GL_COLOR_ATTACHMENT0);
  glBlitFramebuffer(0,0,width,height,0,0,W,H,GL_COLOR_BUFFER_BIT,GL_LINEAR);
  glBindFramebuffer(GL_READ_FRAMEBUFFER,fb);glReadBuffer(GL_COLOR_ATTACHMENT0);
  glBindBuffer(GL_PIXEL_PACK_BUFFER,pbo[next]);glPixelStorei(GL_PACK_ALIGNMENT,1);
  glReadPixels(0,0,W,H,GL_RGB,GL_UNSIGNED_BYTE,nullptr);
  fence[next]=glFenceSync(GL_SYNC_GPU_COMMANDS_COMPLETE,0);glFlush();next^=1;
  glBindBuffer(GL_PIXEL_PACK_BUFFER,0);glPixelStorei(GL_PACK_ALIGNMENT,4);
  glBindFramebuffer(GL_FRAMEBUFFER,0);glReadBuffer(GL_BACK);glDrawBuffer(GL_BACK);
 }
};
