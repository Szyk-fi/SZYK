#pragma once
#include <cstdint>
#include <fstream>
#include <sstream>
#include <stdexcept>
#include <string>
#include <vector>

// LLT1: presentation-relative 60 Hz frame index + one control command.
// No external paths, checkpoints or process lifecycle commands in a tape.
class PerformanceTape {
 struct Event { unsigned frame; std::string command; };
 std::vector<Event> events;
 size_t cursor=0;
 std::ofstream recordFile;
 static constexpr unsigned maxFrame=360000; // 100 minutes
 static constexpr size_t maxEvents=500000;
 size_t recorded=0;
public:
 static bool allowed(const std::string& command){
  if(command.empty()||command.size()>512||command.find_first_of("\r\n\t")!=std::string::npos)return false;
  std::istringstream in(command);
  std::string key;in>>key;
  return !key.empty()&&key!="save"&&key!="load"&&key!="quit"&&key!="preview"&&key!="setslot";
 }
 void load(const char* path){
  if(!path||!*path)return;
  std::ifstream in(path);std::string line;
  if(!std::getline(in,line)||line!="LLT1 60")throw std::runtime_error("Invalid performance tape header");
  unsigned previous=0;
  while(std::getline(in,line)){
   if(line.size()>540||events.size()>=maxEvents)throw std::runtime_error("Performance tape too large");
   auto split=line.find('\t');if(split==std::string::npos||split==0)throw std::runtime_error("Invalid tape event");
   const auto number=line.substr(0,split);
   if(number.find_first_not_of("0123456789")!=std::string::npos||number.size()>6)throw std::runtime_error("Invalid tape frame");
   unsigned frame=static_cast<unsigned>(std::stoul(number));
   auto command=line.substr(split+1);
   if(frame>maxFrame||frame<previous||!allowed(command))throw std::runtime_error("Invalid tape event order or command");
   events.push_back({frame,command});previous=frame;
  }
  if(in.bad())throw std::runtime_error("Performance tape read failed");
 }
 void startRecord(const char* path){
  if(!path||!*path)return;
  // Do not truncate a take that is already on disk.
  if(std::ifstream(path).good())throw std::runtime_error("Choose a new performance tape path");
  recordFile.open(path,std::ios::out|std::ios::trunc);
  if(!recordFile)throw std::runtime_error("Cannot create performance tape");
  recordFile<<"LLT1 60\n";recordFile.flush();
  if(!recordFile)throw std::runtime_error("Cannot write performance tape");
 }
 bool recording()const{return recordFile.is_open();}
 void record(unsigned frame,const std::string& command){
  if(!recording()||!allowed(command))return;
  if(frame>maxFrame||recorded>=maxEvents)throw std::runtime_error("Performance tape duration/event limit reached");
  recordFile<<frame<<'\t'<<command<<'\n';
  if(!recordFile)throw std::runtime_error("Performance tape write failed");
  ++recorded;
 }
 void finish(){
  if(!recording())return;
  recordFile.flush();if(!recordFile)throw std::runtime_error("Performance tape flush failed");
  recordFile.close();if(!recordFile)throw std::runtime_error("Performance tape close failed");
 }
 template<class Apply> void dispatch(unsigned frame,Apply&& apply){
  while(cursor<events.size()&&events[cursor].frame<=frame){apply(events[cursor].command);++cursor;}
 }
 bool complete()const{return cursor==events.size();}
};
