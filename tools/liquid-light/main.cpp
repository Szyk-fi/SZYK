// LIQUID LIGHT: separate SDL/OpenGL projection instrument.
#include <SDL.h>
#ifdef __APPLE__
#include <OpenGL/gl3.h>
#else
#define GL_GLEXT_PROTOTYPES 1
#include <GL/gl.h>
#include <GL/glext.h>
#endif
#include <algorithm>
#include <unordered_map>
#include "bubble_physics.hpp"
#include <array>
#include <deque>
#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <fstream>
#include <sstream>
#include <stdexcept>
#include <string>
#include <fcntl.h>
#include <unistd.h>
static constexpr int N=512,INK_N=1024;
static constexpr const char* vertex=R"GL(#version 330 core
out vec2 uv;
void main(){vec2 p=vec2(float((gl_VertexID<<1)&2),float(gl_VertexID&2));uv=p;gl_Position=vec4(p*2.-1.,0.,1.);}
)GL";
static std::string read(const std::string& p){std::ifstream f(p);if(!f)throw std::runtime_error("Missing shader: "+p);std::ostringstream s;s<<f.rdbuf();return s.str();}
static GLuint compile(GLenum type,const std::string& src){GLuint s=glCreateShader(type);const char* p=src.c_str();glShaderSource(s,1,&p,nullptr);glCompileShader(s);GLint ok=0;glGetShaderiv(s,GL_COMPILE_STATUS,&ok);if(!ok){char log[4096]{};glGetShaderInfoLog(s,sizeof log,nullptr,log);glDeleteShader(s);throw std::runtime_error(log);}return s;}
static GLuint program(const std::string& path,const std::string& vert=vertex){try{GLuint v=compile(GL_VERTEX_SHADER,vert),f=compile(GL_FRAGMENT_SHADER,read(path)),p=glCreateProgram();glAttachShader(p,v);glAttachShader(p,f);glLinkProgram(p);glDeleteShader(v);glDeleteShader(f);GLint ok=0;glGetProgramiv(p,GL_LINK_STATUS,&ok);if(!ok){char log[4096]{};glGetProgramInfoLog(p,sizeof log,nullptr,log);glDeleteProgram(p);throw std::runtime_error(log);}return p;}catch(const std::exception& e){throw std::runtime_error(path+": "+e.what());}}
static GLint uniform(GLuint p,const char* n){static std::unordered_map<GLuint,std::unordered_map<std::string,GLint>> cache;auto& m=cache[p];auto it=m.find(n);if(it!=m.end())return it->second;return m.emplace(n,glGetUniformLocation(p,n)).first->second;}
static void f(GLuint p,const char* n,float v){glUniform1f(uniform(p,n),v);}
static void i(GLuint p,const char* n,int v){glUniform1i(uniform(p,n),v);}
static void v2(GLuint p,const char* n,float x,float y){glUniform2f(uniform(p,n),x,y);}
#include "material_plate.hpp"
#include "live_preview.hpp"
#include "film_finish.hpp"
#include "liquid_video.hpp"
#include "gpu_timer.hpp"
#include "performance_tape.hpp"
#include "cv_input.hpp"
#include <filesystem>
#include <iomanip>
int main(int argc,char** argv){
 if(SDL_Init(SDL_INIT_VIDEO)!=0){std::fprintf(stderr,"%s\n",SDL_GetError());return 1;}
 SDL_GL_SetAttribute(SDL_GL_CONTEXT_MAJOR_VERSION,3);SDL_GL_SetAttribute(SDL_GL_CONTEXT_MINOR_VERSION,3);SDL_GL_SetAttribute(SDL_GL_CONTEXT_PROFILE_MASK,SDL_GL_CONTEXT_PROFILE_CORE);
#ifdef __APPLE__
 SDL_GL_SetAttribute(SDL_GL_CONTEXT_FLAGS,SDL_GL_CONTEXT_FORWARD_COMPATIBLE_FLAG);
#endif
 SDL_GL_SetAttribute(SDL_GL_DOUBLEBUFFER,1);
 auto dimension=[](const char* key,int fallback){if(const char* x=std::getenv(key)){char* end=nullptr;long n=std::strtol(x,&end,10);if(end!=x&&*end==0)return int(std::clamp(n,320L,4096L));}return fallback;};
 const char* captureEnv=std::getenv("ROVE_LIQUID_CAPTURE_DIR");
 const bool offline=captureEnv&&*captureEnv;
 const int requestedWidth=dimension("ROVE_LIQUID_WIDTH",1280),requestedHeight=dimension("ROVE_LIQUID_HEIGHT",720);
 // Offline rendering is intentionally independent of live input and asynchronous video.
 if(offline&&((argc>2&&std::string(argv[2])=="--control")||std::getenv("ROVE_LIQUID_VIDEO")||std::getenv("ROVE_LIQUID_FULLSCREEN"))){std::fprintf(stderr,"Offline capture cannot use live control, video or fullscreen\n");SDL_Quit();return 1;}
 SDL_Window* w=SDL_CreateWindow("ROVE / LIQUID LIGHT V34 DEV",SDL_WINDOWPOS_CENTERED,SDL_WINDOWPOS_CENTERED,requestedWidth,requestedHeight,SDL_WINDOW_OPENGL|(offline?0:SDL_WINDOW_RESIZABLE|SDL_WINDOW_ALLOW_HIGHDPI));
 if(!w){std::fprintf(stderr,"SDL window: %s\n",SDL_GetError());SDL_Quit();return 1;}SDL_GLContext ctx=SDL_GL_CreateContext(w);if(!ctx){std::fprintf(stderr,"OpenGL context: %s\n",SDL_GetError());SDL_DestroyWindow(w);SDL_Quit();return 1;}SDL_GL_SetSwapInterval(offline?0:1);if(std::getenv("ROVE_LIQUID_FULLSCREEN"))SDL_SetWindowFullscreen(w,SDL_WINDOW_FULLSCREEN_DESKTOP);
 std::fprintf(stderr,"LIQUID GL %s / %s\n",reinterpret_cast<const char*>(glGetString(GL_VERSION)),reinterpret_cast<const char*>(glGetString(GL_RENDERER)));
 GLint mrt=0,units=0;glGetIntegerv(GL_MAX_DRAW_BUFFERS,&mrt);glGetIntegerv(GL_MAX_TEXTURE_IMAGE_UNITS,&units);
 if(mrt<4||units<13){std::fprintf(stderr,"LIQUID requires 4 draw buffers and 13 fragment texture units (got %d, %d)\n",mrt,units);SDL_GL_DeleteContext(ctx);SDL_DestroyWindow(w);SDL_Quit();return 1;}
 int result=0;
 try{
  std::string root=argc>1?argv[1]:".";
  GLuint sim=program(root+"/sim.frag"),project=program(root+"/project.frag"),ink=program(root+"/ink.frag"),bubbleProg=program(root+"/bubble.frag",read(root+"/bubble.vert")),vao=0,tex[6]{},fb[6]{};
  glGenVertexArrays(1,&vao);glBindVertexArray(vao);glGenTextures(6,tex);glGenFramebuffers(6,fb);
  for(int k=0;k<6;k++){glBindTexture(GL_TEXTURE_2D,tex[k]);glTexImage2D(GL_TEXTURE_2D,0,GL_RGBA16F,k<4?N:INK_N,k<4?N:INK_N,0,GL_RGBA,GL_FLOAT,nullptr);glTexParameteri(GL_TEXTURE_2D,GL_TEXTURE_MIN_FILTER,GL_LINEAR);glTexParameteri(GL_TEXTURE_2D,GL_TEXTURE_MAG_FILTER,GL_LINEAR);glTexParameteri(GL_TEXTURE_2D,GL_TEXTURE_WRAP_S,GL_CLAMP_TO_EDGE);glTexParameteri(GL_TEXTURE_2D,GL_TEXTURE_WRAP_T,GL_CLAMP_TO_EDGE);glBindFramebuffer(GL_FRAMEBUFFER,fb[k]);glFramebufferTexture2D(GL_FRAMEBUFFER,GL_COLOR_ATTACHMENT0,GL_TEXTURE_2D,tex[k],0);if(glCheckFramebufferStatus(GL_FRAMEBUFFER)!=GL_FRAMEBUFFER_COMPLETE)throw std::runtime_error("Liquid state framebuffer unavailable");}
  GLuint bubbleData=0,bubbleTex=0,bubbleFb=0;
  glGenTextures(1,&bubbleData);glBindTexture(GL_TEXTURE_2D,bubbleData);glTexImage2D(GL_TEXTURE_2D,0,GL_RGBA32F,liquid::BubbleWorld::limit*2,1,0,GL_RGBA,GL_FLOAT,nullptr);glTexParameteri(GL_TEXTURE_2D,GL_TEXTURE_MIN_FILTER,GL_NEAREST);glTexParameteri(GL_TEXTURE_2D,GL_TEXTURE_MAG_FILTER,GL_NEAREST);
  glGenTextures(1,&bubbleTex);glBindTexture(GL_TEXTURE_2D,bubbleTex);glTexImage2D(GL_TEXTURE_2D,0,GL_RGBA16F,INK_N,INK_N,0,GL_RGBA,GL_FLOAT,nullptr);glTexParameteri(GL_TEXTURE_2D,GL_TEXTURE_MIN_FILTER,GL_LINEAR);glTexParameteri(GL_TEXTURE_2D,GL_TEXTURE_MAG_FILTER,GL_LINEAR);glTexParameteri(GL_TEXTURE_2D,GL_TEXTURE_WRAP_S,GL_CLAMP_TO_EDGE);glTexParameteri(GL_TEXTURE_2D,GL_TEXTURE_WRAP_T,GL_CLAMP_TO_EDGE);
  glGenFramebuffers(1,&bubbleFb);glBindFramebuffer(GL_FRAMEBUFFER,bubbleFb);glFramebufferTexture2D(GL_FRAMEBUFFER,GL_COLOR_ATTACHMENT0,GL_TEXTURE_2D,bubbleTex,0);if(glCheckFramebufferStatus(GL_FRAMEBUFFER)!=GL_FRAMEBUFFER_COMPLETE)throw std::runtime_error("Bubble optics framebuffer unavailable");
  MaterialPlate materialPlate(root),materialB(root);
  FilmFinish filmFinish(root);
  LiquidVideo video;bool videoSource=offline?video.startRaw(std::getenv("ROVE_LIQUID_RAW_VIDEO")):video.start(std::getenv("ROVE_LIQUID_VIDEO"));
  float videoAmount=videoSource?.65f:0.f;int videoMode=0;
  int surfaceMode=0;float opticsAmount=.65f,interferenceAmount=0.f,cvPressure=0.f,touchPressure=0.f;bool cvGate=false;Uint32 cvPressureAt=0,cvGateAt=0,touchPressureAt=0;
  LocalCvInput cvInput(offline?nullptr:std::getenv("ROVE_LIQUID_CV_PORT"));
  if(const char* x=std::getenv("ROVE_LIQUID_SURFACE"))surfaceMode=std::clamp(std::atoi(x),0,4);
  if(const char* x=std::getenv("ROVE_LIQUID_INTERFERENCE")){char* end=nullptr;float v=std::strtof(x,&end);if(end!=x&&*end==0&&std::isfinite(v))interferenceAmount=std::clamp(v,0.f,1.f);}
  if(const char* x=std::getenv("ROVE_LIQUID_OPTICS")){float v=std::strtof(x,nullptr);if(std::isfinite(v))opticsAmount=std::clamp(v,0.f,1.f);}
  PerformanceTape tape;
  if(offline)tape.load(std::getenv("ROVE_LIQUID_REPLAY"));
  else if(const char* record=std::getenv("ROVE_LIQUID_RECORD_TAPE")){if(*record&&!(argc>2&&std::string(argv[2])=="--control"))throw std::runtime_error("Tape recording requires --control");tape.startRecord(record);}
  float pourRate=0.f,pourClock=0.f,temperature=.5f,surfactant=0.f,px2=.72f,py2=.5f,squeeze2=0.f,tiltX=0.f,tiltY=0.f;
  float modAmount=0.f,modKick=0.f,modBass=0.f,modMid=0.f,modHigh=0.f,modBpm=120.f,modGesture=0.f,modMidi=0.f,modClock=0.f;
  bool midArmed=true;
  std::array<float,7> routes{1,1,1,1,1,1,1};
  Uint32 lastAudio=0;bool receivedAudio=false;
  std::filesystem::path setDir=std::getenv("ROVE_LIQUID_SETS")?std::getenv("ROVE_LIQUID_SETS"):root+"/sets";
  int setSlot=0;
  int targetPlate=0,overlapMode=0;float glassGap=1.f,mobility=.55f,fingering=.72f,marangoni=.55f,filament=.8f,micrograin=.65f,capillary=.45f,viscosityRatio=8.f,pressureDrive=1.f;
  bool pressureSolver=true;
  if(const char* x=std::getenv("ROVE_LIQUID_SOLVER"))pressureSolver=std::string(x)!="legacy";
  std::array<float,2> centersX{.5f,.5f},centersY{.5f,.5f},spreading{},sourceRadii{.055f,.055f};
  int filmLook=0;float filmAmount=1.f,halation=.30f,filmGrain=.25f,lampDrift=.20f;
  const char* filmNames[]={"Original","Burnt Amber","Faded Reversal","Oxidised Crimson","Tobacco Moss","Dusty Violet","Warm Silver"};
  int carrier=0,recipe=0;float diffusion=.45f,bleed=.35f,materialDepth=1.2f,materialEdge=.70f;
  liquid::BubbleWorld world;bool dynamicBubbles=true,bubbleDirty=true;float merging=.55f,tension=.65f;
  glDisable(GL_DEPTH_TEST);glDisable(GL_BLEND);glDisable(GL_SCISSOR_TEST);glActiveTexture(GL_TEXTURE0);
  bool running=true,reset=true,paused=false,black=false;float speed=.30f,viscosity=.7f,density=1.0f,zoom=.95f,grain=.028f,time=0.f,seed=12.f,squeeze=0.f,agitation=.55f,px=.5f,py=.5f;
  int palette=1,idx=0,plate=0,mirror=0,inject=-1,view=0,macroMode=2,dyeIndex=0;
  bool inkReset=true,drip=false;float dropSize=.055f,spread=0.f,dropSpread=.85f;float cx=.5f,cy=.5f;std::array<float,3> dye{1.f,.04f,.54f};
  struct Drop {float x,y,radius,spread;int carrier,plate;std::array<float,3> dye;};
  std::deque<Drop> drops;
  const char* carrierNames[]={"OIL DYE","WATER DYE","CLEAR DISPLACER","DENSE ABSORBER","AIR POCKET","HALO DYE"};
  auto queueDrip=[&](float x,float y,int k){if(macroMode==2){if(drops.size()<64)drops.push_back({x,y,dropSize,dropSpread,k,targetPlate,dye});else std::fprintf(stderr,"LIQUID LIGHT: drip queue full\n");}else{cx=x;cy=y;drip=true;}};
  const std::array<std::array<float,3>,24> dyes{{{1.f,.04f,.54f},{.02f,.85f,.95f},{.08f,.1f,1.f},{.15f,1.f,.12f},{1.f,.85f,.015f},{1.f,.20f,.02f},{.86f,.025f,.03f},{.53f,.04f,.94f},{.003f,.003f,.003f},{.98f,.95f,.84f},{.10f,.55f,.34f},{.94f,.42f,.79f},{0.737255f,0.317647f,0.137255f},{0.788235f,0.560784f,0.196078f},{0.854902f,0.752941f,0.517647f},{0.168627f,0.407843f,0.396078f},{0.133333f,0.258824f,0.372549f},{0.435294f,0.501961f,0.219608f},{0.545098f,0.141176f,0.152941f},{0.505882f,0.254902f,0.388235f},{0.349020f,0.254902f,0.470588f},{0.686275f,0.423529f,0.364706f},{0.227451f,0.152941f,0.133333f},{0.905882f,0.835294f,0.682353f}}};
  float feather=.02f,roundness=.16f,vignette=.44f,hotspot=0.f,bloom=0.f,branching=.4f,bubbles=0.f,wetEdge=0.f,sediment=0.f,offsetX=.07f,offsetY=-.04f,layerScale=1.f,layerRotation=.36f,layerDensity=1.f,layerSpeed=.71f,layerViscosity=.7f;
  std::array<std::array<float,16>,6> presets{};unsigned presetCount=0;{std::ifstream file(root+"/presets.txt");std::string line;while(std::getline(file,line)&&presetCount<6){if(line.empty()||line[0]=='#')continue;std::istringstream row(line);bool ok=true;for(float& v:presets[presetCount])if(!(row>>v)||!std::isfinite(v)){ok=false;break;}if(ok)++presetCount;}}
  unsigned presetIndex=0;
  float ripple=0.f,wheel=0.f,layer=0.f,injectSize=.04f;std::string pending;
  auto applyPreset=[&](unsigned p){if(p>=presetCount)return;presetIndex=p;const auto& a=presets[p];speed=a[0]/100;viscosity=a[1]/100;density=a[2]/100;palette=int(a[3]);agitation=a[4]/100;plate=int(a[5]);ripple=a[6]/100;wheel=a[7]/100;layer=a[8]/100;mirror=int(a[9]);branching=a[10]/100;bubbles=a[11]/100;wetEdge=a[12]/100;sediment=a[13]/100;hotspot=a[14]/100;bloom=a[15]/100;};
  if(argc>2&&std::string(argv[2])=="--control"){int flags=fcntl(STDIN_FILENO,F_GETFL);if(flags>=0)fcntl(STDIN_FILENO,F_SETFL,flags|O_NONBLOCK);}
  const bool controlled=argc>2&&std::string(argv[2])=="--control";
  
  PreviewPipe previewPipe(controlled);LiquidPreview monitor(controlled);bool previewOn=controlled;Uint32 previewAt=0;
   auto pointerUV=[&](float sx,float sy){
    int dw=0,dh=0;SDL_GL_GetDrawableSize(w,&dw,&dh);float aspect=float(std::max(dw,1))/std::max(dh,1);int solo=macroMode==2?surfaceMode:0;
    if(solo>=3){int tiles=solo==3?2:3;int tile=std::min(int(sx*tiles),tiles-1);sx=sx*tiles-tile;aspect/=tiles;solo=tile==0?1:tile==1?2:0;}
    float fit=view==0?zoom:std::max(aspect,1.f)*std::max(zoom,1.f);
    float gx=(2.f*sx-1.f)*aspect/fit;
    float gy=(1.f-2.f*sy)/fit;
    if(mirror>0){
     float a=std::atan2(gy,gx)+time*.045f,sector=6.2831853f/(mirror==1?4.f:6.f);
     a=std::abs(a+sector*.5f-sector*std::floor((a+sector*.5f)/sector)-sector*.5f);
     float rr=std::hypot(gx,gy);gx=rr*std::cos(a);gy=rr*std::sin(a);
    }
    const float ox=gx,oy=gy;
    gx+=ripple*.045f*std::sin(oy*18.f+ox*4.f+time*.73f);
    gy+=ripple*.045f*std::cos(ox*16.f-oy*3.f-time*.56f);
    float x,y;
    if(macroMode==2&&targetPlate==1&&solo==0){
     const float angle=layerRotation+modClock*.12f+time*.028f,c=std::cos(angle),s=std::sin(angle);
     x=(c*gx+s*gy)*.39f/std::max(layerScale,.2f)+.5f+offsetX;
     y=(-s*gx+c*gy)*.39f/std::max(layerScale,.2f)+.5f+offsetY;
    }else{
     float scale=view==0?.39f:.46f;x=gx*scale+.5f;y=gy*scale+.5f;
    }
    return std::array<float,2>{std::clamp(x,0.f,1.f),std::clamp(y,0.f,1.f)};
   };
  // Experimental recipe multipliers are applied at evaluation, so changing
  // a recipe does not overwrite the performer's base parameter settings.
  const std::array<std::array<float,3>,13> behavior{{{1,1,1},{1,1,1},{1,1,1},{1,1,1},{1,1,1},{1,1,1},{1,1,1},{1,1,1},{1.8f,1.3f,.55f},{.48f,.65f,1.25f},{1.1f,1.6f,.45f},{.72f,.7f,1.2f},{.35f,.48f,1.55f}}};
  bool resetReplyPending=false;
  auto checkpointReply=[&](const std::string& value){if(controlled)previewPipe.reply("LLSTATUS\t"+value+"\n");};
  auto checkpoint=[&](bool save){
   if(macroMode!=2||reset||inkReset){std::fprintf(stderr,"Checkpoint requires initialized material mode\n");checkpointReply("Initialize material mode first");return;}
   try{
    std::filesystem::create_directories(setDir);auto path=setDir/("plate-"+std::to_string(setSlot)+".lls");auto temp=path;temp+=".tmp";
    // Header describes both plates and a minimal composition-specific optical state.
    if(save){
     std::ofstream out(temp,std::ios::binary|std::ios::trunc);
     out<<std::setprecision(9)<<"LLS1 "<<materialPlate.resolution()<<" "<<recipe<<" "<<seed<<" "<<time<<" "<<filmLook<<" "<<filmAmount<<" "<<layer<<" "<<view<<" "<<overlapMode<<"\n";
     for(auto* mat:{&materialPlate,&materialB}){auto state=mat->snapshot();for(auto& channel:state)out.write(reinterpret_cast<const char*>(channel.data()),channel.size()*sizeof(float));}
     out.close();if(!out)throw std::runtime_error("Checkpoint write failed");std::filesystem::rename(temp,path);
    }else{
     std::ifstream in(path,std::ios::binary);std::string header,magic;int n,rec,look,v,overlap;float sd,t,amount,lay;
     if(!std::getline(in,header)||header.size()>256)throw std::runtime_error("Checkpoint header unavailable");
     std::istringstream h(header);
     if(!(h>>magic>>n>>rec>>sd>>t>>look>>amount>>lay>>v>>overlap)||magic!="LLS1"||n!=materialPlate.resolution()||rec<0||rec>12||look<0||look>6||v<0||v>2||overlap<0||overlap>1||!std::isfinite(sd)||!std::isfinite(t)||!std::isfinite(amount)||!std::isfinite(lay)||amount<0||amount>1||lay<0||lay>1)throw std::runtime_error("Checkpoint incompatible");
     MaterialPlate::State a,b;if(!materialPlate.readState(in,a)||!materialB.readState(in,b)||in.peek()!=EOF)throw std::runtime_error("Checkpoint data invalid");
     materialPlate.restore(a);materialB.restore(b);recipe=rec;seed=sd;time=t;filmLook=look;filmAmount=amount;layer=lay;view=v;overlapMode=overlap;
     spreading.fill(0.f);drops.clear();drip=false;spread=0;reset=inkReset=false;
    }
    std::fprintf(stderr,"LIQUID LIGHT checkpoint %s: %s\n",save?"saved":"loaded",path.c_str());
    if(save)checkpointReply("Saved plate "+std::to_string(setSlot+1));
    else if(controlled){std::ostringstream state;state<<"LLLOADED\t"<<recipe<<"\t"<<filmLook<<"\t"<<filmAmount<<"\t"<<layer<<"\t"<<view<<"\t"<<overlapMode<<"\n";previewPipe.reply(state.str());}
   }catch(const std::exception& e){std::fprintf(stderr,"LIQUID LIGHT checkpoint error: %s\n",e.what());checkpointReply("Checkpoint failed");}
  };
  unsigned showPreset=0;
  auto applyShow=[&](unsigned p){
   showPreset=p%52;recipe=int(showPreset/4);const int style=int(showPreset%4);
   const int grades[]={0,1,3,5,1,3,5,6,1,2,6,0,4};
   filmLook=style==0?0:grades[recipe];filmAmount=style==1?.75f:1.f;
   layer=style==3?.62f:0.f;overlapMode=style==3?1:0;view=style==0?0:1;
   speed=style==2?.18f:style==3?.48f:.30f;
   reset=true;inkReset=true;drops.clear();spreading.fill(0.f);
  };
  if(const char* x=std::getenv("ROVE_LIQUID_SHOW_PRESET")){char* end=nullptr;long p=std::strtol(x,&end,10);if(end!=x&&*end==0&&p>=0&&p<52)applyShow(unsigned(p));}
  const char* capturePath=std::getenv("ROVE_LIQUID_CAPTURE_DIR");int captureFrames=0,captured=0;
  if(capturePath&&*capturePath){
   captureFrames=180;if(const char* x=std::getenv("ROVE_LIQUID_CAPTURE_FRAMES")){char* end=nullptr;long n=std::strtol(x,&end,10);if(end!=x&&*end==0)captureFrames=int(std::clamp(n,1L,1800L));}
   std::filesystem::create_directories(capturePath);if(!std::filesystem::is_empty(capturePath))throw std::runtime_error("Choose an empty capture directory");
  }
  auto captureFrame=[&](int w,int h){
   if(w>4096||h>4096)throw std::runtime_error("Capture resolution exceeds 4096 px");
   std::vector<unsigned char> data(size_t(w)*h*3);glBindFramebuffer(GL_READ_FRAMEBUFFER,0);glReadBuffer(GL_BACK);glBindBuffer(GL_PIXEL_PACK_BUFFER,0);glPixelStorei(GL_PACK_ALIGNMENT,1);glReadPixels(0,0,w,h,GL_RGB,GL_UNSIGNED_BYTE,data.data());if(glGetError()!=GL_NO_ERROR)throw std::runtime_error("OpenGL capture failed");glPixelStorei(GL_PACK_ALIGNMENT,4);
   std::ostringstream name;name<<"frame_"<<std::setw(6)<<std::setfill('0')<<captured<<".ppm";
   std::ofstream out(std::filesystem::path(capturePath)/name.str(),std::ios::binary);out<<"P6\n"<<w<<" "<<h<<"\n255\n";
   for(int y=h-1;y>=0;y--)out.write(reinterpret_cast<const char*>(data.data()+size_t(y)*w*3),size_t(w)*3);
   if(!out)throw std::runtime_error("Capture write failed");
   ++captured;if(captured>=captureFrames)running=false;
  };
  const Uint32 tapeStart=SDL_GetTicks();
  auto audioClock=[&]()->Uint32{return offline?Uint32(uint64_t(captured)*1000/60):SDL_GetTicks();};
  auto command=[&](const std::string& s){std::istringstream in(s);std::string key;float a=0,b=0;in>>key>>a>>b;if(!std::isfinite(a)||!std::isfinite(b)||std::abs(a)>10000.f||std::abs(b)>10000.f)return;
   if(tape.recording()&&key=="load"){checkpointReply("Load unavailable during tape recording");return;}
   if(key=="surface")surfaceMode=std::clamp(int(a),0,4);else if(key=="optics")opticsAmount=std::clamp(a,0.f,1.f);
   else if(key=="contact"){materialPlate.setContactStrength(a);materialB.setContactStrength(a);}
   else if(key=="morphology"){materialPlate.setNaturalInit(a);materialB.setNaturalInit(a);}
   else if(key=="rounding"){materialPlate.setRounding(a);materialB.setRounding(a);}
   else if(key=="settling"){materialPlate.setSettling(a);materialB.setSettling(a);}
   else if(key=="drainage"){materialPlate.setDrainage(a);materialB.setDrainage(a);}
   else if(key=="surfaceflow"){materialPlate.setSurfaceFlow(a);materialB.setSurfaceFlow(a);}
   else if(key=="extension"){materialPlate.setExtension(a);materialB.setExtension(a);}
   else if(key=="stretchangle"){materialPlate.setStretchAngle(a);materialB.setStretchAngle(a);}
   else if(key=="stretchradius"){materialPlate.setStretchRadius(a);materialB.setStretchRadius(a);}
   else if(key=="detailtransport"){materialPlate.setDetailTransport(a);materialB.setDetailTransport(a);}
   else if(key=="dishdensity"){materialPlate.setDishDensity(a);materialB.setDishDensity(a);}
   else if(key=="interference")interferenceAmount=std::clamp(a,0.f,1.f);
   else if(key=="cv"&&a>=1&&a<=8&&std::floor(a)==a){float cv=std::clamp(b,-1.f,1.f),u=.5f+.5f*cv;switch(int(a)){
    case 1:cvPressure=cv;cvPressureAt=audioClock();break;case 2:speed=u*2.f;break;case 3:tiltX=cv;break;
    case 4:cvGateAt=audioClock();if(cv>.6f&&!cvGate){queueDrip(cx,cy,carrier);cvGate=true;}else if(cv<.2f)cvGate=false;break;
    case 5:layer=u;break;case 6:layerRotation=cv*3.14159265f;break;
    case 7:filmAmount=u;break;case 8:opticsAmount=u;break;
   }}
   else if(key=="speed")speed=std::clamp(a,0.f,2.f);else if(key=="viscosity")viscosity=std::clamp(a,0.f,1.f);else if(key=="density")density=std::clamp(a,.2f,2.f);else if(key=="zoom")zoom=std::clamp(a,.55f,3.f);else if(key=="grain")grain=std::clamp(a,0.f,.1f);else if(key=="palette")palette=std::clamp(int(a),0,3);else if(key=="aperture")view=a!=0?0:1;else if(key=="view")view=std::clamp(int(a),0,2);else if(key=="feather")feather=std::clamp(a,.002f,.25f);else if(key=="roundness")roundness=std::clamp(a,.02f,.48f);else if(key=="vignette")vignette=std::clamp(a,0.f,1.f);else if(key=="hotspot")hotspot=std::clamp(a,0.f,1.f);else if(key=="bloom")bloom=std::clamp(a,0.f,1.f);else if(key=="branching")branching=std::clamp(a,0.f,1.f);else if(key=="bubbles")bubbles=std::clamp(a,0.f,1.f);else if(key=="wetedge")wetEdge=std::clamp(a,0.f,1.f);else if(key=="sediment")sediment=std::clamp(a,0.f,1.f);else if(key=="offsetx")offsetX=std::clamp(a,-.3f,.3f);else if(key=="offsety")offsetY=std::clamp(a,-.3f,.3f);else if(key=="layerscale")layerScale=std::clamp(a,.5f,2.f);else if(key=="layerrotation")layerRotation=std::clamp(a,-3.1416f,3.1416f);else if(key=="layerdensity")layerDensity=std::clamp(a,.2f,2.f);else if(key=="layerspeed")layerSpeed=std::clamp(a,0.f,2.f);else if(key=="layerviscosity")layerViscosity=std::clamp(a,0.f,1.f);else if(key=="preset")applyPreset(unsigned(std::clamp(int(a),0,5)));else if(key=="pause")paused=a!=0;else if(key=="blackout")black=a!=0;else if(key=="reset"){resetReplyPending=true;seed+=37.;reset=true;inkReset=true;drops.clear();drip=false;spread=0.f;}else if(key=="squeeze")squeeze=std::clamp(a,-1.f,1.f);else if(key=="agitation")agitation=std::clamp(a,0.f,2.f);else if(key=="pressure"){px=std::clamp(a,0.f,1.f);py=std::clamp(b,0.f,1.f);}else if(key=="plate")plate=std::clamp(int(a),0,2);else if(key=="ripple")ripple=std::clamp(a,0.f,1.f);else if(key=="wheel")wheel=std::clamp(a,0.f,1.f);else if(key=="mirror")mirror=std::clamp(int(a),0,2);else if(key=="layer")layer=std::clamp(a,0.f,1.f);else if(key=="drop"){inject=std::clamp(int(a),0,3);injectSize=std::clamp(b,.008f,.16f);}else if(key=="macro"){const int next=std::clamp(int(a),0,2);if(next!=macroMode){macroMode=next;inkReset=true;reset=true;drops.clear();drip=false;spread=0.f;}}else if(key=="dye"){dyeIndex=std::clamp(int(a),0,23);dye=dyes[dyeIndex];}else if(key=="rgb"){float c;if(in>>c&&std::isfinite(c)){dye={std::clamp(a,.003f,.995f),std::clamp(b,.003f,.995f),std::clamp(c,.003f,.995f)};}}else if(key=="dropsize")dropSize=std::clamp(a,.008f,.16f);else if(key=="spread")dropSpread=std::clamp(a,0.f,2.f);else if(key=="drip"){queueDrip(std::clamp(a,0.f,1.f),std::clamp(b,0.f,1.f),carrier);}else if(key=="carrier")carrier=std::clamp(int(a),0,5);else if(key=="recipe"){recipe=std::clamp(int(a),0,12);if(macroMode==2){reset=true;inkReset=true;drops.clear();spread=0.f;}}else if(key=="diffusion")diffusion=std::clamp(a,0.f,1.f);else if(key=="bleed")bleed=std::clamp(a,0.f,1.f);else if(key=="materialdepth")materialDepth=std::clamp(a,.2f,3.f);else if(key=="materialedge")materialEdge=std::clamp(a,0.f,1.f);else if(key=="targetplate")targetPlate=std::clamp(int(a),0,1);else if(key=="overlap")overlapMode=std::clamp(int(a),0,1);else if(key=="glassgap")glassGap=std::clamp(a,.3f,2.f);else if(key=="mobility")mobility=std::clamp(a,0.f,1.f);else if(key=="fingering")fingering=std::clamp(a,0.f,1.f);else if(key=="marangoni")marangoni=std::clamp(a,0.f,1.f);else if(key=="filament")filament=std::clamp(a,0.f,1.f);else if(key=="micrograin")micrograin=std::clamp(a,0.f,1.f);else if(key=="capillary")capillary=std::clamp(a,0.f,1.f);else if(key=="solver"){pressureSolver=a!=0;}else if(key=="viscosityratio")viscosityRatio=std::clamp(a,.2f,20.f);else if(key=="injectionpressure")pressureDrive=std::clamp(a,0.f,3.f);else if(key=="filmlook")filmLook=std::clamp(int(a),0,6);else if(key=="filmamount")filmAmount=std::clamp(a,0.f,1.f);else if(key=="halation")halation=std::clamp(a,0.f,1.f);else if(key=="filmgrain")filmGrain=std::clamp(a,0.f,1.f);else if(key=="lampdrift")lampDrift=std::clamp(a,0.f,1.f);else if(key=="pour")pourRate=std::clamp(a,0.f,12.f);else if(key=="temperature")temperature=std::clamp(a,0.f,1.f);else if(key=="surfactant")surfactant=std::clamp(a,0.f,1.f);else if(key=="pressure2"){px2=std::clamp(a,0.f,1.f);py2=std::clamp(b,0.f,1.f);}else if(key=="squeeze2")squeeze2=std::clamp(a,-1.f,1.f);else if(key=="tilt"){tiltX=std::clamp(a,-1.f,1.f);tiltY=std::clamp(b,-1.f,1.f);}else if(key=="modamount")modAmount=std::clamp(a,0.f,1.f);else if(key=="modroute"){if(a>=0&&a<7)routes[int(a)]=std::clamp(b,0.f,1.f);}else if(key=="audio"){float mid=0,hi=0,bpm=120,gesture=0,midi=0;if(in>>mid>>hi>>bpm>>gesture>>midi&&std::isfinite(mid)&&std::isfinite(hi)&&std::isfinite(bpm)&&std::isfinite(gesture)&&std::isfinite(midi)){modKick=std::clamp(a,0.f,1.f);modBass=std::clamp(b,0.f,1.f);modMid=std::clamp(mid,0.f,1.f);modHigh=std::clamp(hi,0.f,1.f);modBpm=std::clamp(bpm,20.f,300.f);modGesture=std::clamp(gesture,0.f,1.f);modMidi=std::clamp(midi,0.f,1.f);lastAudio=audioClock();receivedAudio=true;}}else if(key=="videoamount")videoAmount=std::clamp(a,0.f,1.f);else if(key=="videomode")videoMode=std::clamp(int(a),0,2);else if(key=="showpreset")applyShow(unsigned(std::clamp(int(a),0,51)));else if(key=="setslot")setSlot=std::clamp(int(a),0,7);else if(key=="save")checkpoint(true);else if(key=="load")checkpoint(false);else if(key=="preview")previewOn=a!=0;else if(key=="touchdrip"){auto p=pointerUV(std::clamp(a,0.f,1.f),std::clamp(b,0.f,1.f));queueDrip(p[0],p[1],carrier); }else if(key=="touchpush"||key=="touchpull"){auto p=pointerUV(std::clamp(a,0.f,1.f),std::clamp(b,0.f,1.f));px=p[0];py=p[1];touchPressure=key=="touchpush"?1.f:-1.f;touchPressureAt=audioClock();}else if(key=="touchrelease"){touchPressure=0.f;}else if(key=="physical"){bool next=a!=0;if(next!=dynamicBubbles){dynamicBubbles=next;if(macroMode==1)inkReset=true;}}else if(key=="merge")merging=std::clamp(a,0.f,1.f);else if(key=="tension")tension=std::clamp(a,0.f,1.f);else if(key=="addbubble"){if(macroMode==2){queueDrip(std::clamp(a,0.f,1.f),std::clamp(b,0.f,1.f),4);}else if(macroMode==1&&dynamicBubbles){world.add(std::clamp(a,0.f,1.f),std::clamp(b,0.f,1.f),dropSize*.6f);bubbleDirty=true;}}else if(key=="quit")running=false;};
  auto last=SDL_GetPerformanceCounter();const double freq=double(SDL_GetPerformanceFrequency());double acc=0;
  const bool telemetry=std::getenv("ROVE_LIQUID_TELEMETRY")!=nullptr;
  LiquidGpuTimer gpuTimer(telemetry);
  auto reportAt=last;unsigned frames=0,simSteps=0,dropped=0;double worst=0.;
  while(running){
   SDL_Event e;while(SDL_PollEvent(&e)){if(e.type==SDL_QUIT)running=false;else if(!offline&&!tape.recording()&&e.type==SDL_KEYDOWN&&!e.key.repeat){switch(e.key.keysym.sym){
    case SDLK_ESCAPE:running=false;break;case SDLK_SPACE:paused=!paused;break;case SDLK_b:black=!black;break;case SDLK_a:case SDLK_v:view=(view+1)%3;break;case SDLK_p:if(presetCount)applyPreset((presetIndex+1)%presetCount);break;case SDLK_r:seed+=37.;reset=true;inkReset=true;drops.clear();drip=false;spread=0.f;break;case SDLK_f:SDL_SetWindowFullscreen(w,(SDL_GetWindowFlags(w)&SDL_WINDOW_FULLSCREEN_DESKTOP)?0:SDL_WINDOW_FULLSCREEN_DESKTOP);break;
    case SDLK_UP:speed=std::min(2.f,speed+.05f);break;case SDLK_DOWN:speed=std::max(0.f,speed-.05f);break;case SDLK_1:case SDLK_2:case SDLK_3:case SDLK_4:palette=e.key.keysym.sym-SDLK_1;break;
    case SDLK_c:macroMode=(macroMode+1)%3;inkReset=true;reset=true;drops.clear();drip=false;spread=0.f;std::fprintf(stderr,"LIQUID LIGHT mode: %s\n",macroMode==2?"MATERIAL FIELD":macroMode==1?"FLUORESCENT MACRO":"CLASSIC PLATES");break;
    case SDLK_TAB:targetPlate=1-targetPlate;std::fprintf(stderr,"Pipette plate %c\n",'A'+targetPlate);break;
    case SDLK_x:overlapMode=1-overlapMode;std::fprintf(stderr,"Optical overlap: %s\n",overlapMode?"ADDITIVE PROJECTORS":"SERIAL FILTERS");break;
    case SDLK_h:carrier=(carrier+1)%6;std::fprintf(stderr,"Material carrier: %s\n",carrierNames[carrier]);break;
    case SDLK_j:recipe=(recipe+1)%13;if(macroMode==2){reset=true;inkReset=true;drops.clear();spread=0.f;}break;
    case SDLK_F10:applyShow((showPreset+1)%52);break;
    case SDLK_F5:checkpoint(true);break;case SDLK_F9:checkpoint(false);break;
    case SDLK_F6:pourRate=pourRate>0?0.f:5.f;break;
    case SDLK_F7:modAmount=modAmount>0?0.f:.6f;break;
    case SDLK_F8:videoMode=(videoMode+1)%3;break;
    case SDLK_z:halation=halation>.01f?0.f:.30f;break;
    case SDLK_y:filmLook=(filmLook+1)%7;std::fprintf(stderr,"Film look: %s\n",filmNames[filmLook]);break;
    case SDLK_e:{float value=materialPlate.extensionAmount();value=std::abs(value)<.001f?.6f:value>0.f?-.6f:0.f;materialPlate.setExtension(value);materialB.setExtension(value);std::fprintf(stderr,"LIQUID LIGHT extension: %.2f\n",value);break;}
    case SDLK_COMMA:case SDLK_PERIOD:{float angle=materialPlate.extensionAngle()+(e.key.keysym.sym==SDLK_PERIOD?.261799388f:-.261799388f);if(angle>3.14159265f)angle-=6.2831853f;if(angle<-3.14159265f)angle+=6.2831853f;materialPlate.setStretchAngle(angle);materialB.setStretchAngle(angle);std::fprintf(stderr,"LIQUID LIGHT stretch angle: %.0f deg\n",angle*57.2957795f);break;}
    case SDLK_k:pressureSolver=!pressureSolver;std::fprintf(stderr,"LIQUID LIGHT solver: %s\n",pressureSolver?"DARCY":"LEGACY");break;
    case SDLK_o:dynamicBubbles=!dynamicBubbles;if(macroMode==1)inkReset=true;break;
    case SDLK_n:if(macroMode==2){queueDrip(cx,cy,4);}else if(macroMode==1&&dynamicBubbles){world.add(cx,cy,dropSize*.6f);bubbleDirty=true;}break;
    case SDLK_u:dyeIndex=(dyeIndex+12)%24;dye=dyes[dyeIndex];std::fprintf(stderr,"Dye bank: %s\n",dyeIndex>=12?"VINTAGE":"CLASSIC");break;
    case SDLK_d:dyeIndex=(dyeIndex/12)*12+(dyeIndex+1)%12;dye=dyes[dyeIndex];break;
    case SDLK_LEFTBRACKET:dropSize=std::max(.008f,dropSize-.008f);break;case SDLK_RIGHTBRACKET:dropSize=std::min(.16f,dropSize+.008f);break;
    case SDLK_g:plate=(plate+1)%3;break;case SDLK_l:layer=layer>.01f?0.f:.65f;break;case SDLK_w:wheel=wheel>.01f?0.f:.65f;break;case SDLK_t:ripple=ripple>.01f?0.f:.65f;break;case SDLK_m:mirror=(mirror+1)%3;break;
    case SDLK_5:case SDLK_6:case SDLK_7:case SDLK_8:inject=e.key.keysym.sym-SDLK_5;injectSize=.045f;break;
    case SDLK_LEFT:density=std::max(.2f,density-.05f);break;case SDLK_RIGHT:density=std::min(2.f,density+.05f);break;default:break;}
   }}
   if(controlled){char buf[256];for(int attempt=0;attempt<8;attempt++){auto n=::read(STDIN_FILENO,buf,sizeof buf);if(n==0){running=false;break;}if(n<0)break;pending.append(buf,size_t(n));}size_t at;while((at=pending.find('\n'))!=std::string::npos){auto line=pending.substr(0,at);if(tape.recording())tape.record(unsigned(uint64_t(SDL_GetTicks()-tapeStart)*60/1000),line);command(line);pending.erase(0,at+1);}if(pending.size()>4096)pending.clear();}
   if(offline)tape.dispatch(unsigned(captured),command);
   else cvInput.poll([&](const std::string& line){if(tape.recording())tape.record(unsigned(uint64_t(SDL_GetTicks()-tapeStart)*60/1000),line);command(line);});
   if(audioClock()-cvPressureAt>500)cvPressure=0.f;
   if(audioClock()-touchPressureAt>400)touchPressure=0.f;
   if(audioClock()-cvGateAt>500)cvGate=false;
   int width=0,height=0,ww=0,wh=0;SDL_GL_GetDrawableSize(w,&width,&height);SDL_GetWindowSize(w,&ww,&wh);if(offline&&(width!=requestedWidth||height!=requestedHeight))throw std::runtime_error("Offline drawable does not match requested dimensions");if(width<=0||height<=0||wh<=0){SDL_Delay(10);continue;}
   int mx,my;const auto mouse=(offline||tape.recording()||surfaceMode!=0)?0u:SDL_GetMouseState(&mx,&my);float localSqueeze=std::clamp(squeeze+cvPressure+touchPressure,-1.f,1.f);static bool oldMiddle=false;const bool middle=mouse&SDL_BUTTON_MMASK;const bool shift=SDL_GetModState()&KMOD_SHIFT;static bool oldShiftClick=false;const bool shiftClick=shift&&(mouse&SDL_BUTTON_LMASK);
   // Match the actual projection transform, including the independent B plate.
   if(mouse&(SDL_BUTTON_LMASK|SDL_BUTTON_RMASK)){auto p=pointerUV(float(mx)/std::max(ww,1),float(my)/std::max(wh,1));px=p[0];py=p[1];localSqueeze=(mouse&SDL_BUTTON_LMASK)?1.f:-1.f;}
   if((middle&&!oldMiddle)||(shiftClick&&!oldShiftClick)){auto p=pointerUV(float(mx)/std::max(ww,1),float(my)/std::max(wh,1));queueDrip(p[0],p[1],carrier);}oldMiddle=middle;oldShiftClick=shiftClick;if(shiftClick)localSqueeze=squeeze;
   auto now=SDL_GetPerformanceCounter();acc+=std::min(.10,double(now-last)/freq);last=now;
   // Fixed simulation timestep: output refresh does not change liquid speed.
   if(captureFrames>0)acc=1./60.;
   if(paused)acc=0;
   gpuTimer.begin();
   int steps=0;while(reset||inkReset||(!paused&&(acc>=1./60.||drip)&&steps<5)){
    if(!reset&&!inkReset&&!paused){time+=1.f/60.f;acc=std::max(0.,acc-1./60.);}
    if(macroMode==2){
     const bool fresh=reset||inkReset;
     if(fresh){spreading.fill(0.f);pourClock=0.f;}
     if(!fresh){
      const float live=receivedAudio&&audioClock()-lastAudio<500?modAmount:0.f;
      modClock+=live*routes[4]*modBpm/60.f/60.f;modClock=std::fmod(modClock,52.3598776f);
      if(pourRate>0){pourClock+=pourRate/60.f;if(pourClock>=1.f){pourClock-=1.f;queueDrip(cx,cy,carrier);}}
      if(live<=.01f||modMid*routes[2]<.24f)midArmed=true;
      if(live>.01f&&modMid*routes[2]>.62f&&midArmed){queueDrip(cx,cy,carrier);midArmed=false;}
     }
     const float live=receivedAudio&&audioClock()-lastAudio<500?modAmount:0.f;
     const auto& behaviorRow=behavior[recipe];
     const bool add=!fresh&&!drops.empty();
     Drop d{cx,cy,dropSize,dropSpread,carrier,targetPlate,dye};
     if(add){d=drops.front();drops.pop_front();cx=d.x;cy=d.y;centersX[d.plate]=d.x;centersY[d.plate]=d.y;spreading[d.plate]=d.spread;sourceRadii[d.plate]=d.radius;}
     for(int k=0;k<2;k++){
      auto& mat=k==0?materialPlate:materialB;
      // Keep B initialized; skip its invisible idle work to save bandwidth.
      if(k==1&&!fresh&&surfaceMode<2&&layer<=.001f&&targetPlate!=1&&!(add&&d.plate==1)&&spreading[k]<.005f)continue;
      mat.step(fresh,add&&d.plate==k,d.carrier,(recipe>=3?recipe:(recipe+k)%3),time+k*21.f,seed+k*317.f,speed*(k==0?1.f:layerSpeed)*(.85f+.30f*temperature)*(1.f+live*.5f*modBass*routes[1]),k==0?viscosity:layerViscosity,std::clamp(tension*behaviorRow[1]*(1.f-.7f*surfactant),0.f,1.f),std::clamp(diffusion*behaviorRow[2],0.f,1.f),std::clamp(bleed+surfactant*.25f,0.f,1.f),branching,spreading[k],d.radius,k==targetPlate?std::clamp(localSqueeze+live*(.5f*modKick*routes[0]+.35f*modGesture*routes[5]+.25f*modMidi*routes[6]),-1.f,1.f):0.f,centersX[k],centersY[k],px,py,mobility,fingering,marangoni,filament,std::clamp(micrograin+live*.2f*modHigh*routes[3],0.f,1.f),std::clamp(capillary*behaviorRow[1]*(1.f-.7f*surfactant),0.f,1.f),d.dye,pressureSolver,std::clamp(viscosityRatio*behaviorRow[0]*(1.5f-temperature),.2f,20.f),glassGap,pressureDrive,sourceRadii[k],px2,py2,k==targetPlate?squeeze2:0.f,tiltX,tiltY,agitation);
      spreading[k]*=.994f;
     }
     reset=false;inkReset=false;if(fresh&&resetReplyPending){checkpointReply("Plate reset");resetReplyPending=false;}++steps;continue;
    }
    for(int deck=0;deck<2;deck++){
     glBindFramebuffer(GL_FRAMEBUFFER,fb[deck*2+1-idx]);glViewport(0,0,N,N);glUseProgram(sim);glBindTexture(GL_TEXTURE_2D,tex[deck*2+idx]);
     // Each dish has its own persistent field, rotation and dye seed.
     i(sim,"previous",0);i(sim,"reset",reset);i(sim,"plate",deck==0?plate:2);
     i(sim,"injectChannel",deck==0&&!reset?inject:-1);f(sim,"injectSize",injectSize);
     f(sim,"seed",seed+deck*317.f);f(sim,"time",time+deck*21.f);f(sim,"speed",speed*(deck==0?1.f:layerSpeed));f(sim,"viscosity",deck==0?viscosity:layerViscosity);f(sim,"branching",branching);f(sim,"bubbles",bubbles);
     f(sim,"squeeze",deck==0?localSqueeze:0.f);f(sim,"agitation",agitation);
     v2(sim,"pressure",px,py);v2(sim,"texel",1.f/N,1.f/N);glDrawArrays(GL_TRIANGLES,0,3);
    }
    glBindFramebuffer(GL_FRAMEBUFFER,fb[4+1-idx]);glViewport(0,0,INK_N,INK_N);glUseProgram(ink);glBindTexture(GL_TEXTURE_2D,tex[4+idx]);
    i(ink,"previous",0);i(ink,"dynamicBubbles",dynamicBubbles);i(ink,"reset",inkReset||reset);i(ink,"macroMode",macroMode);i(ink,"drip",drip);f(ink,"time",time);f(ink,"seed",seed);f(ink,"speed",speed);f(ink,"branching",branching);f(ink,"dt",paused?0.f:1.f);
    f(ink,"spread",spread);f(ink,"amount",dropSize);v2(ink,"center",cx,cy);v2(ink,"texel",1.f/INK_N,1.f/INK_N);glUniform3fv(glGetUniformLocation(ink,"dye"),1,dye.data());glDrawArrays(GL_TRIANGLES,0,3);
    if(macroMode==1&&dynamicBubbles){
     if(reset||inkReset)world.reset(static_cast<uint32_t>(seed*913.f));
     else if(!paused){float push=std::clamp(spread*.5f+(drip?dropSpread*.8f:0.f),0.f,2.f);world.step(1.f/60.f,time,speed,viscosity,std::clamp(localSqueeze+push,-2.f,2.f),push>.04f?cx:px,push>.04f?cy:py,merging,tension);}
     bubbleDirty=true;
    }
    if(!inkReset&&!reset&&drip){spread=dropSpread;drip=false;}else spread*=.994f;
    if(!reset)inject=-1;idx=1-idx;reset=false;inkReset=false;if(resetReplyPending){checkpointReply("Plate reset");resetReplyPending=false;}++steps;
   }
   if(steps>=5){if(acc>=1./60.)++dropped;acc=0;}
   if(macroMode==1&&dynamicBubbles&&bubbleDirty){
    const auto packed=world.packed();glActiveTexture(GL_TEXTURE0);glBindTexture(GL_TEXTURE_2D,bubbleData);
    if(!packed.empty())glTexSubImage2D(GL_TEXTURE_2D,0,0,0,static_cast<GLsizei>(packed.size()),1,GL_RGBA,GL_FLOAT,packed.data());
    glBindFramebuffer(GL_FRAMEBUFFER,bubbleFb);glViewport(0,0,INK_N,INK_N);glClearColor(0,0,0,0);glClear(GL_COLOR_BUFFER_BIT);
    glUseProgram(bubbleProg);i(bubbleProg,"bubbleData",0);glActiveTexture(GL_TEXTURE1);glBindTexture(GL_TEXTURE_2D,tex[4+idx]);i(bubbleProg,"pigment",1);f(bubbleProg,"time",time);
    glEnable(GL_BLEND);glBlendFunc(GL_ONE,GL_ONE_MINUS_SRC_ALPHA);glDrawArraysInstanced(GL_TRIANGLE_STRIP,0,4,static_cast<GLsizei>(world.bubbles.size()));glDisable(GL_BLEND);glActiveTexture(GL_TEXTURE0);bubbleDirty=false;
   }
   glBindFramebuffer(GL_FRAMEBUFFER,0);glViewport(0,0,width,height);
   if(offline)video.advanceRaw();
   if(black){glClearColor(0,0,0,1);glClear(GL_COLOR_BUFFER_BIT);}else{
    const bool finish=surfaceMode<3&&filmLook!=0&&filmAmount>.001f&&(halation+filmGrain+lampDrift)>.001f&&filmFinish.begin(width,height);
    glUseProgram(project);i(project,"surfaceMode",macroMode==2?surfaceMode:0);f(project,"opticsAmount",opticsAmount);f(project,"interferenceAmount",interferenceAmount);bool videoReady=video.bind(project);f(project,"videoAmount",videoReady?videoAmount:0.f);i(project,"videoMode",videoMode);i(project,"filmLook",filmLook);f(project,"filmAmount",filmAmount);materialPlate.bind(project);materialB.bind(project,true);i(project,"overlapMode",overlapMode);f(project,"glassGap",glassGap);f(project,"materialDepth",materialDepth);f(project,"materialEdge",materialEdge);f(project,"micrograin",micrograin);glActiveTexture(GL_TEXTURE3);glBindTexture(GL_TEXTURE_2D,bubbleTex);i(project,"bubbleLayer",3);i(project,"dynamicBubbles",dynamicBubbles);glActiveTexture(GL_TEXTURE2);glBindTexture(GL_TEXTURE_2D,tex[4+idx]);i(project,"pigment",2);i(project,"macroMode",macroMode);glActiveTexture(GL_TEXTURE1);glBindTexture(GL_TEXTURE_2D,tex[2+idx]);i(project,"liquidB",1);glActiveTexture(GL_TEXTURE0);glBindTexture(GL_TEXTURE_2D,tex[idx]);i(project,"liquid",0);f(project,"layer",layer);f(project,"ripple",ripple);f(project,"wheel",wheel);i(project,"mirror",mirror);f(project,"opticalTime",time);f(project,"aspect",float(width)/height);f(project,"zoom",zoom);f(project,"density",density);f(project,"time",time);f(project,"grain",grain);i(project,"viewMode",view);f(project,"feather",feather);f(project,"roundness",roundness);f(project,"vignette",vignette);f(project,"hotspot",hotspot);f(project,"bloom",bloom);f(project,"wetEdge",wetEdge);f(project,"sediment",sediment);f(project,"bubbles",bubbles);v2(project,"layerOffset",offsetX,offsetY);f(project,"layerScale",layerScale);f(project,"layerRotation",layerRotation+modClock*.12f);f(project,"layerDensity",layerDensity);i(project,"palette",palette);glDrawArrays(GL_TRIANGLES,0,3);
    if(finish)filmFinish.draw(halation*filmAmount,filmGrain*filmAmount,lampDrift*filmAmount,captureFrames>0?captured/60.f:SDL_GetTicks()/1000.f,view,feather,roundness);
   }
   if(controlled){monitor.poll(previewPipe);if(previewOn&&SDL_GetTicks()-previewAt>=42){previewAt=SDL_GetTicks();monitor.capture(width,height);}}
   gpuTimer.end();
   if(captureFrames>0)captureFrame(width,height);
   SDL_GL_SwapWindow(w);
   if(telemetry){auto end=SDL_GetPerformanceCounter();++frames;simSteps+=steps;worst=std::max(worst,double(end-now)/freq*1000.);double elapsed=double(end-reportAt)/freq;if(elapsed>=2.){std::fprintf(stderr,"LIQUID PERF %.1f swap/s, %.1f sim steps/s, worst frame work+swap %.1f ms, %u backlog drops, drawable %dx%d\n",frames/elapsed,simSteps/elapsed,worst,dropped,width,height);gpuTimer.report();reportAt=end;frames=simSteps=dropped=0;worst=0.;}}
  }
  tape.finish();
  if(offline&&!tape.complete())std::fprintf(stderr,"Performance tape extends beyond requested clip\n");
  if(offline&&captured!=captureFrames){std::fprintf(stderr,"Capture incomplete: %d / %d frames\n",captured,captureFrames);result=1;}
  glDeleteTextures(1,&bubbleData);glDeleteTextures(1,&bubbleTex);glDeleteFramebuffers(1,&bubbleFb);glDeleteProgram(bubbleProg);glDeleteFramebuffers(6,fb);glDeleteTextures(6,tex);glDeleteProgram(ink);glDeleteVertexArrays(1,&vao);glDeleteProgram(sim);glDeleteProgram(project);
 }catch(const std::exception& e){std::fprintf(stderr,"LIQUID LIGHT: %s\n",e.what());result=1;}
 SDL_GL_DeleteContext(ctx);SDL_DestroyWindow(w);SDL_Quit();return result;
}
