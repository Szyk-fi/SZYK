// Standalone protocol test: c++ -std=c++17 -Wall -Wextra -pedantic protocol_test.cpp -o /tmp/ll-protocol-test
#include "performance_tape.hpp"
#include "cv_input.hpp"
#include <cassert>
#include <filesystem>
#include <iostream>
#include <vector>

int main(){
 assert(LocalCvInput::valid("cv 1 -0.75"));
 assert(LocalCvInput::valid("cv 8 1"));
 for(const char* x:{"cv 0 0","cv 9 0","cv 1 1.01","cv 1 nan","cv 1 0 junk","reset","cv 2\n0","cv 1 0.1 0.2"})
  assert(!LocalCvInput::valid(x));
 assert(!PerformanceTape::allowed("load"));
 assert(!PerformanceTape::allowed("quit"));
 assert(PerformanceTape::allowed("cv 4 0.9"));
 char dir[]="/tmp/ll-tape-test-XXXXXX";
 if(!mkdtemp(dir))throw std::runtime_error("mkdtemp failed");
 auto file=std::filesystem::path(dir)/"take.llt";
 {
  PerformanceTape tape;tape.startRecord(file.c_str());
  tape.record(0,"recipe 4");tape.record(2,"cv 4 0.9");tape.record(2,"cv 4 0");
  tape.record(3,"load");tape.finish();
 }
 {
  PerformanceTape tape;tape.load(file.c_str());std::vector<std::string> seen;
  auto apply=[&](const std::string& command){seen.push_back(command);};
  tape.dispatch(0,apply);assert(seen.size()==1&&seen[0]=="recipe 4");
  tape.dispatch(1,apply);assert(seen.size()==1);
  tape.dispatch(2,apply);assert(seen.size()==3&&seen[1]=="cv 4 0.9"&&seen[2]=="cv 4 0");
  assert(tape.complete());tape.dispatch(3,apply);assert(seen.size()==3);
 }
 auto rejects=[&](const std::string& value){std::ofstream(file,std::ios::trunc)<<value;try{PerformanceTape tape;tape.load(file.c_str());return false;}catch(const std::exception&){return true;}};
 assert(rejects("LLT1 60\n2\tpause 1\n1\tpause 0\n"));
 assert(rejects("LLT1 60\n0\tload\n"));
 assert(rejects("LLT1 60\n361000\tpause 1\n"));
 assert(rejects("LLT2 60\n"));
 std::filesystem::remove_all(dir);
 std::cout<<"PASS: CV validation, tape write/read, event ordering, replay and malformed tape rejection\n";
}
