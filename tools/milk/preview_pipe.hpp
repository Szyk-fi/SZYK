#pragma once
#include <array>
#include <condition_variable>
#include <cstdio>
#include <deque>
#include <mutex>
#include <string>
#include <thread>
#include <utility>

// One stdout writer owns framing. Rendering never waits for the pipe;
// previews are latest-only, while rare acknowledgements are reliable.
class PreviewPipe {
 std::mutex lock;
 std::condition_variable wake;
 bool closed=false;
 unsigned preferred=0;
 std::string state;
 std::array<std::string,3> frames;
 std::deque<std::string> replies;
 std::thread worker;
 void run(){
  for(;;){
   std::string message;
   {
    std::unique_lock<std::mutex> guard(lock);
    wake.wait(guard,[&]{return closed||!replies.empty()||!state.empty()||!frames[0].empty()||!frames[1].empty()||!frames[2].empty();});
    if(closed)return;
    if(!replies.empty()){message=std::move(replies.front());replies.pop_front();}
    else if(!state.empty()){message.swap(state);}
    else {for(unsigned i=0;i<frames.size();i++){const unsigned d=(preferred+i)%frames.size();if(!frames[d].empty()){message.swap(frames[d]);preferred=(d+1)%frames.size();break;}}}
   }
   if(std::fwrite(message.data(),1,message.size(),stdout)!=message.size()||std::fflush(stdout)!=0){std::lock_guard<std::mutex> guard(lock);closed=true;return;}
  }
 }
public:
 explicit PreviewPipe(bool enabled){if(enabled)worker=std::thread([this]{run();});}
 ~PreviewPipe(){ {std::lock_guard<std::mutex> guard(lock);closed=true;}wake.notify_one();if(worker.joinable())worker.join();}
 void publish(std::string value){std::lock_guard<std::mutex> guard(lock);if(!closed)state=std::move(value);wake.notify_one();}
 void reply(std::string value){std::lock_guard<std::mutex> guard(lock);if(!closed)replies.push_back(std::move(value));wake.notify_one();}
 void frame(unsigned d,const unsigned char* pixels,size_t count){
  std::string message="MILKRGB\t"+std::to_string(d)+"\t"+std::to_string(count)+"\n";
  message.append(reinterpret_cast<const char*>(pixels),count);
  std::lock_guard<std::mutex> guard(lock);if(!closed)frames.at(d)=std::move(message);wake.notify_one();
 }
 void discard_frames(){std::lock_guard<std::mutex> guard(lock);for(auto& f:frames)f.clear();}
};
