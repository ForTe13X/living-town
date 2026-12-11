import java.nio.ByteBuffer;
import java.nio.file.*;
import java.util.*;
import org.objectweb.asm.*;

/** Observe reader positions for doors in selected squares of a copied world. The buffer is read only. */
public final class DoorLoadOffsets {
    private static final String SQUARE = "zombie/iso/IsoGridSquare";
    private static final String DOOR = "zombie/iso/objects/IsoDoor";
    private static final Set<List<Integer>> targets = new HashSet<>();
    private static final ThreadLocal<Reading> current = new ThreadLocal<>();
    private static Path output;
    private static int minX = Integer.MAX_VALUE, maxX = Integer.MIN_VALUE;

    private record Reading(List<Integer> at, ByteBuffer buffer, int squareStart, int doorStart) {}

    static void configure(Path run) throws Exception {
        Path list = run.resolve("door-load-squares.txt");
        if (!Files.exists(list)) return;
        output = run.resolve("door-load-offsets.jsonl");
        for (String line : Files.readAllLines(list)) {
            List<Integer> at = Arrays.stream(line.trim().split("\\s+")).map(Integer::parseInt).toList();
            if (at.size() != 3) throw new IllegalArgumentException("Expected x y z");
            targets.add(at);
            minX = Math.min(minX, at.get(0)); maxX = Math.max(maxX, at.get(0));
        }
    }

    static boolean observes(String name) {
        return output != null && (SQUARE.equals(name) || DOOR.equals(name));
    }

    static MethodVisitor reader(String name, String method, String desc, MethodVisitor base) {
        if (!method.equals("load") || !desc.equals("(Ljava/nio/ByteBuffer;IZ)V")) return base;
        boolean square = SQUARE.equals(name);
        return new MethodVisitor(Opcodes.ASM9, base) {
            public void visitCode() {
                super.visitCode();
                if (square) {
                    for (String field : new String[]{"x", "y", "z"}) {
                        visitVarInsn(Opcodes.ALOAD, 0);
                        visitFieldInsn(Opcodes.GETFIELD, SQUARE, field, "I");
                    }
                }
                visitVarInsn(Opcodes.ALOAD, 1);
                visitMethodInsn(Opcodes.INVOKESTATIC, "DoorLoadOffsets", square ? "squareStart" : "doorStart",
                    square ? "(IIILjava/nio/ByteBuffer;)V" : "(Ljava/nio/ByteBuffer;)V", false);
            }
            public void visitInsn(int op) {
                if (op == Opcodes.RETURN) {
                    visitVarInsn(Opcodes.ALOAD, 1);
                    visitMethodInsn(Opcodes.INVOKESTATIC, "DoorLoadOffsets", square ? "squareEnd" : "doorEnd", "(Ljava/nio/ByteBuffer;)V", false);
                }
                super.visitInsn(op);
            }
        };
    }

    public static void squareStart(int x, int y, int z, ByteBuffer buf) {
        current.remove();
        if (x < minX || x > maxX) return;
        List<Integer> at = List.of(x,y,z);
        if (targets.contains(at)) current.set(new Reading(at,buf,buf.position(),-1));
    }
    public static void squareEnd(ByteBuffer buf) { current.remove(); }
    public static void doorStart(ByteBuffer buf) {
        Reading r = current.get();
        if (r != null && buf == r.buffer) current.set(new Reading(r.at,buf,r.squareStart,buf.position()));
    }
    public static synchronized void doorEnd(ByteBuffer buf) {
        Reading r = current.get();
        if (r == null || buf != r.buffer || r.doorStart < 0) return;
        ByteBuffer bytes = buf.duplicate();
        bytes.limit(buf.position()).position(r.doorStart);
        byte[] body = new byte[bytes.remaining()];
        bytes.get(body);
        try {
            Files.writeString(output, String.format("{\"at\":%s,\"square_start\":%d,\"door_start\":%d,\"door_end\":%d,\"loaded_hex\":\"%s\"}%n",
                r.at, r.squareStart, r.doorStart, buf.position(), HexFormat.of().formatHex(body)),
                StandardOpenOption.CREATE, StandardOpenOption.APPEND);
        } catch (java.io.IOException error) { error.printStackTrace(); }
        current.set(new Reading(r.at,buf,r.squareStart,-1));
    }
}
