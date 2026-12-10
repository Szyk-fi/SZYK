#pragma once
#include <atomic>
#include <mutex>
#include <thread>
#include <vector>
#include <fstream>
#include <spawn.h>
#include <signal.h>
#include <sys/wait.h>
extern char **environ;
// Optional file/live-source decoder. FFmpeg must be installed separately.
// No shell invocation; a path is passed as one argument.
class LiquidVideo {
 static constexpr int W=640,H=360,Bytes=W*H*3;
 GLuint tex=0;pid_t pid=-1;int fd=-1;
 std::atomic<bool> stop{false};std::mutex lock;
 std::vector<unsigned char> latest;std::thread reader;
 bool ready=false;
 std::ifstream raw;
 std::vector<unsigned char> rawFrame;
public:
 LiquidVideo(){
  glGenTextures(1,&tex);glBindTexture(GL_TEXTURE_2D,tex);
  glTexImage2D(GL_TEXTURE_2D,0,GL_RGB8,W,H,0,GL_RGB,GL_UNSIGNED_BYTE,nullptr);
  glTexParameteri(GL_TEXTURE_2D,GL_TEXTURE_MIN_FILTER,GL_LINEAR);glTexParameteri(GL_TEXTURE_2D,GL_TEXTURE_MAG_FILTER,GL_LINEAR);
  glTexParameteri(GL_TEXTURE_2D,GL_TEXTURE_WRAP_S,GL_CLAMP_TO_EDGE);glTexParameteri(GL_TEXTURE_2D,GL_TEXTURE_WRAP_T,GL_CLAMP_TO_EDGE);
 }
 bool start(const char* path){
  if(!path||!*path||pid>0)return false;
  int p[2];if(pipe(p))return false;
  posix_spawn_file_actions_t actions;posix_spawn_file_actions_init(&actions);
  posix_spawn_file_actions_adddup2(&actions,p[1],STDOUT_FILENO);
  posix_spawn_file_actions_addclose(&actions,p[0]);posix_spawn_file_actions_addclose(&actions,p[1]);
  const char* args[]={"ffmpeg","-nostdin","-loglevel","error","-re","-stream_loop","-1","-i",path,"-an","-vf","scale=640:360:force_original_aspect_ratio=decrease,pad=640:360:(ow-iw)/2:(oh-ih)/2,fps=30","-pix_fmt","rgb24","-f","rawvideo","pipe:1",nullptr};
  std::array<char*,32> argv{};static_assert(sizeof(args)/sizeof(args[0])<=32);for(size_t k=0;k<sizeof(args)/sizeof(args[0]);k++)argv[k]=const_cast<char*>(args[k]);
  int result=posix_spawnp(&pid,"ffmpeg",&actions,nullptr,argv.data(),environ);
  posix_spawn_file_actions_destroy(&actions);close(p[1]);if(result){close(p[0]);pid=-1;return false;}fd=p[0];
  reader=std::thread([this]{
   std::vector<unsigned char> frame(Bytes);
   while(!stop){size_t at=0;while(at<frame.size()&&!stop){ssize_t n=read(fd,frame.data()+at,frame.size()-at);if(n<=0)return;at+=size_t(n);}
    if(at==frame.size()){std::lock_guard<std::mutex> g(lock);latest.swap(frame);frame.resize(Bytes);}
   }
  });return true;
 }
 bool startRaw(const char* path){
  if(!path||!*path)return false;
  raw.open(path,std::ios::binary);if(!raw)throw std::runtime_error("Cannot open synchronized raw video");
  rawFrame.resize(Bytes);return true;
 }
 void advanceRaw(){
  glActiveTexture(GL_TEXTURE12);glBindTexture(GL_TEXTURE_2D,tex);
  if(raw.is_open()){
   if(!raw.read(reinterpret_cast<char*>(rawFrame.data()),Bytes))throw std::runtime_error("Synchronized video ended before render");
   glPixelStorei(GL_UNPACK_ALIGNMENT,1);glTexSubImage2D(GL_TEXTURE_2D,0,0,0,W,H,GL_RGB,GL_UNSIGNED_BYTE,rawFrame.data());glPixelStorei(GL_UNPACK_ALIGNMENT,4);ready=true;
  }
  glActiveTexture(GL_TEXTURE0);
 }
 bool bind(GLuint prog){
  std::vector<unsigned char> pixels;
  {std::unique_lock<std::mutex> g(lock,std::try_to_lock);if(g.owns_lock())pixels.swap(latest);}
  glActiveTexture(GL_TEXTURE12);glBindTexture(GL_TEXTURE_2D,tex);
  if(pixels.size()==Bytes){glPixelStorei(GL_UNPACK_ALIGNMENT,1);glTexSubImage2D(GL_TEXTURE_2D,0,0,0,W,H,GL_RGB,GL_UNSIGNED_BYTE,pixels.data());glPixelStorei(GL_UNPACK_ALIGNMENT,4);ready=true;}
  i(prog,"videoTex",12);glActiveTexture(GL_TEXTURE0);return ready;
 }
 ~LiquidVideo(){stop=true;if(pid>0)kill(pid,SIGKILL);if(reader.joinable())reader.join();if(fd>=0)close(fd);if(pid>0)waitpid(pid,nullptr,0);glDeleteTextures(1,&tex);}
};
