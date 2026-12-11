import java.io.IOException;
import java.lang.invoke.MethodHandles;
import java.lang.invoke.MethodType;
import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.nio.ByteBuffer;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.HexFormat;
import java.util.List;

/** Capture the installed serializers on actual loaded doors named by private grid-edge observations. */
final class LiveDoorRecords {
    private static Field field(Class<?> owner, String name) throws ReflectiveOperationException {
        Field f = owner.getDeclaredField(name);
        f.setAccessible(true);
        return f;
    }

    static void capture(Path request, Path output, boolean includeUpdates) throws Throwable {
        Class<?> world = Class.forName("zombie.iso.IsoWorld");
        Object cell = world.getField("currentCell").get(world.getField("instance").get(null));
        Method squareAt = cell.getClass().getMethod("getGridSquare",int.class,int.class,int.class);
        Class<?> direction = Class.forName("zombie.iso.objects.GridSquareEdgeFacingDirection");
        Method between = Class.forName("zombie.iso.IsoGridSquare").getMethod("getDoor",direction);
        Class<?> type = Class.forName("zombie.iso.objects.IsoDoor");
        Method save = type.getMethod("save",ByteBuffer.class,boolean.class);
        Method update = type.getMethod("saveState",ByteBuffer.class);
        Method id = type.getMethod("getKeyId");
        var baseSave = MethodHandles.privateLookupIn(type, MethodHandles.lookup()).findSpecial(
            type.getSuperclass(), "save", MethodType.methodType(void.class,ByteBuffer.class,boolean.class), type);
        Field spriteId = Class.forName("zombie.iso.sprite.IsoSprite").getField("id");
        List<String> lines = new ArrayList<>();
        int index = 0;
        for (String line : Files.readAllLines(request)) {
            String[] spec = line.strip().split("\\s+");
            if (spec.length != 4) throw new IOException("Expected x y level edge-direction");
            int x = Integer.parseInt(spec[0]), y = Integer.parseInt(spec[1]), z = Integer.parseInt(spec[2]);
            Object square = squareAt.invoke(cell,x,y,z);
            if (square == null) throw new IOException("Unloaded requested square " + line);
            Object d = between.invoke(square, direction.getField(spec[3]).get(null));
            if (!type.isInstance(d)) throw new IOException("Missing requested ordinary door " + line);
            boolean open = (boolean)type.getMethod("isOpen").invoke(d);
            boolean locked = type.getField("locked").getBoolean(d), keyed = type.getField("lockedByKey").getBoolean(d);
            int before = (int)id.invoke(d);
            String name = output.getFileName().toString().split("\\.")[0] + "-" + (++index);
            String where = String.format("\"at\":[%d,%d,%d],\"axis\":\"%s\"", x,y,z,spec[3]);
            ByteBuffer base = ByteBuffer.allocate(65536), full = ByteBuffer.allocate(65536);
            baseSave.invoke(d,base,false);
            save.invoke(d,full,false);
            int end = base.position();
            if (!Arrays.equals(base.array(),0,end,full.array(),0,end)) throw new IOException("Base prefix mismatch");
            HexFormat hex = HexFormat.of();
            lines.add(String.format("{\"family\":\"door_object_tail\",\"case\":\"live-%s-object\",%s,"
                + "\"base_hex\":\"%s\",\"full_hex\":\"%s\",\"input\":{\"open\":%b,\"locked\":%b,\"north\":%b,"
                + "\"health\":%d,\"max_health\":%d,\"closed_sprite\":%d,\"open_sprite\":%d,\"key_id\":%d,"
                + "\"keyed\":%b,\"curtain\":%b,\"inside\":%b,\"pulled\":%b,\"little\":false},"
                + "\"expected\":{\"tail_hex\":\"%s\"}}",
                name,where,hex.formatHex(base.array(),0,end),hex.formatHex(full.array(),0,full.position()),
                open,locked,type.getField("north").getBoolean(d),type.getField("health").getInt(d),
                type.getField("maxHealth").getInt(d),spriteId.getInt(field(type,"closedSprite").get(d)),
                spriteId.getInt(field(type,"openSprite").get(d)),before,keyed,field(type,"hasCurtain").getBoolean(d),
                field(type,"curtainInside").getBoolean(d),field(type,"curtainOpen").getBoolean(d),
                hex.formatHex(full.array(),end,full.position())));
            // Other base flags describe optional attachments, containers or extensions.
            // Emit a plain prefix observation only for this supported field subset.
            int flags = Byte.toUnsignedInt(base.get(6));
            if ((flags & ~0x60) == 0 && ((flags & 0x40) == 0 || base.getShort(7) == 16)) {
                Object active = type.getMethod("getSprite").invoke(d);
                lines.add(String.format("{\"family\":\"plain_door_prefix\",\"case\":\"live-%s-base\",%s,"
                    + "\"input\":{\"current_sprite\":%d,\"outline_on_mouseover\":%b,\"key_id\":%d,\"little\":false},"
                    + "\"expected\":{\"base_hex\":\"%s\"}}", name, where,
                    active == null ? -1 : spriteId.getInt(active), type.getMethod("isOutlineOnMouseover").invoke(d),
                    before, hex.formatHex(base.array(), 0, end)));
            }
            // saveState writes the keyed flag before resolving an as-yet-unassigned building key.
            if (!includeUpdates) {
                if ((int)id.invoke(d) != before) throw new IOException("Object snapshot changed the key ID");
                continue;
            }
            ByteBuffer state = ByteBuffer.allocate(64);
            update.invoke(d,state);
            int after = (int)id.invoke(d);
            Object reader = type.getConstructor(Class.forName("zombie.iso.IsoCell")).newInstance(cell);
            ByteBuffer copy = ByteBuffer.wrap(state.array(), 0, state.position());
            type.getMethod("loadState",ByteBuffer.class).invoke(reader,copy);
            if ((boolean)type.getMethod("isOpen").invoke(reader) != open || (int)id.invoke(reader) != after
                    || type.getField("locked").getBoolean(reader) != locked
                    || type.getField("lockedByKey").getBoolean(reader) != keyed) {
                throw new IOException("Live compact door update failed its JVM round trip");
            }
            lines.add(String.format("{\"family\":\"door_state\",\"case\":\"live-%s-update\",%s,"
                + "\"key_before\":%d,\"keyed_after\":%b,\"input\":{\"open_byte\":%d,\"lock_byte\":%d,"
                + "\"keyed_byte\":%d,\"key_id\":%d,\"little\":false},"
                + "\"expected\":{\"state_hex\":\"%s\",\"read\":%d,\"wrote\":%d}}",
                name,where,before,type.getField("lockedByKey").getBoolean(d),open?1:0,locked?1:0,keyed?1:0,
                after,hex.formatHex(state.array(),0,state.position()),copy.position(),state.position()));
        }
        Files.write(output, lines);
        System.out.println("REFERENCE_AGENT captured " + index + " door records");
    }
}
