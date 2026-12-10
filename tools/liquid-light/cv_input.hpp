#pragma once
#include <arpa/inet.h>
#include <sys/socket.h>
#include <fcntl.h>
#include <unistd.h>
#include <cerrno>
#include <cmath>
#include <cstdlib>
#include <sstream>
#include <stdexcept>
#include <string>

// Explicitly enabled local driver adapter. No LAN exposure, no arbitrary commands.
// Each datagram: "cv <1..8> <-1..1>". Nonblocking, bounded work per frame.
class LocalCvInput {
 int fd=-1;
public:
 explicit LocalCvInput(const char* setting){
  if(!setting||!*setting)return;
  char* end=nullptr;long port=std::strtol(setting,&end,10);
  if(end==setting||*end||port<1024||port>65535)throw std::runtime_error("Invalid ROVE_LIQUID_CV_PORT");
  fd=socket(AF_INET,SOCK_DGRAM,0);
  if(fd<0)throw std::runtime_error("Cannot open local CV socket");
  sockaddr_in address{};address.sin_family=AF_INET;address.sin_port=htons(static_cast<uint16_t>(port));address.sin_addr.s_addr=htonl(INADDR_LOOPBACK);
  int flags=fcntl(fd,F_GETFL);
  if(flags<0||fcntl(fd,F_SETFL,flags|O_NONBLOCK)<0||bind(fd,reinterpret_cast<sockaddr*>(&address),sizeof(address))<0){
   close(fd);fd=-1;throw std::runtime_error("Cannot bind local CV socket");
  }
  fcntl(fd,F_SETFD,FD_CLOEXEC);
 }
 ~LocalCvInput(){if(fd>=0)close(fd);}
 LocalCvInput(const LocalCvInput&)=delete;
 static bool valid(const std::string& packet){
  if(packet.empty()||packet.size()>63||packet.find_first_of("\r\n\t")!=std::string::npos||packet.find('\0')!=std::string::npos)return false;
  std::istringstream in(packet);std::string key,extra;int channel=0;float value=0;
  return (in>>key>>channel>>value)&&key=="cv"&&channel>=1&&channel<=8&&std::isfinite(value)&&value>=-1.f&&value<=1.f&&!(in>>extra);
 }
 template<class Apply> void poll(Apply&& apply){
  if(fd<0)return;
  // Preserve received gate edges in order; cap input work per frame.
  for(int n=0;n<64;n++){
   char buffer[64];auto bytes=recv(fd,buffer,sizeof(buffer),0);
   if(bytes<0){if(errno==EINTR)continue;break;}
   if(bytes==0||bytes>=static_cast<ssize_t>(sizeof(buffer)))continue;
   std::string packet(buffer,static_cast<size_t>(bytes));
   if(valid(packet))apply(packet);
  }
 }
};
