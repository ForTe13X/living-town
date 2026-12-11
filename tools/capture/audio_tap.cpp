// Private diagnostic PCM tap. FMOD ABI layout checked against official 2.03 bindings.
// Captures a pass-through master-channel DSP boundary before OS mixing.
#include <windows.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <math.h>

typedef int (__stdcall *ReadFn)(void*,float*,float*,unsigned,int,int*);
struct Description {
    unsigned sdk; char name[32]; unsigned version; int inputs,outputs;
    void *create,*release,*reset; ReadFn read; void *process,*position;
    int parameters; void *parameter_desc; void *setters[4]; void *getters[4];
    void *should_process,*user,*register_system,*deregister_system,*mix_system;
};
static SRWLOCK gate=SRWLOCK_INIT;
static FILE* output=0;
static uint64_t samples=0;
static uint64_t callbacks=0, nonzero=0, lastFlush=0;
static float peak=0;
static int lastInput=0, activeStatus=-1, bypassStatus=-1;
static int channels=2, rate=48000;
static void* tap=0;
static void* master=0;
static HMODULE fmodModule=0;
typedef int (__stdcall *GroupGetDSP)(void*,int,void**);
typedef int (__stdcall *DSPGetSystem)(void*,void**);
typedef int (__stdcall *SystemCreateDSP)(void*,Description*,void**);
typedef int (__stdcall *GroupAddDSP)(void*,int,void*);
typedef int (__stdcall *GetFormat)(void*,int*,int*,int*);
typedef int (__stdcall *DSPSetBool)(void*,int);
typedef int (__stdcall *DSPGetBool)(void*,int*);
typedef int (__stdcall *DSPGetCount)(void*,int*);
static void u16(unsigned value){unsigned short v=(unsigned short)value;fwrite(&v,2,1,output);}
static void u32(unsigned value){fwrite(&value,4,1,output);}
static void header(unsigned bytes){
    rewind(output);fwrite("RIFF",4,1,output);u32(bytes+36);fwrite("WAVEfmt ",8,1,output);
    u32(16);u16(3);u16(channels);u32(rate);u32(rate*channels*4);u16(channels*4);u16(32);
    fwrite("data",4,1,output);u32(bytes);
}
static int __stdcall read_audio(void*,float* in,float* out,unsigned frames,int incoming,int* outgoing){
    *outgoing=incoming;
    if(incoming<=0 || !in || !out)return 0;
    if(in!=out)memcpy(out,in,(size_t)frames*incoming*sizeof(float));
    AcquireSRWLockExclusive(&gate);
    callbacks++;lastInput=incoming;
    if(output){
        channels=incoming;size_t count=(size_t)frames*incoming;
        fwrite(in,sizeof(float),count,output);samples+=(uint64_t)count;
        for(size_t i=0;i<count;i++){float a=fabsf(in[i]);if(a>0){nonzero++;if(a>peak)peak=a;}}
        if(samples-lastFlush>=(uint64_t)rate*channels){fflush(output);lastFlush=samples;}
    }
    ReleaseSRWLockExclusive(&gate);
    return 0;
}
extern "C" __declspec(dllexport) int capture_stop(){
    AcquireSRWLockExclusive(&gate);
    if(output){header((unsigned)(samples*4));fclose(output);output=0;}
    ReleaseSRWLockExclusive(&gate);return 0;
}
extern "C" __declspec(dllexport) int capture_start(uint64_t group,const char* filename){
    capture_stop();
    HMODULE fmod=GetModuleHandleA("fmod.dll");if(!fmod)return -10;
    fmodModule=fmod;
    if(!tap){
        GroupGetDSP get=(GroupGetDSP)GetProcAddress(fmod,"FMOD_ChannelGroup_GetDSP");
        DSPGetSystem get_system=(DSPGetSystem)GetProcAddress(fmod,"FMOD_DSP_GetSystemObject");
        SystemCreateDSP create=(SystemCreateDSP)GetProcAddress(fmod,"FMOD_System_CreateDSP");
        GroupAddDSP add=(GroupAddDSP)GetProcAddress(fmod,"FMOD_ChannelGroup_AddDSP");
        GetFormat format=(GetFormat)GetProcAddress(fmod,"FMOD_System_GetSoftwareFormat");
        if(!get||!get_system||!create||!add||!format)return -11;
        void *tail=0,*system=0;master=(void*)group;
        int status=get(master,-3,&tail);if(status)return 1000+status;
        status=get_system(tail,&system);if(status)return 2000+status;
        int speaker=0,raw=0;status=format(system,&rate,&speaker,&raw);if(status)return 3000+status;
        Description description={};description.sdk=110;strcpy_s(description.name,"Research PCM pass-through");
        description.version=0x00010000;description.inputs=1;description.outputs=1;description.read=read_audio;
        status=create(system,&description,&tap);if(status)return 4000+status;
        status=add(master,-3,tap);if(status){tap=0;return 5000+status;}
    }
    DSPSetBool set_active=(DSPSetBool)GetProcAddress(fmod,"FMOD_DSP_SetActive");
    DSPSetBool set_bypass=(DSPSetBool)GetProcAddress(fmod,"FMOD_DSP_SetBypass");
    if(!set_active || !set_bypass)return -13;
    activeStatus=set_active(tap,1);if(activeStatus)return 6000+activeStatus;
    bypassStatus=set_bypass(tap,0);if(bypassStatus)return 7000+bypassStatus;
    AcquireSRWLockExclusive(&gate);
    samples=0;callbacks=0;nonzero=0;peak=0;lastFlush=0;fopen_s(&output,filename,"wb");
    if(!output){ReleaseSRWLockExclusive(&gate);return -12;}
    header(0);fflush(output);
    ReleaseSRWLockExclusive(&gate);return 0;
}

