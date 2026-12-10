#pragma once
#include <algorithm>
#include <array>
#include <cerrno>
#include <chrono>
#include <condition_variable>
#include <cstdint>
#include <cstdlib>
#include <fcntl.h>
#include <filesystem>
#include <mutex>
#include <poll.h>
#include <signal.h>
#include <spawn.h>
#include <string>
#include <sys/wait.h>
#include <thread>
#include <unistd.h>
#include <vector>
extern char **environ;

// An isolated, silent local-video decoder. All process management and pipe
// reads happen on this worker; no waitpid/read on the GL or audio thread.
class VideoLayer {
public:
 static constexpr int W=960,H=540;
 static constexpr size_t Bytes=size_t(W)*H*3;
 struct Snapshot {uint64_t generation=0;std::string status;};
 struct Frame {uint64_t generation=0;std::vector<unsigned char> rgb;};
private:
 std::mutex mutex;
 std::condition_variable wake;
 bool quitting=false;
 uint64_t generation=0;
 std::string requested,status="STOPPED";
 Frame latest;
 std::thread worker;
 bool cancelled(uint64_t g){std::lock_guard<std::mutex> l(mutex);return quitting||generation!=g;}
 void report(uint64_t g,const char* s){std::lock_guard<std::mutex> l(mutex);if(generation==g)status=s;}
 void deliver(uint64_t g,std::vector<unsigned char>& rgb){
  std::lock_guard<std::mutex> l(mutex);
  if(generation!=g||quitting)return;
  latest.generation=g;latest.rgb.swap(rgb);status="PLAYING";
 }
 static void reap(pid_t pid){
  if(pid<=0)return;
  int st=0;pid_t done;
  do{done=waitpid(pid,&st,WNOHANG);}while(done<0&&errno==EINTR);
  if(done==0){kill(pid,SIGKILL);do{done=waitpid(pid,&st,0);}while(done<0&&errno==EINTR);}
 }
 void decode(const std::string& path,uint64_t g){
  int fds[2];
  if(pipe(fds)!=0){report(g,"PIPE ERROR");return;}
  for(int fd:fds)fcntl(fd,F_SETFD,FD_CLOEXEC);
  int nullfd=open("/dev/null",O_RDWR|O_CLOEXEC);
  if(nullfd<0){close(fds[0]);close(fds[1]);report(g,"PIPE ERROR");return;}
  posix_spawn_file_actions_t actions;
  if(posix_spawn_file_actions_init(&actions)!=0){close(fds[0]);close(fds[1]);close(nullfd);report(g,"SPAWN ERROR");return;}
  posix_spawn_file_actions_adddup2(&actions,nullfd,STDIN_FILENO);
  posix_spawn_file_actions_adddup2(&actions,nullfd,STDERR_FILENO);
  posix_spawn_file_actions_adddup2(&actions,fds[1],STDOUT_FILENO);
  posix_spawn_file_actions_addclose(&actions,fds[0]);
  posix_spawn_file_actions_addclose(&actions,fds[1]);
  posix_spawn_file_actions_addclose(&actions,nullfd);
  const char* configured=std::getenv("ROVE_MILK_FFMPEG");
  std::string exe=configured&&*configured?configured:"ffmpeg";
  // No shell, no network inputs, no audio output. Decode at real-time speed
  // with fixed dimensions and bounded CPU thread counts.
  std::vector<std::string> args={exe,"-nostdin","-hide_banner","-loglevel","error","-threads","2","-filter_threads","1","-protocol_whitelist","file,pipe","-stream_loop","-1","-re","-i",path,"-map","0:v:0","-an","-sn","-dn","-vf","fps=30,scale=960:540:force_original_aspect_ratio=decrease,pad=960:540:(ow-iw)/2:(oh-ih)/2,setsar=1","-pix_fmt","rgb24","-f","rawvideo","pipe:1"};
  std::vector<char*> argv;for(auto& a:args)argv.push_back(a.data());argv.push_back(nullptr);
  pid_t pid=-1;const int error=posix_spawnp(&pid,exe.c_str(),&actions,nullptr,argv.data(),environ);
  posix_spawn_file_actions_destroy(&actions);close(fds[1]);close(nullfd);
  if(error!=0){close(fds[0]);report(g,error==ENOENT?"INSTALL FFMPEG":"SPAWN ERROR");return;}
  const int flags=fcntl(fds[0],F_GETFL);
  if(flags<0||fcntl(fds[0],F_SETFL,flags|O_NONBLOCK)<0){close(fds[0]);reap(pid);report(g,"PIPE ERROR");return;}
  std::vector<unsigned char> rgb(Bytes);size_t used=0;bool failed=false;
  while(!cancelled(g)){
   pollfd p{fds[0],POLLIN,0};int n=poll(&p,1,50);
   if(n<0){if(errno==EINTR)continue;failed=true;break;}
   if(n==0)continue;
   if(p.revents&(POLLIN|POLLHUP)){
    auto count=read(fds[0],rgb.data()+used,Bytes-used);
    if(count==0){failed=true;break;}
    if(count<0){if(errno==EAGAIN||errno==EINTR)continue;failed=true;break;}
    used+=size_t(count);
    if(used==Bytes){deliver(g,rgb);rgb.resize(Bytes);used=0;}
   }else if(p.revents&(POLLERR|POLLNVAL)){failed=true;break;}
  }
  close(fds[0]);reap(pid);
  if(failed&&!cancelled(g)){std::lock_guard<std::mutex> l(mutex);if(generation==g){latest.rgb.clear();status="DECODE FAILED";}}
 }
 void run(){
  uint64_t seen=0;
  for(;;){
   std::string path;uint64_t g;
   {
    std::unique_lock<std::mutex> l(mutex);
    wake.wait(l,[&]{return quitting||generation!=seen;});
    if(quitting)return;
    g=seen=generation;path=requested;
   }
   if(!path.empty())decode(path,g);
  }
 }
public:
 VideoLayer():worker([this]{run();}){}
 ~VideoLayer(){{std::lock_guard<std::mutex> l(mutex);quitting=true;}wake.notify_one();worker.join();}
 VideoLayer(const VideoLayer&)=delete;
 uint64_t select(std::string path){
  std::lock_guard<std::mutex> l(mutex);
  requested=std::move(path);++generation;latest.rgb.clear();
  status=requested.empty()?"STOPPED":"LOADING";wake.notify_one();return generation;
 }
 Snapshot snapshot(){std::lock_guard<std::mutex> l(mutex);return {generation,status};}
 bool take(Frame& f){
  std::lock_guard<std::mutex> l(mutex);if(latest.rgb.empty())return false;
  f.generation=latest.generation;f.rgb.swap(latest.rgb);latest.rgb.clear();return true;
 }
};
