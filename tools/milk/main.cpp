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
#include <cstdint>
#include <random>
#include <filesystem>
#include <string>
#include <vector>
#include <unistd.h>
#include <fcntl.h>
#include <memory>
#include <fstream>
#include <iomanip>
#include <unordered_map>
#include "deck_mixer.hpp"
#include "preview_pipe.hpp"
#include "video_layer.hpp"
#include <sstream>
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
 bool test=false, uhd=true, start_full=false, control_pcm=false, single=false, preview_requested=false;
 if(const char* v=std::getenv("ROVE_MILK_SINGLE"))single=std::string(v)=="1";
 if(const char* v=std::getenv("ROVE_MILK_RESOLUTION"))uhd=std::string(v)!="1080p";
 if(const char* v=std::getenv("ROVE_MILK_FULLSCREEN"))start_full=std::string(v)=="1";
 int display=0;
 if(const char* v=std::getenv("ROVE_MILK_DISPLAY"))display=std::max(0,std::atoi(v));
 display=std::min(display,std::max(0,SDL_GetNumVideoDisplays()-1));
 for(int i=2;i<argc;i++){
  const std::string arg=argv[i];
  if(arg=="--test")test=true;
  else if(arg=="--control-pcm")control_pcm=true;
  else if(arg=="--single")single=true;
  else if(arg=="--preview")preview_requested=true;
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
 auto pm_b=single?nullptr:projectm_create();
 if(!single&&!pm_b)std::fprintf(stderr,"MILK deck B unavailable; single-deck fallback\n");
 std::array<projectm_handle,2> decks{pm,pm_b};
 std::unique_ptr<DeckMixer> mixer;
 if(pm_b){try{mixer=std::make_unique<DeckMixer>();}catch(const std::exception& e){std::fprintf(stderr,"MILK compositor: %s; single-deck fallback\n",e.what());projectm_destroy(pm_b);pm_b=nullptr;decks[1]=nullptr;}}
 SDL_Window* preview=nullptr;SDL_GLContext preview_gl=nullptr;std::unique_ptr<DeckMixer> preview_mixer;
 int old_w=0,old_h=0;
 SDL_GL_GetDrawableSize(window,&old_w,&old_h);
 if(old_w<=0||old_h<=0){SDL_GetWindowSize(window,&old_w,&old_h);}
 for(auto d:decks)if(d)projectm_set_window_size(d,std::max(1,old_w),std::max(1,old_h));
 if(mixer)mixer->resize(std::max(1,old_w),std::max(1,old_h));
 std::fprintf(stderr,"MILK drawable: %d x %d\n",old_w,old_h);
 std::array<bool,2> failed{};
 for(unsigned i=0;i<2;i++)if(auto d=decks[i]){
  projectm_set_preset_switch_failed_event_callback(d,[](const char* path,const char* message,void* data){
   *static_cast<bool*>(data)=true;
   std::fprintf(stderr,"MILK preset failed: %s — %s\n",path?path:"",message?message:"");
  },&failed[i]);
  projectm_set_fps(d,60);projectm_set_mesh_size(d,64,48);
  projectm_set_soft_cut_duration(d,1.0);projectm_set_preset_locked(d,true);
 }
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
 std::array<size_t,2> positions{};unsigned selected=0;float crossfade=0.0f;unsigned fade_target=0;bool fading=false;bool thumbnails=false;Uint32 fade_start=0;float fade_from=0.f;
 const bool has_regular=special!=presets.begin();
 std::fprintf(stderr,"MILK presets: %zu in %s\n",presets.size(),argc>1?argv[1]:"(not provided)");
 if(argc>1){const char* paths[]={argv[1]};for(auto d:decks)if(d)projectm_set_texture_search_paths(d,paths,1);}
 if(presets.empty())SDL_SetWindowTitle(window,"ROVE / MILK — built-in idle preset (no .milk files found)");
 auto load=[&](bool hard){
  if(presets.empty())return;
  if(!decks[selected])return;
  auto current=positions[selected];failed[selected]=false;std::fprintf(stderr,"MILK deck %c loading: %s\n",'A'+selected,presets[current].c_str());
  projectm_load_preset_file(decks[selected],presets[current].c_str(),!hard);
  SDL_SetWindowTitle(window,(std::string(failed[selected]?"MILK / PRESET FAILED — ":"ROVE / MILK — ")+char('A'+selected)+" / "+fs::path(presets[current]).stem().string()).c_str());
 };
 const size_t regular_count=static_cast<size_t>(special-presets.begin());
 const size_t playable=regular_count?regular_count:presets.size();
 std::array<std::array<size_t,8>,2> cues{};
 for(unsigned d=0;d<2;d++)for(size_t i=0;i<8;i++)cues[d][i]=playable?(i*playable/8+d)%playable:0;
 std::mt19937 rng(std::random_device{}());
 std::array<float,13> mod_target{},mod_current{};
 std::array<MilkGenerator,2> generators{};std::array<float,4> bands{};Uint32 band_at=SDL_GetTicks();
 bool native_ready=false;
 const std::array<const char*,10> gen_names{"MILKDROP","PARTICLES","FLOW","ARCHITECTURE","ORGANIC","SPECTRAL GRID","FRACTAL","CHROME RELIC","CATHEDRAL","MONOLITH"};
 MilkFx fx;double audio_power=0;size_t audio_samples=0;Uint32 audio_at=SDL_GetTicks();
 bool blackout=false,freeze=false,hard_cut=false;unsigned transition=2;bool redraw_frozen=true;
 using ClearColor=void(*)(float,float,float,float);
 using Clear=void(*)(unsigned int);
 using BindFramebuffer=void(*)(unsigned int,unsigned int);
 using Disable=void(*)(unsigned int);
 auto clear_color=reinterpret_cast<ClearColor>(SDL_GL_GetProcAddress("glClearColor"));
 auto clear=reinterpret_cast<Clear>(SDL_GL_GetProcAddress("glClear"));
 auto bind_framebuffer=reinterpret_cast<BindFramebuffer>(SDL_GL_GetProcAddress("glBindFramebuffer"));
 auto disable=reinterpret_cast<Disable>(SDL_GL_GetProcAddress("glDisable"));
 PreviewPipe output(control_pcm);
 const char* video_dir=std::getenv("ROVE_MILK_VIDEOS");
 const fs::path video_root=video_dir&&*video_dir?fs::path(video_dir):fs::path();
 std::vector<std::string> clips,clip_keys;
 if(!video_root.empty()){
  std::error_code ec;
  for(fs::directory_iterator it(video_root,ec),end;it!=end&&!ec;it.increment(ec)){
   if(!it->is_regular_file(ec))continue;
   auto ext=it->path().extension().string();for(char& c:ext)c=char(std::tolower(static_cast<unsigned char>(c)));
   if(ext==".mp4"||ext==".mov"||ext==".mkv"||ext==".webm"||ext==".avi"||ext==".m4v")clips.push_back(it->path().string());
  }
  std::sort(clips.begin(),clips.end());if(clips.size()>8)clips.resize(8);
  for(auto& path:clips)clip_keys.push_back(fs::path(path).filename().string());
 }
 VideoLayer decoder;VideoLayer::Frame video_frame;MilkVideo video;
 int clip_slot=-1;bool video_requested=false;uint64_t video_generation=0;
 std::string video_status="STOPPED";
 auto choose_video=[&](int slot,bool play,bool visible){
  if(!mixer||slot<-1||slot>=int(clips.size()))return;
  clip_slot=slot;video_requested=play&&slot>=0;video.enabled=visible&&video_requested;
  video_generation=decoder.select(video_requested?clips[size_t(slot)]:std::string());
  mixer->clear_video();video_status=video_requested?"LOADING":"STOPPED";
 };
 auto publish=[&](){
  if(!control_pcm)return;
  auto label=[&](unsigned d){std::string name=!decks[d]?"Unavailable":presets.empty()?"Idle":fs::path(presets[positions[d]]).stem().string();for(char& c:name)if(c=='\t'||c=='\n'||c=='\r')c=' ';if(generators[d].mode>0)return std::string(gen_names[generators[d].mode]);return (failed[d]?"FAILED: ":"")+name;};
  std::ostringstream msg;
  msg<<"MILKSTATE\t"<<blackout<<'\t'<<freeze<<'\t'<<hard_cut<<'\t'<<transition<<'\t'<<selected<<'\t'<<unsigned(std::lround(crossfade*100))<<'\t'<<bool(pm_b)<<'\t'<<bool(preview)<<'\t'<<label(0)<<'\t'<<label(1)<<'\n';
  msg<<"MILKFX\t"<<fx.bypass<<'\t'<<fx.reactive;for(float v:fx.amount)msg<<'\t'<<unsigned(std::lround(v*100));msg<<'\n';
  msg<<"MILKVIDEO\t"<<video.enabled<<'\t'<<video_requested<<'\t'<<clip_slot<<'\t'<<unsigned(std::lround(video.opacity*100))<<'\t'<<video.mode<<'\t'<<video_status;
  for(unsigned i=0;i<8;i++){std::string label=i<clips.size()?fs::path(clips[i]).stem().string():"EMPTY";for(char& c:label)if(c=='\t'||c=='\n'||c=='\r')c=' ';msg<<'\t'<<label;}msg<<'\n';
  msg<<"MILKCAPS\t10\t"<<(native_ready?"READY":mixer?"SHADER FAILED":"DUAL DECK REQUIRED")<<'\n';
  msg<<"MILKGEN";for(const auto& g:generators){msg<<'\t'<<g.mode;for(float v:g.params)msg<<'\t'<<unsigned(std::lround(v*100));}msg<<'\n';output.publish(msg.str());
 };
 // Slots are one atomic file: Rust writes a JSON automation header to a
 // staging file; the renderer appends stable preset paths and native state.
 const char* set_env=std::getenv("ROVE_MILK_SETS");
 const fs::path set_root=set_env?fs::path(set_env):fs::path();
 std::vector<std::string> relative;std::unordered_map<std::string,size_t> lookup;
 if(argc>1)for(size_t i=0;i<presets.size();i++){
  auto key=fs::path(presets[i]).lexically_relative(fs::path(argv[1])).generic_string();
  relative.push_back(key);lookup.emplace(key,i);
 }
 auto slot_path=[&](unsigned slot,bool staging){return set_root/("set-"+std::to_string(slot+1)+(staging?".pending":".milkset"));};
 auto set_ack=[&](bool save,unsigned slot,bool ok,const char* msg){
  if(control_pcm){std::ostringstream line;line<<"MILKSET\t"<<(save?"SAVE":"LOAD")<<'\t'<<slot<<'\t'<<ok<<'\t'<<msg<<'\n';output.reply(line.str());}
 };
 auto save_set=[&](unsigned slot){
  if(set_root.empty()||!pm_b||relative.empty()||failed[0]||failed[1]){set_ack(true,slot,false,"Dual decks and valid presets required");return;}
  auto temp=slot_path(slot,true);auto final=slot_path(slot,false);
  std::ifstream head(temp);std::string json;
  if(!std::getline(head,json)||json.empty()||json.size()>524288){set_ack(true,slot,false,"Missing automation header");return;}head.close();
  std::ofstream out(temp,std::ios::app);
  if(!out){set_ack(true,slot,false,"Cannot open staging file");return;}
  out<<"MILK_NATIVE_1\n"<<selected<<' '<<unsigned(std::lround(crossfade*100))<<' '<<transition<<' '<<hard_cut<<' '<<fx.bypass<<' '<<fx.reactive<<'\n';
  for(float v:fx.amount)out<<unsigned(std::lround(v*100))<<' ';out<<'\n';
  for(unsigned d=0;d<2;d++){
   out<<std::quoted(relative.at(positions[d]))<<'\n';
   for(auto i:cues[d])out<<std::quoted(relative.at(i))<<'\n';
  }
  out<<"MILK_VIDEO_1\n"<<video_requested<<' '<<video.enabled<<' '<<unsigned(std::lround(video.opacity*100))<<' '<<video.mode<<' '<<std::quoted(clip_slot>=0?clip_keys[size_t(clip_slot)]:std::string())<<'\n';
  out<<"MILK_GEN_1\n";for(const auto& g:generators){out<<g.mode;for(float v:g.params)out<<' '<<unsigned(std::lround(v*100));out<<'\n';}
  out.flush();bool ok=bool(out);out.close();ok=ok&&!out.fail();
  std::error_code ec;if(ok)fs::rename(temp,final,ec);
  set_ack(true,slot,ok&&!ec,ok&&!ec?"Set saved":"Write or rename failed");
 };
 auto load_set=[&](unsigned slot){
  if(set_root.empty()||!pm_b){set_ack(false,slot,false,"Dual decks required");return;}
  std::ifstream in(slot_path(slot,false));std::string header,magic;
  unsigned sel=0,mix=0,trans=0,hard=0,bypass=0,react=0;
  std::array<unsigned,9> amounts{};std::array<size_t,2> pos{};std::array<std::array<size_t,8>,2> banks{};
  if(!std::getline(in,header)||header.size()>524288||!(in>>magic)||magic!="MILK_NATIVE_1"||!(in>>sel>>mix>>trans>>hard>>bypass>>react)||sel>1||mix>100||trans>4||hard>1||bypass>1||react>1){set_ack(false,slot,false,"Invalid set header");return;}
  for(auto& v:amounts)if(!(in>>v)||v>100){set_ack(false,slot,false,"Invalid FX amount");return;}
  auto resolve=[&](size_t& idx){std::string key;if(!(in>>std::quoted(key)))return false;auto it=lookup.find(key);if(it==lookup.end())return false;idx=it->second;return true;};
  for(unsigned d=0;d<2;d++){
   if(!resolve(pos[d])){set_ack(false,slot,false,"Deck preset missing");return;}
   for(auto& i:banks[d])if(!resolve(i)){set_ack(false,slot,false,"Cue preset missing");return;}
  }
  int restored_clip=-1;unsigned restored_play=0,restored_visible=0,restored_opacity=100,restored_mode=0;
  std::string video_magic,video_key;
  if(in>>video_magic){
   if(video_magic!="MILK_VIDEO_1"||!(in>>restored_play>>restored_visible>>restored_opacity>>restored_mode>>std::quoted(video_key))||restored_play>1||restored_visible>1||restored_opacity>100||restored_mode>5){set_ack(false,slot,false,"Invalid video settings");return;}
   if(!video_key.empty()){auto it=std::find(clip_keys.begin(),clip_keys.end(),video_key);if(it==clip_keys.end()){set_ack(false,slot,false,"Saved video clip missing from first eight slots");return;}restored_clip=int(it-clip_keys.begin());}
   if(restored_play&&restored_clip<0){set_ack(false,slot,false,"Saved video clip missing");return;}
  }
  std::array<MilkGenerator,2> restored_gen{};
  std::string gen_magic;if(in>>gen_magic){
   if(gen_magic!="MILK_GEN_1"){set_ack(false,slot,false,"Invalid generator settings");return;}
   for(auto& g:restored_gen){if(!(in>>g.mode)||g.mode<0||g.mode>9){set_ack(false,slot,false,"Invalid generator mode");return;}for(auto& v:g.params){unsigned p;if(!(in>>p)||p>100){set_ack(false,slot,false,"Invalid generator parameter");return;}v=p/100.f;}}
   if((restored_gen[0].mode||restored_gen[1].mode)&&(!mixer||!mixer->generator_ready())){set_ack(false,slot,false,"Native generator unavailable");return;}
  }
  // Validate all paths before changing anything. Shader compilation failures
  // are reported separately because projectM loads each deck in place.
  const auto old_positions=positions;const unsigned old_selected=selected;
  for(unsigned d=0;d<2;d++){selected=d;positions[d]=pos[d];load(true);}
  selected=sel;
  if(failed[0]||failed[1]){
   for(unsigned d=0;d<2;d++){selected=d;positions[d]=old_positions[d];load(true);}
   selected=old_selected;redraw_frozen=true;
   set_ack(false,slot,false,(failed[0]||failed[1])?"Recall and rollback failed; inspect decks":"Recall failed; previous presets reloaded");return;
  }
  cues=banks;crossfade=mix/100.f;fading=false;transition=trans;hard_cut=hard;fx.bypass=bypass;fx.reactive=react;
  for(unsigned i=0;i<9;i++)fx.amount[i]=amounts[i]/100.f;
  const double seconds[]={0.25,0.5,1.0,2.0,4.0};for(auto d:decks)if(d)projectm_set_soft_cut_duration(d,seconds[transition]);
  video.opacity=restored_opacity/100.f;video.mode=int(restored_mode);choose_video(restored_clip,restored_play!=0,restored_visible!=0);
  generators=restored_gen;
  redraw_frozen=true;set_ack(false,slot,true,"Set loaded");
 };
 auto execute=[&](uint32_t cmd){
  if(cmd==8014){if(mixer&&native_ready){selected=0;generators[0].mode=8;generators[0].phase=0;generators[1].mode=7;generators[1].phase=0;crossfade=0;fading=false;redraw_frozen=true;SDL_SetWindowTitle(window,"ROVE / MILK V10 — native visual demo");}return;}
  if(cmd>=10010&&cmd<10016){unsigned d=(cmd-10010)/3;int mode=7+int((cmd-10010)%3);if(mixer&&native_ready&&generators[d].mode!=mode){generators[d].mode=mode;generators[d].phase=0;redraw_frozen=true;}return;}
  if(cmd>=8000&&cmd<8014){unsigned d=(cmd-8000)/7;int mode=int((cmd-8000)%7);if(mixer&&(mode==0||mixer->generator_ready())&&generators[d].mode!=mode){generators[d].mode=mode;generators[d].phase=0;redraw_frozen=true;}return;}
  if(cmd>=8100&&cmd<8908){unsigned k=(cmd-8100)/101,d=k/4,p=k%4;generators[d].params[p]=float((cmd-8100)%101)/100.f;redraw_frozen=true;return;}
  if(cmd>=7200&&cmd<7208){choose_video(int(cmd-7200),true,true);return;}
  if(cmd==7210){choose_video(clip_slot,false,false);return;}
  if(cmd==7211){if(video_requested)video.enabled=!video.enabled;return;}
  if(cmd>=7220&&cmd<7226){video.mode=int(cmd-7220);return;}
  if(cmd>=7300&&cmd<=7400){video.opacity=float(cmd-7300)/100.f;return;}
  if(cmd>=4000&&cmd<4008){save_set(cmd-4000);return;}
  if(cmd>=4010&&cmd<4018){load_set(cmd-4010);return;}
  auto& current=positions[selected];auto& bank=cues[selected];
  if(cmd>=2000&&cmd<2909){
   const unsigned effect=(cmd-2000)/101,amount=(cmd-2000)%101;
   if(mixer&&effect<fx.amount.size())fx.amount[effect]=amount/100.f;
   return;
  }
  if(cmd==3000){if(mixer)fx.bypass=!fx.bypass;return;}
  if(cmd==3001){fx.reactive=!fx.reactive;return;}
  if(cmd==3002){fx.amount.fill(0.f);fx.bypass=false;return;}
  if(cmd>=300&&cmd<=400){if(pm_b){crossfade=float(cmd-300)/100.f;fading=false;}return;}
  if(cmd>=100&&cmd<108){if(playable){generators[selected].mode=0;redraw_frozen=true;current=bank[cmd-100];load(hard_cut);}return;}
  if(cmd>=200&&cmd<208){if(playable){bank[cmd-200]=current;std::fprintf(stderr,"MILK cue %u stored: %s\n",cmd-199,presets[current].c_str());}return;}
  if(cmd>=20&&cmd<=24){const double seconds[]={0.25,0.5,1.0,2.0,4.0};transition=cmd-20;for(auto d:decks)if(d)projectm_set_soft_cut_duration(d,seconds[transition]);return;}
  switch(cmd){
   case 1:if(playable){generators[selected].mode=0;redraw_frozen=true;current=(current+1)%playable;load(hard_cut);}break;
   case 2:if(playable){generators[selected].mode=0;redraw_frozen=true;current=(current+playable-1)%playable;load(hard_cut);}break;
   case 3:if(playable>1){generators[selected].mode=0;redraw_frozen=true;current=(current+1+std::uniform_int_distribution<size_t>(0,playable-2)(rng))%playable;load(hard_cut);}break;
   case 4:blackout=!blackout;if(!blackout&&!mixer)redraw_frozen=true;break;
   case 5:freeze=!freeze;break;
   case 6:hard_cut=!hard_cut;break;
   case 7:if(playable){generators[selected].mode=0;redraw_frozen=true;current=(current+1)%playable;load(true);}break;
   case 8:if(pm_b)selected^=1;break;
   case 9:selected=0;break;
   case 10:if(pm_b)selected=1;break;
   case 11:if(pm_b)preview_requested=!preview_requested;break;
   case 13:thumbnails=true;break;
   case 14:thumbnails=false;output.discard_frames();break;
   case 12:if(pm_b){fade_from=crossfade;fade_target=crossfade<0.5f?1:0;fade_start=SDL_GetTicks();fading=true;}break;
   default:break;
  }
 };
 auto command=[&](uint32_t cmd){
  if(cmd>=9000&&cmd<9404){unsigned i=(cmd-9000)/101;bands[i]=float((cmd-9000)%101)/100.f;band_at=SDL_GetTicks();return;}
  if(cmd>=9500&&cmd<=9700){mod_target[11]=(int(cmd-9500)-100)/100.f;return;}
  if(cmd>=9800&&cmd<=10000){mod_target[12]=(int(cmd-9800)-100)/100.f;return;}
  if(cmd>=7500&&cmd<=7700){mod_target[10]=(int(cmd-7500)-100)/100.f;return;}
  if(cmd>=5000&&cmd<7010){const unsigned dest=(cmd-5000)/201;const int offset=int((cmd-5000)%201)-100;mod_target[dest]=offset/100.f;return;}
  if(cmd>=1000&&cmd<2000){
   const unsigned target=(cmd-1000)/500;const unsigned old=selected;
   if(decks[target]){selected=target;execute((cmd-1000)%500);selected=old;}
  }else execute(cmd);
  publish();
 };
 if(mixer){native_ready=mixer->generator_ready();std::fprintf(stderr,"MILK V10 native visual shader: %s\n",native_ready?"ready":"unavailable; MilkDrop fallback");}
 if(has_regular){load(true);if(pm_b){selected=1;positions[1]=playable>1?1:0;load(true);selected=0;}}
 else if(!presets.empty())SDL_SetWindowTitle(window,"ROVE / MILK — idle (transition-only collection; N to select)");
 if(const char* v=std::getenv("ROVE_MILK_NATIVE_DEMO")){if(std::string(v)=="1")execute(8014);}
 publish();
 int flags=test?0:fcntl(STDIN_FILENO,F_GETFL);if(!test&&(flags<0||fcntl(STDIN_FILENO,F_SETFL,flags|O_NONBLOCK)<0)){std::fprintf(stderr,"MILK stdin: %s\n",std::strerror(errno));mixer.reset();if(pm_b)projectm_destroy(pm_b);projectm_destroy(pm);SDL_GL_DeleteContext(gl);SDL_DestroyWindow(window);SDL_Quit();return 1;}
 double sample_time=0.0;unsigned long long total_frames=0;unsigned rendered=0;Uint32 report=SDL_GetTicks();
 bool running=true;std::array<unsigned char,8192> bytes{};size_t used=0;std::array<float,2048> pcm{};
 while(running){
  SDL_Event e;while(SDL_PollEvent(&e)){if(e.type==SDL_QUIT)running=false;
   if(e.type==SDL_WINDOWEVENT&&e.window.event==SDL_WINDOWEVENT_CLOSE){if(preview&&e.window.windowID==SDL_GetWindowID(preview))preview_requested=false;else if(e.window.windowID==SDL_GetWindowID(window))running=false;}
   if(e.type==SDL_KEYDOWN&&!e.key.repeat){switch(e.key.keysym.sym){
    case SDLK_ESCAPE:running=false;break;
    case SDLK_f:
     if(SDL_GetWindowFlags(window)&SDL_WINDOW_FULLSCREEN)apply_resolution();
     else if(SDL_SetWindowFullscreen(window,SDL_WINDOW_FULLSCREEN_DESKTOP)!=0)std::fprintf(stderr,"MILK fullscreen: %s\n",SDL_GetError());
     break;
    case SDLK_1:uhd=false;apply_resolution();break;
    case SDLK_2:uhd=true;apply_resolution();break;
    case SDLK_n:case SDLK_RIGHT:command(1);break;
    case SDLK_p:case SDLK_LEFT:command(2);break;
    case SDLK_r:command(3);break;
    case SDLK_b:command(4);break;
    case SDLK_z:command(5);break;
    case SDLK_h:command(6);break;
    case SDLK_SPACE:command(7);break;
    case SDLK_e:command(3000);break;
    case SDLK_a:command(3001);break;
    case SDLK_BACKSPACE:command(3002);break;
    case SDLK_F9:command(2000+0*101+((fx.amount[0]>0)?0:65));break;
    case SDLK_F10:command(2000+3*101+((fx.amount[3]>0)?0:65));break;
    case SDLK_F11:command(2000+6*101+((fx.amount[6]>0)?0:65));break;
    case SDLK_F12:command(2000+8*101+((fx.amount[8]>0)?0:65));break;
    case SDLK_TAB:command(8);break;
    case SDLK_v:command(11);break;
    case SDLK_g:{unsigned mode=unsigned((generators[selected].mode+1)%10);command(mode<7?8000+selected*7+mode:10010+selected*3+mode-7);break;}
    case SDLK_j:command(7211);break;
    case SDLK_k:command(7210);break;
    case SDLK_m:command(7220+unsigned((video.mode+1)%6));break;
    case SDLK_MINUS:command(7300+unsigned(std::max(0.f,video.opacity*100-5)));break;
    case SDLK_EQUALS:command(7300+unsigned(std::min(100.f,video.opacity*100+5)));break;
    case SDLK_x:command(12);break;
    case SDLK_COMMA:command(300+unsigned(std::max(0.f,crossfade*100-5)));break;
    case SDLK_PERIOD:command(300+unsigned(std::min(100.f,crossfade*100+5)));break;
    case SDLK_HOME:command(300);break;
    case SDLK_END:command(400);break;
    case SDLK_F1:case SDLK_F2:case SDLK_F3:case SDLK_F4:case SDLK_F5:case SDLK_F6:case SDLK_F7:case SDLK_F8:
     command(((e.key.keysym.mod&KMOD_CTRL)?7200:(e.key.keysym.mod&KMOD_SHIFT)?200:100)+static_cast<uint32_t>(e.key.keysym.sym-SDLK_F1));break;
    case SDLK_LEFTBRACKET:case SDLK_RIGHTBRACKET:
     // Keyboard controls use the same preset transition API as ROVE.
     command(e.key.keysym.sym==SDLK_LEFTBRACKET?21:23);break;
    default:break;
   }}
  }
  // Bounded drain per video frame. Retain any partial stereo sample.
  if(test){
   // Silent diagnostic: synthetic PCM only, no audio output device required.
   const unsigned count=std::min(800u,projectm_pcm_get_max_samples());
   for(unsigned i=0;i<count;i++){double t=sample_time;double beat=std::fmod(t,60.0/128.0);float v=static_cast<float>(0.6*std::sin(6.2831853*(55.0*beat+2.0*(1.0-std::exp(-45.0*beat))))*std::exp(-12.0*beat)+0.15*std::sin(6.2831853*220.0*t));pcm[i*2]=v;pcm[i*2+1]=v;sample_time+=1.0/48000.0;}
   if(count)for(auto d:decks)if(d)projectm_pcm_add_float(d,pcm.data(),count,PROJECTM_STEREO);
   total_frames+=count;
   for(unsigned i=0;i<count*2;i++){audio_power+=double(pcm[i])*pcm[i];++audio_samples;}
  }
  for(int i=0;!test&&i<8;i++){auto n=read(STDIN_FILENO,bytes.data()+used,bytes.size()-used);
   if(n==0){running=false;break;}if(n<0){if(errno!=EAGAIN&&errno!=EWOULDBLOCK&&errno!=EINTR)running=false;break;}
   used+=static_cast<size_t>(n);size_t complete=(used/8)*8;
   if(complete){size_t frames=0;
    for(size_t offset=0;offset<complete;offset+=8){
     uint32_t tag=0,cmd=0;std::memcpy(&tag,bytes.data()+offset,4);
     if(control_pcm&&tag==0x7fc04d4cU){std::memcpy(&cmd,bytes.data()+offset+4,4);command(cmd);continue;}
     std::memcpy(pcm.data()+frames*2,bytes.data()+offset,8);++frames;
    }
    for(size_t i=0;i<frames*2;i++){const float v=pcm[i];if(std::isfinite(v)){audio_power+=double(v)*v;++audio_samples;}}
    total_frames+=frames;size_t max=projectm_pcm_get_max_samples();if(max==0){running=false;break;}for(size_t start=0;start<frames;start+=max){auto count=std::min(max,frames-start);for(auto d:decks)if(d)projectm_pcm_add_float(d,pcm.data()+start*2,static_cast<unsigned int>(count),PROJECTM_STEREO);} }
   used-=complete;std::memmove(bytes.data(),bytes.data()+complete,used);
  }
  if(!running)break;
  const Uint32 audio_now=SDL_GetTicks();const float dt=std::min(0.25f,float(audio_now-audio_at)*0.001f);audio_at=audio_now;
  const float target=audio_samples?std::min(1.f,float(std::sqrt(audio_power/audio_samples))*3.f):0.f;
  fx.energy+=(target-fx.energy)*(1.f-std::exp(-dt*(target>fx.energy?18.f:5.f)));
  if(test){bands={fx.energy,fx.energy*.7f,fx.energy*.4f,fx.energy};}else if(SDL_GetTicks()-band_at>300){bands.fill(0.f);}
  for(unsigned i=0;i<mod_current.size();i++)mod_current[i]+=(mod_target[i]-mod_current[i])*(1.f-std::exp(-dt*30.f));
  fx.time=float(audio_now%3600000)/1000.f;audio_power=0;audio_samples=0;
  if(SDL_GetTicks()-report>=3000){const Uint32 now=SDL_GetTicks();std::fprintf(stderr,"MILK %d x %d | %.1f render/swap FPS | PCM frames received: %llu%s\n",old_w,old_h,1000.0*rendered/(now-report),total_frames,test?" (synthetic test)":"");report=now;rendered=0;}
  if(preview_requested&&!preview&&mixer){
   SDL_GL_SetAttribute(SDL_GL_SHARE_WITH_CURRENT_CONTEXT,1);
   preview=SDL_CreateWindow("MILK / CUE PREVIEW",SDL_WINDOWPOS_CENTERED,SDL_WINDOWPOS_CENTERED,640,360,SDL_WINDOW_OPENGL|SDL_WINDOW_RESIZABLE|SDL_WINDOW_ALLOW_HIGHDPI);
   if(preview)preview_gl=SDL_GL_CreateContext(preview);
   SDL_GL_SetAttribute(SDL_GL_SHARE_WITH_CURRENT_CONTEXT,0);
   if(preview_gl&&SDL_GL_MakeCurrent(preview,preview_gl)==0){
    SDL_GL_SetSwapInterval(0);
    try{preview_mixer=std::make_unique<DeckMixer>();}catch(const std::exception& e){std::fprintf(stderr,"MILK preview: %s\n",e.what());}
   }
   SDL_GL_MakeCurrent(window,gl);
   if(!preview_mixer){if(preview_gl)SDL_GL_DeleteContext(preview_gl);if(preview)SDL_DestroyWindow(preview);preview=nullptr;preview_gl=nullptr;preview_requested=false;std::fprintf(stderr,"MILK preview unavailable\n");}
   publish();
  }
  if(preview&&!preview_requested){
   if(SDL_GL_MakeCurrent(preview,preview_gl)==0)preview_mixer.reset();
   SDL_GL_MakeCurrent(window,gl);SDL_GL_DeleteContext(preview_gl);SDL_DestroyWindow(preview);preview=nullptr;preview_gl=nullptr;publish();
  }
  if(fading){
   const double seconds[]={0.25,0.5,1.0,2.0,4.0};
   float t=std::min(1.f,float((SDL_GetTicks()-fade_start)/(1000.0*seconds[transition])));
   crossfade=fade_from+(float(fade_target)-fade_from)*t;
   static Uint32 last_fade_report=0;const Uint32 now=SDL_GetTicks();if(t>=1){fading=false;publish();}else if(now-last_fade_report>=100){last_fade_report=now;publish();}
  }
  if(mixer){
   const auto state=decoder.snapshot();
   if(state.generation==video_generation&&state.status!=video_status){video_status=state.status;if(video_status!="PLAYING"&&video_status!="LOADING"){video_requested=false;video.enabled=false;mixer->clear_video();}publish();}
   if(decoder.take(video_frame)&&video_frame.generation==video_generation&&video_frame.rgb.size()==VideoLayer::Bytes){
    mixer->upload_video(VideoLayer::W,VideoLayer::H,video_frame.rgb.data());
    // CPU source is already decoded; sample a tiny thumbnail directly without GPU readback.
    if(control_pcm&&thumbnails){
     std::array<unsigned char,DeckMixer::ThumbBytes> thumb{};
     for(int y=0;y<DeckMixer::ThumbH;y++)for(int x=0;x<DeckMixer::ThumbW;x++){
      const size_t src=(size_t(y*VideoLayer::H/DeckMixer::ThumbH)*VideoLayer::W+x*VideoLayer::W/DeckMixer::ThumbW)*3;
      const size_t dst=(size_t(y)*DeckMixer::ThumbW+x)*3;
      std::memcpy(thumb.data()+dst,video_frame.rgb.data()+src,3);
     }
     output.frame(2,thumb.data(),thumb.size());
    }
   }
  }
  int w=0,h=0;SDL_GL_GetDrawableSize(window,&w,&h);
  if(w>0&&h>0){
   if(w!=old_w||h!=old_h){for(auto d:decks)if(d)projectm_set_window_size(d,w,h);if(mixer)mixer->resize(w,h);old_w=w;old_h=h;redraw_frozen=true;std::fprintf(stderr,"MILK drawable: %d x %d\n",w,h);}
   if(mixer){
    if(!freeze||redraw_frozen){
     for(unsigned d=0;d<2;d++){
      auto& g=generators[d];if(!freeze)g.phase=std::fmod(g.phase+dt*(.05f+g.params[0]*2.5f),10000.f);
      MilkGenerator effective=g;effective.params[1]=std::clamp(g.params[1]+mod_current[11],0.f,1.f);effective.params[2]=std::clamp(g.params[2]+mod_current[12],0.f,1.f);
      if(!mixer->generate(d,effective,bands)){if(g.mode){std::fprintf(stderr,"MILK V10 generator render failed on deck %c\n",'A'+d);g.mode=0;native_ready=false;publish();}projectm_opengl_render_frame(decks[d]);mixer->capture(d);}
     }
     redraw_frozen=false;
    }
    // Nonblocking GPU staging; newest completed frame wins. Target 30Hz.
    static Uint32 last_thumb=0;const Uint32 thumb_now=SDL_GetTicks();
    if(control_pcm&&thumbnails&&thumb_now-last_thumb>=32){
     last_thumb=thumb_now;
     std::array<unsigned char,DeckMixer::ThumbBytes> rgb{};
     for(unsigned d=0;d<2;d++)if(mixer->thumbnail(d,rgb))output.frame(d,rgb.data(),rgb.size());
    }
    MilkFx effective=fx;
    for(unsigned i=0;i<9;i++)effective.amount[i]=std::clamp(fx.amount[i]+mod_current[i+1],0.f,1.f);
    MilkVideo effective_video=video;effective_video.opacity=std::clamp(video.opacity+mod_current[10],0.f,1.f);
    mixer->draw(mixer->textures(),w,h,std::clamp(crossfade+mod_current[0],0.f,1.f),blackout,&effective,&effective_video);
    SDL_GL_SwapWindow(window);++rendered;
    if(preview&&preview_mixer){
     static Uint32 last_preview=0;const Uint32 now=SDL_GetTicks();
     if(now-last_preview>=32){
      last_preview=now;mixer->finish();
      if(SDL_GL_MakeCurrent(preview,preview_gl)==0){
       int pw=0,ph=0;SDL_GL_GetDrawableSize(preview,&pw,&ph);
       if(pw>0&&ph>0){preview_mixer->draw(mixer->textures(),pw,ph,float(selected),false);SDL_GL_SwapWindow(preview);preview_mixer->finish();}
      }
      if(SDL_GL_MakeCurrent(window,gl)!=0){std::fprintf(stderr,"MILK main context lost\n");running=false;}
     }
    }
   }else if(blackout&&clear_color&&clear&&bind_framebuffer&&disable){
    bind_framebuffer(0x8D40,0);disable(0x0C11);clear_color(0,0,0,1);clear(0x00004000);SDL_GL_SwapWindow(window);++rendered;
   }else if(!freeze||redraw_frozen){projectm_opengl_render_frame(pm);SDL_GL_SwapWindow(window);++rendered;redraw_frozen=false;}
   else SDL_Delay(8);
  }else SDL_Delay(16);
 }
 if(preview){if(SDL_GL_MakeCurrent(preview,preview_gl)==0)preview_mixer.reset();SDL_GL_MakeCurrent(window,gl);SDL_GL_DeleteContext(preview_gl);SDL_DestroyWindow(preview);}
 mixer.reset();if(pm_b)projectm_destroy(pm_b);
 projectm_destroy(pm);SDL_GL_DeleteContext(gl);SDL_DestroyWindow(window);SDL_Quit();return 0;
}
