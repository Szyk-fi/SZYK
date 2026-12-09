// ROVE MILK: isolated projectM 4 renderer. PCM arrives on stdin, not a microphone.
#define SDL_MAIN_HANDLED
#include <SDL.h>
#include <projectM-4/projectM.h>
#include <algorithm>
#include <array>
#include <cerrno>
#include <cstdio>
#include <cstring>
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
 auto* window=SDL_CreateWindow("ROVE / MILK",SDL_WINDOWPOS_CENTERED,SDL_WINDOWPOS_CENTERED,1920,1080,SDL_WINDOW_OPENGL|SDL_WINDOW_RESIZABLE|SDL_WINDOW_ALLOW_HIGHDPI);
 if(!window){std::fprintf(stderr,"MILK window: %s\n",SDL_GetError());SDL_Quit();return 1;}
 auto gl=SDL_GL_CreateContext(window);
 if(!gl){std::fprintf(stderr,"MILK GL: %s\n",SDL_GetError());SDL_DestroyWindow(window);SDL_Quit();return 1;}
 SDL_GL_SetSwapInterval(1);
 auto pm=projectm_create();
 if(!pm){std::fprintf(stderr,"MILK projectM initialization failed\n");SDL_GL_DeleteContext(gl);SDL_DestroyWindow(window);SDL_Quit();return 1;}
 projectm_set_fps(pm,60);projectm_set_mesh_size(pm,64,48);
 projectm_set_soft_cut_duration(pm,1.0);projectm_set_preset_locked(pm,true);
 std::vector<std::string> presets;
 if(argc>1){std::error_code ec;for(fs::recursive_directory_iterator it(argv[1],fs::directory_options::skip_permission_denied,ec),end;it!=end&&!ec;it.increment(ec)){if(it->is_regular_file(ec)&&it->path().extension()==".milk")presets.push_back(it->path().string());}}
 std::sort(presets.begin(),presets.end());size_t current=0;
 auto load=[&](bool hard){if(!presets.empty()){projectm_load_preset_file(pm,presets[current].c_str(),!hard);SDL_SetWindowTitle(window,("ROVE / MILK — "+fs::path(presets[current]).stem().string()).c_str());}};
 load(true);
 int flags=fcntl(STDIN_FILENO,F_GETFL);if(flags<0||fcntl(STDIN_FILENO,F_SETFL,flags|O_NONBLOCK)<0){std::fprintf(stderr,"MILK stdin: %s\n",std::strerror(errno));projectm_destroy(pm);SDL_GL_DeleteContext(gl);SDL_DestroyWindow(window);SDL_Quit();return 1;}
 int old_w=0,old_h=0;
 bool running=true,full=false;std::array<unsigned char,8192> bytes{};size_t used=0;std::array<float,2048> pcm{};
 while(running){
  SDL_Event e;while(SDL_PollEvent(&e)){if(e.type==SDL_QUIT)running=false;
   if(e.type==SDL_KEYDOWN&&!e.key.repeat){switch(e.key.keysym.sym){
    case SDLK_ESCAPE:running=false;break;
    case SDLK_f:full=!full;SDL_SetWindowFullscreen(window,full?SDL_WINDOW_FULLSCREEN_DESKTOP:0);break;
    case SDLK_n:case SDLK_RIGHT:if(!presets.empty()){current=(current+1)%presets.size();load(false);}break;
    case SDLK_p:case SDLK_LEFT:if(!presets.empty()){current=(current+presets.size()-1)%presets.size();load(false);}break;
    case SDLK_SPACE:if(!presets.empty()){current=(current+1)%presets.size();load(true);}break;
    default:break;
   }}
  }
  // Bounded drain per video frame. Retain any partial stereo sample.
  for(int i=0;i<8;i++){auto n=read(STDIN_FILENO,bytes.data()+used,bytes.size()-used);
   if(n==0){running=false;break;}if(n<0){if(errno!=EAGAIN&&errno!=EWOULDBLOCK&&errno!=EINTR)running=false;break;}
   used+=static_cast<size_t>(n);size_t complete=(used/8)*8;
   if(complete){std::memcpy(pcm.data(),bytes.data(),complete);size_t frames=complete/8;size_t max=projectm_pcm_get_max_samples();if(max==0){running=false;break;}for(size_t start=0;start<frames;start+=max){auto count=std::min(max,frames-start);projectm_pcm_add_float(pm,pcm.data()+start*2,static_cast<unsigned int>(count),PROJECTM_STEREO);} }
   used-=complete;std::memmove(bytes.data(),bytes.data()+complete,used);
  }
  if(!running)break;
  int w=0,h=0;SDL_GL_GetDrawableSize(window,&w,&h);if(w>0&&h>0){if(w!=old_w||h!=old_h){projectm_set_window_size(pm,w,h);old_w=w;old_h=h;}projectm_opengl_render_frame(pm);SDL_GL_SwapWindow(window);}else SDL_Delay(16);
 }
 projectm_destroy(pm);SDL_GL_DeleteContext(gl);SDL_DestroyWindow(window);SDL_Quit();return 0;
}
