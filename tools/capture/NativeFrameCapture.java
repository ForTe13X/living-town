import java.io.*;
import java.lang.reflect.*;
import java.nio.*;
import java.nio.file.*;
import java.util.*;
import java.util.concurrent.*;
import java.util.zip.CRC32;

/** Render-thread readback into a bounded raw-video pipe. No desktop capture. */
public final class NativeFrameCapture {
    private static volatile boolean requested, running;
    private static Path root;
    private static int fps, seconds, width, height;
    private static long requestedAt, startedAt, nextFrame, captured, written, dropped, failures;
    private static long readNanos, maxReadNanos, lastStatus, lastCRC;
    private static String ffmpeg, fault="";
    private static Process encoder;
    private static ByteBuffer pixels;
    private static final ArrayBlockingQueue<Frame> ready=new ArrayBlockingQueue<>(3);
    private static final ArrayBlockingQueue<byte[]> free=new ArrayBlockingQueue<>(4);
    private static Method getInt, pixelStore, readBuffer, bindFramebuffer, bindBuffer, readPixels;
    private record Frame(byte[] bytes,long captureMillis,long readMicros,long crc) {}
    public static synchronized void start(Path target,int targetFps,int duration,String executable) throws Exception {
        if(requested || running) return;
        root=target;fps=targetFps;seconds=duration;ffmpeg=executable;
        requestedAt=System.currentTimeMillis();requested=true;
        Files.writeString(root.resolve("video-request.json"),"{\"wallClockMillis\":"+requestedAt+",\"fpsTarget\":"+fps+",\"seconds\":"+seconds+",\"boundary\":\"GL default framebuffer FRONT after swap\"}");
    }
    public static boolean expired() { return requested && System.currentTimeMillis()-requestedAt >= seconds*1000L; }
    public static void stop() { requested=false; }
    private static int integer(int key) throws Exception { return (Integer)getInt.invoke(null,key); }
    private static void store(int key,int value) throws Exception { pixelStore.invoke(null,key,value); }
    private static void initialize() throws Exception {
        Class<?> render=Class.forName("zombie.core.opengl.RenderThread");
        width=(Integer)render.getMethod("getDisplayWidth").invoke(null);
        height=(Integer)render.getMethod("getDisplayHeight").invoke(null);
        if(width<=0 || height<=0) throw new IllegalStateException("No drawable size");
        Class<?> gl11=Class.forName("org.lwjgl.opengl.GL11");
        getInt=gl11.getMethod("glGetInteger",int.class);
        pixelStore=gl11.getMethod("glPixelStorei",int.class,int.class);
        readBuffer=gl11.getMethod("glReadBuffer",int.class);
        readPixels=gl11.getMethod("glReadPixels",int.class,int.class,int.class,int.class,int.class,int.class,ByteBuffer.class);
        bindFramebuffer=Class.forName("org.lwjgl.opengl.GL30").getMethod("glBindFramebuffer",int.class,int.class);
        bindBuffer=Class.forName("org.lwjgl.opengl.GL15").getMethod("glBindBuffer",int.class,int.class);
        int bytes=Math.multiplyExact(Math.multiplyExact(width,height),4);
        pixels=ByteBuffer.allocateDirect(bytes);
        for(int i=0;i<4;i++) free.add(new byte[bytes]);
        List<String> command=List.of(ffmpeg,"-hide_banner","-y","-f","rawvideo","-pixel_format","rgba",
            "-video_size",width+"x"+height,"-framerate",Integer.toString(fps),"-use_wallclock_as_timestamps","1",
            "-i","pipe:0","-copyts","-start_at_zero","-an","-vf","vflip","-c:v","libx264",
            "-preset","veryfast","-crf","20","-pix_fmt","yuv420p","-fps_mode","vfr",
            "-movflags","+faststart",root.resolve("native-gameplay.mp4").toString());
        encoder=new ProcessBuilder(command).redirectError(root.resolve("ffmpeg-native.log").toFile())
            .redirectOutput(ProcessBuilder.Redirect.DISCARD).start();
        startedAt=System.currentTimeMillis();running=true;
        Files.writeString(root.resolve("video-command.txt"),String.join("\n",command));
        Thread writer=new Thread(()->writeFrames(),"Reference-native-video-writer");writer.setDaemon(true);writer.start();
        System.out.println("REFERENCE_AGENT native video started "+width+"x"+height+" target="+fps+" ffmpegPid="+encoder.pid());
    }
    private static void writeFrames() {
        int exit=-1;
        try(OutputStream pipe=new BufferedOutputStream(encoder.getOutputStream(),1024*1024);
                BufferedWriter times=Files.newBufferedWriter(root.resolve("capture-timing.csv"))) {
            times.write("frame,capture_wall_ms,pipe_write_wall_ms,read_us,crc32\n");
            while(requested || !ready.isEmpty()) {
                Frame frame=ready.poll(250,TimeUnit.MILLISECONDS);
                if(frame==null) continue;
                pipe.write(frame.bytes());pipe.flush();
                long writeAt=System.currentTimeMillis();
                written++;
                times.write(written+","+frame.captureMillis()+","+writeAt+","+frame.readMicros()+","+frame.crc()+"\n");
                if(written%fps==0) times.flush();
                free.offer(frame.bytes());
            }
        } catch(Throwable error) { fault=error.toString();requested=false;error.printStackTrace(); }
        try { if(encoder.waitFor(45,TimeUnit.SECONDS)) exit=encoder.exitValue(); } catch(Exception error) { fault=error.toString(); }
        running=false;
        try { status(true,exit); } catch(Exception error) { error.printStackTrace(); }
        System.out.println("REFERENCE_AGENT native video finished frames="+written+" exit="+exit);
    }
    public static void onRender() {
        if(!requested) return;
        long now=System.nanoTime();
        if(now<nextFrame) return;
        nextFrame=now+1_000_000_000L/fps;
        try {
            if(!running) initialize();
            byte[] bytes=free.poll();
            if(bytes==null) { dropped++;return; }
            int oldFbo=integer(0x8CAA), oldRead=integer(0x0C02), oldPbo=integer(0x88ED);
            int alignment=integer(0x0D05), row=integer(0x0D02), skipRows=integer(0x0D04), skipPixels=integer(0x0D03);
            long start=System.nanoTime();
            try {
                bindBuffer.invoke(null,0x88EB,0);
                bindFramebuffer.invoke(null,0x8CA8,0);
                readBuffer.invoke(null,0x0404);
                store(0x0D05,1);store(0x0D02,0);store(0x0D04,0);store(0x0D03,0);
                pixels.clear();
                readPixels.invoke(null,0,0,width,height,0x1908,0x1401,pixels);
                pixels.get(bytes);
            } finally {
                bindFramebuffer.invoke(null,0x8CA8,oldFbo);readBuffer.invoke(null,oldRead);
                store(0x0D05,alignment);store(0x0D02,row);store(0x0D04,skipRows);store(0x0D03,skipPixels);
                bindBuffer.invoke(null,0x88EB,oldPbo);
            }
            long elapsed=System.nanoTime()-start;readNanos+=elapsed;maxReadNanos=Math.max(maxReadNanos,elapsed);
            CRC32 crc=new CRC32();crc.update(bytes);lastCRC=crc.getValue();captured++;
            if(!ready.offer(new Frame(bytes,System.currentTimeMillis(),elapsed/1000,lastCRC))) { dropped++;free.offer(bytes); }
            if(System.currentTimeMillis()-lastStatus>5000) { lastStatus=System.currentTimeMillis();status(false,-1); }
        } catch(Throwable error) {
            failures++;fault=error.toString();
            if(failures<=3) error.printStackTrace();
            if(failures>10) requested=false;
        }
    }
    private static void status(boolean complete,int exit) throws Exception {
        long now=System.currentTimeMillis();
        String safe=fault.replace("\\","\\\\").replace("\"","\\\"").replace("\n"," ");
        String value="{\"complete\":"+complete+",\"wallClockMillis\":"+now+",\"requestedAtMillis\":"+requestedAt+
            ",\"startedAtMillis\":"+startedAt+",\"elapsedMillis\":"+(now-startedAt)+",\"width\":"+width+",\"height\":"+height+
            ",\"fpsTarget\":"+fps+",\"captured\":"+captured+",\"written\":"+written+",\"dropped\":"+dropped+
            ",\"readFailures\":"+failures+",\"meanReadMicros\":"+(captured==0?0:readNanos/captured/1000)+
            ",\"maxReadMicros\":"+maxReadNanos/1000+",\"lastCRC32\":"+lastCRC+",\"encoderPid\":"+(encoder==null?0:encoder.pid())+
            ",\"encoderExit\":"+exit+",\"fault\":\""+safe+"\",\"timestampMode\":\"rawvideo wallclock VFR; no fixed-rate retiming\"}";
        Files.writeString(root.resolve(complete?"video-final.json":"video-status.json"),value);
    }
}
