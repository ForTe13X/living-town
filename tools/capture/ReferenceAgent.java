import java.lang.instrument.*;
import java.nio.file.*;
import java.security.ProtectionDomain;
import java.lang.reflect.*;
import java.util.*;
import org.objectweb.asm.*;

/** Private instrumentation: control Lua and request screenshots on game's own logic thread. */
public class ReferenceAgent {
    private static Path root;
    private static final Set<String> consumed = new HashSet<>();
    private static long lastScan;
    private static long lastAudioStatus;
    private static boolean audioStarted;
    private static LiveInteriorSound interiorSound;
    private static Object tapLibrary;
    private static int tapCall(String function, Object... arguments) throws Exception {
        if (tapLibrary == null) {
            tapLibrary = Class.forName("com.sun.jna.NativeLibrary").getMethod("getInstance",String.class)
                .invoke(null,System.getProperty("reference.tap"));
        }
        Object fn = tapLibrary.getClass().getMethod("getFunction",String.class).invoke(tapLibrary,function);
        return (Integer)fn.getClass().getMethod("invokeInt",Object[].class).invoke(fn,(Object)arguments);
    }
    public static void premain(String args, Instrumentation inst) throws Exception {
        root = Path.of(args).toAbsolutePath();
        Files.createDirectories(root.resolve("commands"));
        DoorLoadOffsets.configure(root);
        inst.addTransformer(new ClassFileTransformer() {
            public byte[] transform(ClassLoader loader, String name, Class<?> cls,
                    ProtectionDomain domain, byte[] original) {
                if (!"zombie/GameWindow".equals(name) && !"zombie/core/opengl/RenderThread".equals(name) && !DoorLoadOffsets.observes(name)) return null;
                try {
                    ClassReader reader = new ClassReader(original);
                    ClassWriter writer = new ClassWriter(reader, ClassWriter.COMPUTE_MAXS);
                    reader.accept(new ClassVisitor(Opcodes.ASM9, writer) {
                        public MethodVisitor visitMethod(int access, String method, String desc,
                                String signature, String[] exceptions) {
                            MethodVisitor base = super.visitMethod(access, method, desc, signature, exceptions);
                            if (DoorLoadOffsets.observes(name)) return DoorLoadOffsets.reader(name, method, desc, base);
                            if(name.equals("zombie/core/opengl/RenderThread") && method.equals("renderStep") && desc.equals("()Z")) {
                                return new MethodVisitor(Opcodes.ASM9,base) {
                                    public void visitInsn(int opcode) {
                                        if(opcode==Opcodes.IRETURN) visitMethodInsn(Opcodes.INVOKESTATIC,"NativeFrameCapture","onRender","()V",false);
                                        super.visitInsn(opcode);
                                    }
                                };
                            }
                            if (!name.equals("zombie/GameWindow") || !method.equals("logic") || !desc.equals("()V")) return base;
                            return new MethodVisitor(Opcodes.ASM9, base) {
                                public void visitCode() {
                                    super.visitCode();
                                    visitMethodInsn(Opcodes.INVOKESTATIC, "ReferenceAgent", "onLogic", "()V", false);
                                }
                            };
                        }
                    }, 0);
                    byte[] result = writer.toByteArray();
                    result[6] = original[6]; result[7] = original[7];
                    System.out.println("REFERENCE_AGENT instrumented "+name+"; original installation untouched");
                    return result;
                } catch (Throwable error) { error.printStackTrace(); return null; }
            }
        });
    }
    public static void onLogic() {
        long now = System.currentTimeMillis();
        if (now - lastScan < 500) return;
        lastScan = now;
        if (interiorSound != null) {
            try { interiorSound.sample(); }
            catch (Exception error) {
                error.printStackTrace();
                interiorSound = null;
            }
        }
        if(NativeFrameCapture.expired()) {
            NativeFrameCapture.stop();
            if(audioStarted) try {
                tapCall("capture_status_json",root.resolve("audio-final.json").toString());
                tapCall("capture_stop");audioStarted=false;
            } catch(Exception error) { error.printStackTrace(); }
        }
        if(audioStarted && now-lastAudioStatus>5000) {
            lastAudioStatus=now;
            try { tapCall("capture_status_json",root.resolve("audio-status.json").toString()); } catch(Exception error) { error.printStackTrace(); }
        }
        try (var commands = Files.list(root.resolve("commands"))) {
            for (Path file : commands.sorted().toList()) {
                if (consumed.contains(file.toString())) continue;
                if (file.getFileName().toString().contains(".ingame.") &&
                    !(Boolean)Class.forName("zombie.GameWindow").getMethod("isIngameState").invoke(null)) continue;
                if (file.getFileName().toString().contains(".menu.")) {
                    Object machine=Class.forName("zombie.GameWindow").getField("states").get(null);
                    Object current=machine.getClass().getField("current").get(machine);
                    if(current==null || !current.getClass().getName().equals("zombie.gameStates.MainScreenState"))continue;
                }
                if (file.toString().endsWith(".room-fade-settings")) {
                    Class<?> cell = Class.forName("zombie.iso.fboRenderChunk.FBORenderCell");
                    Object renderer = cell.getField("instance").get(null);
                    Files.writeString(root.resolve("room-fade-settings.json"), String.format(Locale.ROOT,
                        "{\"individual_rooms\":%s,\"blackness\":%s,\"duration_ms\":%d}",
                        cell.getMethod("shouldDarkenIndividualRooms").invoke(renderer),
                        cell.getField("blackedOutRoomFadeBlackness").getFloat(null),
                        cell.getField("blackedOutRoomFadeDurationMs").getLong(null)));
                    consumed.add(file.toString());continue;
                }
                if (file.toString().endsWith(".interior-sound")) {
                    interiorSound = new LiveInteriorSound(root.resolve("interior-sound.jsonl"));
                    consumed.add(file.toString());continue;
                }
                if (file.toString().endsWith(".audio-start")) {
                    long group=(Long)Class.forName("fmod.javafmod").getMethod("FMOD_System_GetMasterChannelGroup").invoke(null);
                    int status=tapCall("capture_start",group,Files.readString(file).trim());
                    audioStarted=status==0;
                    System.out.println("REFERENCE_AGENT native PCM capture start status="+status);
                    Files.writeString(root.resolve("audio-start.json"),"{\"wallClockMillis\":"+now+",\"status\":"+status+"}");
                    consumed.add(file.toString());continue;
                }
                if (file.toString().endsWith(".audio-stop")) {
                    System.out.println("REFERENCE_AGENT native PCM capture stop status="+tapCall("capture_stop"));
                    consumed.add(file.toString());continue;
                }
                if(file.toString().endsWith(".video-start")) {
                    NativeFrameCapture.start(root,Integer.getInteger("reference.fps",15),Integer.getInteger("reference.seconds",490),System.getProperty("reference.ffmpeg","ffmpeg"));
                    consumed.add(file.toString());continue;
                }
                if(file.toString().endsWith(".capture-stop")) {
                    NativeFrameCapture.stop();
                    tapCall("capture_status_json",root.resolve("audio-final.json").toString());
                    tapCall("capture_stop");audioStarted=false;
                    consumed.add(file.toString());continue;
                }
                if (file.toString().endsWith(".enter")) {
                    Object machine = Class.forName("zombie.GameWindow").getField("states").get(null);
                    Object current = machine.getClass().getField("current").get(machine);
                    if (current == null || !current.getClass().getName().equals("zombie.gameStates.GameLoadingState")) continue;
                    Field force = current.getClass().getDeclaredField("forceDone");
                    force.setAccessible(true);
                    force.setBoolean(current, true);
                    consumed.add(file.toString());
                    System.out.println("REFERENCE_AGENT requested loading continuation through forceDone");
                    continue;
                }
                if (file.toString().endsWith(".door-records") || file.toString().endsWith(".door-objects")) {
                    LiveDoorRecords.capture(file,root.resolve(file.getFileName()+".jsonl"),file.toString().endsWith(".door-records"));
                    consumed.add(file.toString());continue;
                }
                if (!file.toString().endsWith(".lua")) continue;
                Class<?> lua = Class.forName("zombie.Lua.LuaManager");
                lua.getMethod("RunLua", String.class).invoke(null, file.toString().replace('\\', '/'));
                consumed.add(file.toString());
                System.out.println("REFERENCE_AGENT executed " + file.getFileName());
            }
        } catch (Throwable error) {
            System.err.println("REFERENCE_AGENT command error " + error);
        }
    }
}