extern "C" __declspec(dllexport) int capture_status_json(const char* filename){
    int active=-1,bypass=-1,idle=-1,inputs=-1,outputs=-1;
    if(tap&&fmodModule){
        DSPGetBool fn=(DSPGetBool)GetProcAddress(fmodModule,"FMOD_DSP_GetActive");if(fn)fn(tap,&active);
        fn=(DSPGetBool)GetProcAddress(fmodModule,"FMOD_DSP_GetBypass");if(fn)fn(tap,&bypass);
        fn=(DSPGetBool)GetProcAddress(fmodModule,"FMOD_DSP_GetIdle");if(fn)fn(tap,&idle);
        DSPGetCount count=(DSPGetCount)GetProcAddress(fmodModule,"FMOD_DSP_GetNumInputs");if(count)count(tap,&inputs);
        count=(DSPGetCount)GetProcAddress(fmodModule,"FMOD_DSP_GetNumOutputs");if(count)count(tap,&outputs);
    }
    FILE* report=0;fopen_s(&report,filename,"wb");if(!report)return -20;
    AcquireSRWLockShared(&gate);
    fprintf(report,"{\"callbacks\":%llu,\"samples\":%llu,\"nonzeroSamples\":%llu,\"peak\":%.9g,\"channels\":%d,\"sampleRate\":%d,\"lastInputChannels\":%d,\"active\":%d,\"bypass\":%d,\"idle\":%d,\"graphInputs\":%d,\"graphOutputs\":%d,\"setActiveStatus\":%d,\"setBypassStatus\":%d,\"boundary\":\"FMOD master-channel pass-through DSP before OS mix\"}",
        (unsigned long long)callbacks,(unsigned long long)samples,(unsigned long long)nonzero,peak,channels,rate,lastInput,active,bypass,idle,inputs,outputs,activeStatus,bypassStatus);
    ReleaseSRWLockShared(&gate);fclose(report);return 0;
}
