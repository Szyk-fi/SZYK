// ROVE MILK: isolated projectM 4 renderer. PCM arrives on stdin, not a microphone.
#define SDL_MAIN_HANDLED
#include <SDL.h>
#include <projectM-4/projectM.h>
#include <algorithm>
#include <array>
#include <cerrno>
#include <cstdio>
#include <cstring>
#include <cmath>
#include <cctype>
#include <cstdlib>
#include <filesystem>
#include <string>
#include <vector>
#include <unistd.h>
#include <fcntl.h>
namespace fs=std::filesystem;
int main(int argc,char** argv){
 SDL_SetMainReady();
 if(SDL_Init(SDL_INIT_VIDEO)!=0){std::fprintf(stderr,"MILK SDL: %s\n",SDL_GetError());return 1;}
 SDL_GL_SetAttribute(SDL_GL_CONTEXT_MAJOR_VERSION,3);
 SDL_GL_SetAttribute(SDL_GL_CONTEXT_MINOR_VERSION,3);
 SDL_GL_SetAttribute(SDL_GL_CONTEXT_PROFILE_MASK,SDL_GL_CONTEXT_PROFILE_CORE);
#ifdef __APPLE__
 SDL_GL_SetAttribute(SDL_GL_CONTEXT_FLAGS,SDL_GL_CONTEXT_FORWARD_COMPATIBLE_FLAG);
#endif
 SDL_GL_SetAttribute(SDL_GL_DOUBLEBUFFER,1);
 bool test=false, uhd=true, start_full=false;
 if(const char* v=std::getenv("ROVE_MILK_RESOLUTION"))uhd=std::string(v)!="1080p";
 if(const char* v=std::getenv("ROVE_MILK_FULLSCREEN"))start_full=std::string(v)=="1";
 int display=0;
 if(const char* v=std::getenv("ROVE_MILK_DISPLAY"))display=std::max(0,std::atoi(v));
 display=std::min(display,std::max(0,SDL_GetNumVideoDisplays()-1));
 for(int i=2;i<argc;i++){
  const std::string arg=argv[i];
  if(arg=="--test")test=true;
  else if(arg=="--1080p")uhd=false;
  else if(arg=="--4k")uhd=true;
  else if(arg=="--fullscreen")start_full=true;
  else{std::fprintf(stderr,"MILK unknown option: %s\n",argv[i]);SDL_Quit();return 2;}
 }
 auto* window=SDL_CreateWindow("ROVE / MILK",SDL_WINDOWPOS_CENTERED_DISPLAY(display),SDL_WINDOWPOS_CENTERED_DISPLAY(display),960,540,SDL_WINDOW_OPENGL|SDL_WINDOW_RESIZABLE|SDL_WINDOW_ALLOW_HIGHDPI);
 if(!window){std::fprintf(stderr,"MILK window: %s\n",SDL_GetError());SDL_Quit();return 1;}
 auto gl=SDL_GL_CreateContext(window);
 if(!gl){std::fprintf(stderr,"MILK GL: %s\n",SDL_GetError());SDL_DestroyWindow(window);SDL_Quit();return 1;}
 if(SDL_GL_MakeCurrent(window,gl)!=0){std::fprintf(stderr,"MILK make current: %s\n",SDL_GetError());SDL_GL_DeleteContext(gl);SDL_DestroyWindow(window);SDL_Quit();return 1;}
 SDL_GL_SetSwapInterval(1);
 // SDL logical points and framebuffer pixels differ on Retina displays.
 auto apply_resolution=[&](){
  if(SDL_GetWindowFlags(window)&SDL_WINDOW_FULLSCREEN){
   if(SDL_SetWindowFullscreen(window,0)!=0){std::fprintf(stderr,"MILK leave fullscreen: %s\n",SDL_GetError());return;}
  }
  int lw=0,lh=0,pw=0,ph=0;SDL_GetWindowSize(window,&lw,&lh);SDL_GL_GetDrawableSize(window,&pw,&ph);
  double sx=lw>0&&pw>0?double(pw)/lw:1.0,sy=lh>0&&ph>0?double(ph)/lh:1.0;
  const int tw=uhd?3840:1920,th=uhd?2160:1080;
  int w=std::max(1,int(std::lround(tw/sx))),h=std::max(1,int(std::lround(th/sy)));
  const int d=std::max(0,SDL_GetWindowDisplayIndex(window));
  SDL_Rect usable{};
  if(SDL_GetDisplayUsableBounds(d,&usable)==0){
   const double fit=std::min({1.0,double(usable.w)/w,double(std::max(1,usable.h-32))/h});
   w=std::max(1,int(w*fit));h=std::max(1,int(h*fit));
  }
  SDL_SetWindowSize(window,w,h);SDL_SetWindowPosition(window,SDL_WINDOWPOS_CENTERED_DISPLAY(d),SDL_WINDOWPOS_CENTERED_DISPLAY(d));
  std::fprintf(stderr,"MILK requested: %d x %d pixels (windowed; F for native display fullscreen)\n",tw,th);
 };
 apply_resolution();
 if(start_full&&SDL_SetWindowFullscreen(window,SDL_WINDOW_FULLSCREEN_DESKTOP)!=0)
  std::fprintf(stderr,"MILK fullscreen: %s\n",SDL_GetError());
 using GetString=const unsigned char*(*)(unsigned int);
 auto get_string=reinterpret_cast<GetString>(SDL_GL_GetProcAddress("glGetString"));
 if(get_string){auto version=get_string(0x1F02);auto renderer=get_string(0x1F01);std::fprintf(stderr,"MILK OpenGL: %s / %s\n",version?reinterpret_cast<const char*>(version):"?",renderer?reinterpret_cast<const char*>(renderer):"?");}
 auto pm=projectm_create();
 if(!pm){std::fprintf(stderr,"MILK projectM initialization failed\n");SDL_GL_DeleteContext(gl);SDL_DestroyWindow(window);SDL_Quit();return 1;}
 int old_w=0,old_h=0;
 SDL_GL_GetDrawableSize(window,&old_w,&old_h);
 if(old_w<=0||old_h<=0){SDL_GetWindowSize(window,&old_w,&old_h);}
 projectm_set_window_size(pm,std::max(1,old_w),std::max(1,old_h));
 std::fprintf(stderr,"MILK drawable: %d x %d\n",old_w,old_h);
 bool failed=false;
 projectm_set_preset_switch_failed_event_callback(pm,[](const char* path,const char* message,void* data){
  *static_cast<bool*>(data)=true;
  std::fprintf(stderr,"MILK preset failed: %s — %s\n",path?path:"",message?message:"");
 },&failed);
 projectm_set_fps(pm,60);projectm_set_mesh_size(pm,64,48);
 projectm_set_soft_cut_duration(pm,1.0);projectm_set_preset_locked(pm,true);
 std::vector<std::string> presets;
 if(argc>1){std::error_code ec;for(fs::recursive_directory_iterator it(argv[1],fs::directory_options::skip_permission_denied,ec),end;it!=end&&!ec;it.increment(ec)){if(it->is_regular_file(ec)&&it->path().extension()==".milk")presets.push_back(it->path().string());}}
 std::sort(presets.begin(),presets.end());
 // Transition utilities are useful during a set, but must never be the startup preset.
 auto transition_only=[](const std::string& path){
  auto lower=[](std::string s){for(char& c:s)c=static_cast<char>(std::tolower(static_cast<unsigned char>(c)));return s;};
  for(const auto& part:fs::path(path).parent_path()){
   const auto name=lower(part.string());
   if(name=="! transition"||name=="! transitions")return true;
  }
  const auto name=lower(fs::path(path).filename().string());
  return name.find("transition to black")!=std::string::npos||name.find("fade to black")!=std::string::npos;
 };
 auto special=std::stable_partition(presets.begin(),presets.end(),[&](const std::string& p){return !transition_only(p);});
 std::fprintf(stderr,"MILK regular presets: %zu; transition utilities: %zu\n",static_cast<size_t>(special-presets.begin()),static_cast<size_t>(presets.end()-special));
 size_t current=0;
 const bool has_regular=special!=presets.begin();
 std::fprintf(stderr,"MILK presets: %zu in %s\n",presets.size(),argc>1?argv[1]:"(not provided)");
 if(argc>1){const char* paths[]={argv[1]};projectm_set_texture_search_paths(pm,paths,1);}
 if(presets.empty())SDL_SetWindowTitle(window,"ROVE / MILK — built-in idle preset (no .milk files found)");
 auto load=[&](bool hard){
  if(presets.empty())return;
  failed=false;std::fprintf(stderr,"MILK loading: %s\n",presets[current].c_str());
  projectm_load_preset_file(pm,presets[current].c_str(),!hard);
  SDL_SetWindowTitle(window,(std::string(failed?"MILK / PRESET FAILED — ":"ROVE / MILK — ")+fs::path(presets[current]).stem().string()).c_str());
 };
 if(has_regular)load(true);
 else if(!presets.empty())SDL_SetWindowTitle(window,"ROVE / MILK — idle (transition-only collection; N to select)");
 int flags=test?0:fcntl(STDIN_FILENO,F_GETFL);if(!test&&(flags<0||fcntl(STDIN_FILENO,F_SETFL,flags|O_NONBLOCK)<0)){std::fprintf(stderr,"MILK stdin: %s\n",std::strerror(errno));projectm_destroy(pm);SDL_GL_DeleteContext(gl);SDL_DestroyWindow(window);SDL_Quit();return 1;}
 double sample_time=0.0;unsigned long long total_frames=0;unsigned rendered=0;Uint32 report=SDL_GetTicks();
 bool running=true;std::array<unsigned char,8192> bytes{};size_t used=0;std::array<float,2048> pcm{};
 while(running){
  SDL_Event e;while(SDL_PollEvent(&e)){if(e.type==SDL_QUIT)running=false;
   if(e.type==SDL_KEYDOWN&&!e.key.repeat){switch(e.key.keysym.sym){
    case SDLK_ESCAPE:running=false;break;
    case SDLK_f:
     if(SDL_GetWindowFlags(window)&SDL_WINDOW_FULLSCREEN)apply_resolution();
     else if(SDL_SetWindowFullscreen(window,SDL_WINDOW_FULLSCREEN_DESKTOP)!=0)std::fprintf(stderr,"MILK fullscreen: %s\n",SDL_GetError());
     break;
    case SDLK_1:uhd=false;apply_resolution();break;
    case SDLK_2:uhd=true;apply_resolution();break;
    case SDLK_n:case SDLK_RIGHT:if(!presets.empty()){current=(current+1)%presets.size();load(false);}break;
    case SDLK_p:case SDLK_LEFT:if(!presets.empty()){current=(current+presets.size()-1)%presets.size();load(false);}break;
    case SDLK_SPACE:if(!presets.empty()){current=(current+1)%presets.size();load(true);}break;
    default:break;
   }}
  }
  // Bounded drain per video frame. Retain any partial stereo sample.
  if(test){
   // Silent diagnostic: synthetic PCM only, no audio output device required.
   const unsigned count=std::min(800u,projectm_pcm_get_max_samples());
   for(unsigned i=0;i<count;i++){double t=sample_time;double beat=std::fmod(t,60.0/128.0);float v=static_cast<float>(0.6*std::sin(6.2831853*(55.0*beat+2.0*(1.0-std::exp(-45.0*beat))))*std::exp(-12.0*beat)+0.15*std::sin(6.2831853*220.0*t));pcm[i*2]=v;pcm[i*2+1]=v;sample_time+=1.0/48000.0;}
   if(count)projectm_pcm_add_float(pm,pcm.data(),count,PROJECTM_STEREO);
   total_frames+=count;
  }
  for(int i=0;!test&&i<8;i++){auto n=read(STDIN_FILENO,bytes.data()+used,bytes.size()-used);
   if(n==0){running=false;break;}if(n<0){if(errno!=EAGAIN&&errno!=EWOULDBLOCK&&errno!=EINTR)running=false;break;}
   used+=static_cast<size_t>(n);size_t complete=(used/8)*8;
   if(complete){std::memcpy(pcm.data(),bytes.data(),complete);size_t frames=complete/8;total_frames+=frames;size_t max=projectm_pcm_get_max_samples();if(max==0){running=false;break;}for(size_t start=0;start<frames;start+=max){auto count=std::min(max,frames-start);projectm_pcm_add_float(pm,pcm.data()+start*2,static_cast<unsigned int>(count),PROJECTM_STEREO);} }
   used-=complete;std::memmove(bytes.data(),bytes.data()+complete,used);
  }
  if(!running)break;
  if(SDL_GetTicks()-report>=3000){const Uint32 now=SDL_GetTicks();std::fprintf(stderr,"MILK %d x %d | %.1f render/swap FPS | PCM frames received: %llu%s\n",old_w,old_h,1000.0*rendered/(now-report),total_frames,test?" (synthetic test)":"");report=now;rendered=0;}
  int w=0,h=0;SDL_GL_GetDrawableSize(window,&w,&h);if(w>0&&h>0){if(w!=old_w||h!=old_h){projectm_set_window_size(pm,w,h);old_w=w;old_h=h;std::fprintf(stderr,"MILK drawable: %d x %d\n",w,h);}projectm_opengl_render_frame(pm);SDL_GL_SwapWindow(window);++rendered;}else SDL_Delay(16);
 }
 projectm_destroy(pm);SDL_GL_DeleteContext(gl);SDL_DestroyWindow(window);SDL_Quit();return 0;
}
